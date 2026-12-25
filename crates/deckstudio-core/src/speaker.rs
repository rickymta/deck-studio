//! Sends what the computer plays to everyone who listens: one capture, many listeners.
//!
//! The capture runs only while somebody listens. Every listener reads at its own pace; one
//! that falls behind skips to the present and never slows the others down.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use deckstudio_audio::{CHANNELS, LoopbackSource, SAMPLE_RATE};
use thiserror::Error;
use tokio::sync::broadcast;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::crypto::{b64e, random_bytes};
use crate::devices::StoreError;
use crate::speaker_store::SpeakerStore;

/// Length of one [`Frame`].
pub const FRAME_MS: u32 = 10;
/// Interleaved samples in one [`Frame`].
pub const FRAME_SAMPLES: usize = (SAMPLE_RATE * FRAME_MS / 1000) as usize * CHANNELS as usize;
pub const MAX_BROWSERS: usize = 8;

/// Frames a listener may be behind before it skips to the present.
const BACKLOG: usize = 32;
/// Pause before a failed capture is tried again.
const RETRY: Duration = Duration::from_secs(1);
/// How long a phone that was sent away over a dead connection still learns of it when it comes
/// back by itself.
const SENT_AWAY: Duration = Duration::from_secs(20);
const STOP_CHECK: Duration = Duration::from_millis(50);

/// [`FRAME_MS`] of interleaved 16-bit samples.
pub type Frame = Arc<[i16]>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListenerKind {
    Phone { device_id: String },
    Browser { ip: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListenerInfo {
    pub id: u64,
    pub kind: ListenerKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum JoinError {
    #[error("this computer cannot capture its sound")]
    Unsupported,
    #[error("too many browsers are listening")]
    Full,
    #[error("the agent is shutting down")]
    Closed,
    #[error("the plugin is turned off")]
    Off,
    /// The user disconnected this phone and it does not know yet.
    #[error("this phone was disconnected on the computer")]
    SentAway,
}

/// Why a listener was ended from this side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// The user disconnected it on the computer: it should stay away.
    Asked,
    /// Its permission or connection is gone (revoked, replaced, turned off, shutting down).
    Dropped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    Frame(Frame),
    End(End),
}

struct Entry {
    kind: ListenerKind,
    cancel: CancellationToken,
    asked: Arc<AtomicBool>,
}

#[derive(Default)]
struct Inner {
    next_id: u64,
    listeners: BTreeMap<u64, Entry>,
    /// Stops the running capture; `None` while nobody listens.
    capture: Option<Arc<AtomicBool>>,
    closed: bool,
    /// The user turned the plugin off.
    off: bool,
    /// Phones the user sent away that have not been told yet, and since when.
    sent_away: HashMap<String, Instant>,
}

pub struct SpeakerHub {
    source: Arc<dyn LoopbackSource>,
    store: SpeakerStore,
    frames: broadcast::Sender<Frame>,
    inner: Mutex<Inner>,
    error: Arc<Mutex<Option<String>>>,
    /// The [`TabFeed`] everyone hears instead of the computer; 0 when there is none.
    tab: Arc<AtomicU64>,
    next_tab: AtomicU64,
    tab_key: String,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl SpeakerHub {
    pub fn new(source: Arc<dyn LoopbackSource>, store: SpeakerStore) -> Arc<Self> {
        Arc::new(Self {
            source,
            store,
            frames: broadcast::channel(BACKLOG).0,
            inner: Mutex::default(),
            error: Arc::default(),
            tab: Arc::default(),
            next_tab: AtomicU64::new(1),
            tab_key: b64e(&random_bytes::<16>()),
        })
    }

    pub fn supported(&self) -> bool {
        self.source.supported()
    }

    /// Adds a listener and starts the capture for the first one. A phone that is already
    /// listening is replaced: its old connection is a leftover of a network change.
    pub fn join(self: &Arc<Self>, kind: ListenerKind) -> Result<Listener, JoinError> {
        if !self.supported() {
            return Err(JoinError::Unsupported);
        }
        let mut inner = lock(&self.inner);
        if inner.closed {
            return Err(JoinError::Closed);
        }
        if inner.off {
            return Err(JoinError::Off);
        }
        match &kind {
            ListenerKind::Phone { device_id } => {
                inner
                    .sent_away
                    .retain(|_, since| since.elapsed() < SENT_AWAY);
                if inner.sent_away.contains_key(device_id) {
                    return Err(JoinError::SentAway);
                }
                for old in inner.listeners.values().filter(|e| e.kind == kind) {
                    old.cancel.cancel();
                }
            }
            ListenerKind::Browser { .. } => {
                if inner
                    .listeners
                    .values()
                    .filter(|e| e.is_browser() && !e.cancel.is_cancelled())
                    .count()
                    >= MAX_BROWSERS
                {
                    return Err(JoinError::Full);
                }
            }
        }
        inner.next_id += 1;
        let id = inner.next_id;
        let cancel = CancellationToken::new();
        let asked = Arc::new(AtomicBool::new(false));
        inner.listeners.insert(
            id,
            Entry {
                kind,
                cancel: cancel.clone(),
                asked: asked.clone(),
            },
        );
        if inner.capture.is_none() {
            inner.capture = Some(self.start_capture());
        }
        Ok(Listener {
            hub: self.clone(),
            id,
            frames: self.frames.subscribe(),
            cancel,
            asked,
        })
    }

    fn start_capture(&self) -> Arc<AtomicBool> {
        let stop = Arc::new(AtomicBool::new(false));
        let (source, frames) = (self.source.clone(), self.frames.clone());
        let (error, tab, stopped) = (self.error.clone(), self.tab.clone(), stop.clone());
        *lock(&error) = None;
        let spawned = std::thread::Builder::new()
            .name("speaker-capture".into())
            .spawn(move || capture(&*source, &frames, &error, &tab, &stopped));
        if let Err(e) = spawned {
            tracing::error!("cannot start the sound capture: {e}");
            *lock(&self.error) = Some(e.to_string());
        }
        stop
    }

    fn leave(&self, id: u64) {
        let mut inner = lock(&self.inner);
        inner.listeners.remove(&id);
        if inner.listeners.is_empty()
            && let Some(stop) = inner.capture.take()
        {
            stop.store(true, Ordering::Relaxed);
            *lock(&self.error) = None; // nobody misses the sound any more
        }
    }

    /// Everyone who listens, longest first.
    pub fn listeners(&self) -> Vec<ListenerInfo> {
        lock(&self.inner)
            .listeners
            .iter()
            .filter(|(_, e)| !e.cancel.is_cancelled())
            .map(|(id, e)| ListenerInfo {
                id: *id,
                kind: e.kind.clone(),
            })
            .collect()
    }

    /// Whether anyone hears what is sent right now.
    pub fn anyone_listening(&self) -> bool {
        lock(&self.inner)
            .listeners
            .values()
            .any(|e| !e.cancel.is_cancelled())
    }

    /// The user sends this listener away; false when it is already gone.
    pub fn disconnect(&self, id: u64) -> bool {
        let mut inner = lock(&self.inner);
        let inner = &mut *inner;
        let Some(entry) = inner.listeners.get(&id) else {
            return false;
        };
        if let ListenerKind::Phone { device_id } = &entry.kind {
            inner.sent_away.insert(device_id.clone(), Instant::now());
        }
        entry.asked.store(true, Ordering::SeqCst);
        entry.cancel.cancel();
        true
    }

    /// The phone knows that it was sent away: from now on it only comes back when its user wants.
    pub fn told_to_stay_away(&self, device_id: &str) {
        lock(&self.inner).sent_away.remove(device_id);
    }

    /// Ends the listening of a phone whose pairing changed.
    pub fn drop_device(&self, device_id: &str) {
        self.told_to_stay_away(device_id); // that was another pairing
        self.drop_where(
            |kind| matches!(kind, ListenerKind::Phone { device_id: id } if id == device_id),
        );
    }

    /// Ends everything; nobody can join any more.
    pub fn shutdown(&self) {
        lock(&self.inner).closed = true;
        self.drop_where(|_| true);
    }

    /// Turning it off ends everything until it is on again; the settings stay.
    pub fn set_on(&self, on: bool) {
        lock(&self.inner).off = !on;
        if !on {
            self.stop_tab();
            self.drop_where(|_| true);
        }
    }

    pub fn is_on(&self) -> bool {
        !lock(&self.inner).off
    }

    fn drop_browsers(&self) {
        self.drop_where(|kind| matches!(kind, ListenerKind::Browser { .. }));
    }

    fn drop_where(&self, gone: impl Fn(&ListenerKind) -> bool) {
        for entry in lock(&self.inner).listeners.values() {
            if gone(&entry.kind) {
                entry.cancel.cancel();
            }
        }
    }

    /// Why the last capture attempt failed, while it still does.
    pub fn last_error(&self) -> Option<String> {
        lock(&self.error).clone()
    }

    // --------------------------------------------------------- browser tab

    /// The secret of the page that sends a tab; a new one every time the agent starts.
    pub fn tab_key(&self) -> &str {
        &self.tab_key
    }

    /// From now on, until the feed ends, everyone hears it and not the rest of the computer. It
    /// takes the place of an earlier one.
    pub fn share_tab(self: &Arc<Self>) -> TabFeed {
        let id = self.next_tab.fetch_add(1, Ordering::SeqCst);
        self.tab.store(id, Ordering::SeqCst);
        TabFeed {
            hub: self.clone(),
            id,
            pending: Vec::with_capacity(FRAME_SAMPLES),
        }
    }

    pub fn tab_shared(&self) -> bool {
        self.tab.load(Ordering::SeqCst) != 0
    }

    /// Ends the running feed; everyone hears the computer again.
    pub fn stop_tab(&self) {
        self.tab.store(0, Ordering::SeqCst);
    }

    // ------------------------------------------------------------ settings

    /// Loudness of this phone in percent.
    pub fn volume(&self, device_id: &str) -> u8 {
        self.store.volume(device_id)
    }

    pub fn set_volume(&self, device_id: &str, pct: u8) -> Result<(), StoreError> {
        self.store.set_volume(device_id, pct)
    }

    pub fn forget_volume(&self, device_id: &str) -> Result<(), StoreError> {
        self.store.forget_device(device_id)
    }

    /// The secret browsers must know; `None` while browser listening is off.
    pub fn browser_key(&self) -> Option<String> {
        self.store.browser_key()
    }

    /// Turning it off also ends every browser that is listening.
    pub fn set_browser_enabled(&self, on: bool) -> Result<(), StoreError> {
        self.store.set_browser_enabled(on)?;
        if !on {
            self.drop_browsers();
        }
        Ok(())
    }

    /// Replaces the secret; links given out before stop working at once.
    pub fn new_browser_key(&self) -> Result<(), StoreError> {
        self.store.new_browser_key()?;
        self.drop_browsers();
        Ok(())
    }
}

impl Entry {
    fn is_browser(&self) -> bool {
        matches!(self.kind, ListenerKind::Browser { .. })
    }
}

/// One listener's place in the hub; leaves when dropped.
pub struct Listener {
    hub: Arc<SpeakerHub>,
    id: u64,
    frames: broadcast::Receiver<Frame>,
    cancel: CancellationToken,
    asked: Arc<AtomicBool>,
}

impl Listener {
    pub fn id(&self) -> u64 {
        self.id
    }

    /// The next frame, or the end. Cancel safe. Waits for as long as nothing plays.
    pub async fn next(&mut self) -> Next {
        loop {
            let got = tokio::select! {
                biased;
                () = self.cancel.cancelled() => {
                    let asked = self.asked.load(Ordering::SeqCst);
                    return Next::End(if asked { End::Asked } else { End::Dropped });
                }
                got = self.frames.recv() => got,
            };
            match got {
                Ok(frame) => return Next::Frame(frame),
                // Too slow: go on with what plays now, not with the oldest kept frame.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    self.frames = self.frames.resubscribe();
                }
                // The hub (and so the sender) lives as long as `self.hub`.
                Err(broadcast::error::RecvError::Closed) => return Next::End(End::Dropped),
            }
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.hub.leave(self.id);
    }
}

/// What became of the samples given to [`TabFeed::push`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pushed {
    Sent,
    /// The user ended the feed on the computer.
    Stopped,
    /// A newer feed took over.
    Replaced,
}

/// The sound of one browser tab on its way to the listeners; ends when dropped.
pub struct TabFeed {
    hub: Arc<SpeakerHub>,
    id: u64,
    pending: Vec<i16>,
}

impl TabFeed {
    /// `pcm`: interleaved samples in the format of the hub, any number of them.
    pub fn push(&mut self, pcm: &[i16]) -> Pushed {
        match self.hub.tab.load(Ordering::SeqCst) {
            0 => return Pushed::Stopped,
            id if id != self.id => return Pushed::Replaced,
            _ => {}
        }
        in_frames(&mut self.pending, pcm, |frame| {
            let _ = self.hub.frames.send(frame);
        });
        Pushed::Sent
    }
}

impl Drop for TabFeed {
    fn drop(&mut self) {
        // Not when another one has taken over.
        let _ = self
            .hub
            .tab
            .compare_exchange(self.id, 0, Ordering::SeqCst, Ordering::SeqCst);
    }
}

/// Cuts `pcm` into whole frames; the rest waits in `pending`.
fn in_frames(pending: &mut Vec<i16>, mut pcm: &[i16], mut send: impl FnMut(Frame)) {
    while !pcm.is_empty() {
        let (now, rest) = pcm.split_at(pcm.len().min(FRAME_SAMPLES - pending.len()));
        pending.extend_from_slice(now);
        pcm = rest;
        if pending.len() == FRAME_SAMPLES {
            send(Frame::from(pending.as_slice()));
            pending.clear();
        }
    }
}

/// Runs the source until `stop`, over and over: it returns when the device changes or fails.
fn capture(
    source: &dyn LoopbackSource,
    frames: &broadcast::Sender<Frame>,
    error: &Mutex<Option<String>>,
    tab: &AtomicU64,
    stop: &AtomicBool,
) {
    let mut pending: Vec<i16> = Vec::with_capacity(FRAME_SAMPLES);
    while !stop.load(Ordering::Relaxed) {
        let mut failing = lock(error).is_some();
        let result = source.run(stop, &mut |pcm| {
            if std::mem::take(&mut failing) {
                *lock(error) = None;
            }
            in_frames(&mut pending, pcm, |frame| {
                // Not after the stop: the next capture may already be running.
                if !stop.load(Ordering::Relaxed) && tab.load(Ordering::SeqCst) == 0 {
                    let _ = frames.send(frame);
                }
            });
        });
        pending.clear(); // half a frame of another device would swap left and right
        let pause = match result {
            Ok(()) => STOP_CHECK,
            Err(e) => {
                let text = e.to_string();
                let mut last = lock(error);
                if stop.load(Ordering::Relaxed) {
                    return; // `leave` has cleared the error for good
                }
                if last.as_ref() != Some(&text) {
                    tracing::warn!("cannot capture the computer's sound: {text}");
                }
                *last = Some(text);
                RETRY
            }
        };
        let mut waited = Duration::ZERO;
        while waited < pause && !stop.load(Ordering::Relaxed) {
            std::thread::sleep(STOP_CHECK);
            waited += STOP_CHECK;
        }
    }
}

/// `frame` as little-endian bytes at `volume` percent, appended to `out`.
pub fn write_pcm(frame: &[i16], volume: u8, out: &mut Vec<u8>) {
    out.reserve(frame.len() * 2);
    let volume = i32::from(volume.min(100));
    for s in frame {
        let s = if volume == 100 {
            *s
        } else {
            // Never larger than `s`, so it fits.
            (i32::from(*s) * volume / 100) as i16
        };
        out.extend_from_slice(&s.to_le_bytes());
    }
}

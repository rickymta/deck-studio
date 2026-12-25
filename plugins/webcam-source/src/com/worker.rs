//! Two threads per running stream: one keeps the newest picture of the plugin, the other hands it out
//! when the reader has asked for one.

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{Builder, JoinHandle, sleep};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_FAIL, E_OUTOFMEMORY, HANDLE, S_OK};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;
use windows::Win32::System::IO::CancelSynchronousIo;
use windows::core::{GUID, IUnknown, Interface, Result};

use super::lock;
use crate::link::{FPS, Key, NOTHING, PICTURE, PIPE_ACCESS, Request, UNCHANGED, picture_len};
use crate::waiting;

/// The last picture is given again when no newer one comes for this long: longer than the time
/// between two pictures, so that a small delay does not put a copy in between.
const REPEAT: Duration = Duration::from_millis(50);
/// Between two attempts to reach the plugin.
const RETRY: Duration = Duration::from_millis(300);
/// Requests that wait. Readers have a handful at most.
const MAX_REQUESTS: usize = 64;
/// In 100 ns.
const SAMPLE_TIME: i64 = 10_000_000 / FPS as i64;

/// For objects that Media Foundation lets every thread use.
struct AnyThread<T>(T);

// SAFETY: only made for the event queue, the sample allocator and the request tokens, which are
// free-threaded: Media Foundation itself calls them from its work queues.
unsafe impl<T> Send for AnyThread<T> {}

impl<T> AnyThread<T> {
    fn get(&self) -> &T {
        &self.0
    }
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

struct State {
    running: bool,
    requests: VecDeque<AnyThread<Option<IUnknown>>>,
    picture: Vec<u8>,
    /// Not handed out yet.
    fresh: bool,
    /// `picture` comes from the plugin; otherwise it is the waiting picture.
    live: bool,
}

pub struct Worker {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

impl Worker {
    pub fn start(
        key: Option<Key>,
        size: Request,
        events: IMFMediaEventQueue,
        allocator: IMFVideoSampleAllocator,
    ) -> Result<Self> {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                running: true,
                requests: VecDeque::new(),
                picture: waiting::picture(size.width, size.height),
                fresh: true,
                live: false,
            }),
            changed: Condvar::new(),
        });
        let mut worker = Self {
            shared: shared.clone(),
            threads: Vec::new(),
        };
        let out = AnyThread((events, allocator));
        let sharing = shared.clone();
        worker.spawn(move || {
            let (events, allocator) = out.get();
            sharing.hand_out(events, allocator);
        })?;
        if let Some(key) = key {
            worker.spawn(move || shared.receive(&key, size))?;
        }
        Ok(worker)
    }

    fn spawn(&mut self, run: impl FnOnce() + Send + 'static) -> Result<()> {
        let thread = Builder::new()
            .name("deckstudio-webcam".to_owned())
            .spawn(run)
            .map_err(|_| E_OUTOFMEMORY)?;
        self.threads.push(thread);
        Ok(())
    }

    pub fn request(&self, token: Option<IUnknown>) {
        let mut state = lock(&self.shared.state);
        if state.requests.len() < MAX_REQUESTS {
            state.requests.push_back(AnyThread(token));
            self.shared.changed.notify_all();
        }
    }
}

impl Drop for Worker {
    /// Ends both threads and waits for them: Windows may unload the DLL right after.
    fn drop(&mut self) {
        lock(&self.shared.state).running = false;
        self.shared.changed.notify_all();
        for thread in self.threads.drain(..) {
            while !thread.is_finished() {
                // It may wait for a plugin that does not answer. An error means that it does not.
                // SAFETY: the handle is valid as long as `thread` is.
                let _ = unsafe { CancelSynchronousIo(HANDLE(thread.as_raw_handle())) };
                sleep(Duration::from_millis(1));
            }
            let _ = thread.join();
        }
    }
}

impl Shared {
    fn wait<'a>(&self, state: MutexGuard<'a, State>, time: Duration) -> MutexGuard<'a, State> {
        self.changed
            .wait_timeout(state, time)
            .unwrap_or_else(PoisonError::into_inner)
            .0
    }

    fn hand_out(&self, events: &IMFMediaEventQueue, allocator: &IMFVideoSampleAllocator) {
        let mut due = Instant::now();
        let mut state = lock(&self.state);
        while state.running {
            let left = due.saturating_duration_since(Instant::now());
            if state.requests.is_empty() || !(state.fresh || left.is_zero()) {
                state = self.wait(state, left.max(Duration::from_millis(5)));
                continue;
            }
            // SAFETY: plain calls on valid objects.
            match unsafe { allocator.AllocateSample() } {
                Ok(sample) => {
                    let token = state.requests.pop_front().and_then(|token| token.0);
                    state.fresh = false;
                    let sent = send(events, &sample, &state.picture, token);
                    due = Instant::now() + REPEAT;
                    if let Err(e) = sent {
                        return fail(events, &e);
                    }
                }
                // The reader still holds them all.
                Err(e) if e.code() == MF_E_SAMPLEALLOCATOR_EMPTY => {
                    state = self.wait(state, Duration::from_millis(5));
                }
                Err(e) => return fail(events, &e),
            }
        }
    }

    fn receive(&self, key: &Key, size: Request) {
        let mut spare = vec![0; picture_len(size.width, size.height)];
        while lock(&self.state).running {
            // Ends with an error: the plugin is not there, or gone.
            let _ = self.receive_from(key, size, &mut spare);
            self.show_waiting(size);
            let state = lock(&self.state);
            if state.running {
                drop(self.wait_until_stopped(state, RETRY));
            }
        }
    }

    fn wait_until_stopped<'a>(
        &self,
        mut state: MutexGuard<'a, State>,
        time: Duration,
    ) -> MutexGuard<'a, State> {
        let end = Instant::now() + time;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if !state.running || left.is_zero() {
                return state;
            }
            state = self.wait(state, left);
        }
    }

    fn receive_from(&self, key: &Key, size: Request, spare: &mut Vec<u8>) -> io::Result<()> {
        let mut pipe: File = OpenOptions::new()
            .access_mode(PIPE_ACCESS)
            // Whoever serves the pipe may not act as Local Service.
            .security_qos_flags(SECURITY_IDENTIFICATION.0)
            .open(key.pipe_name())?;
        pipe.write_all(&key.secret())?;
        while lock(&self.state).running {
            pipe.write_all(&size.to_bytes())?;
            let mut status = [0];
            pipe.read_exact(&mut status)?;
            match status {
                [PICTURE] => {
                    pipe.read_exact(spare)?;
                    let mut state = lock(&self.state);
                    std::mem::swap(&mut state.picture, spare);
                    state.fresh = true;
                    state.live = true;
                    self.changed.notify_all();
                }
                [UNCHANGED] => {}
                [NOTHING] => self.show_waiting(size),
                _ => return Err(io::ErrorKind::InvalidData.into()),
            }
        }
        Ok(())
    }

    fn show_waiting(&self, size: Request) {
        let mut state = lock(&self.state);
        if state.live {
            state.picture = waiting::picture(size.width, size.height);
            state.live = false;
            state.fresh = true;
            self.changed.notify_all();
        }
    }
}

fn send(
    events: &IMFMediaEventQueue,
    sample: &IMFSample,
    picture: &[u8],
    token: Option<IUnknown>,
) -> Result<()> {
    // SAFETY: plain calls on valid objects; the buffers check the length of `picture`.
    unsafe {
        let buffer = sample.GetBufferByIndex(0)?;
        match buffer.cast::<IMF2DBuffer>() {
            Ok(rows) => rows.ContiguousCopyFrom(picture)?,
            Err(_) => copy_flat(&buffer, picture)?,
        }
        buffer.SetCurrentLength(picture.len() as u32)?;
        sample.SetSampleTime(MFGetSystemTime())?;
        sample.SetSampleDuration(SAMPLE_TIME)?;
        if let Some(token) = token {
            sample.SetUnknown(&MFSampleExtension_Token, &token)?;
        }
        events.QueueEventParamUnk(MEMediaSample.0 as u32, &GUID::zeroed(), S_OK, sample)
    }
}

fn copy_flat(buffer: &IMFMediaBuffer, picture: &[u8]) -> Result<()> {
    let mut start = std::ptr::null_mut();
    let mut size = 0;
    // SAFETY: between `Lock` and `Unlock`, `start` points to `size` writable bytes.
    unsafe {
        buffer.Lock(&mut start, Some(&mut size), None)?;
        let fits = !start.is_null() && size as usize >= picture.len();
        if fits {
            std::ptr::copy_nonoverlapping(picture.as_ptr(), start, picture.len());
        }
        buffer.Unlock()?;
        if fits { Ok(()) } else { Err(E_FAIL.into()) }
    }
}

/// Tells the reader that no more pictures come. Fails only when it is gone as well.
fn fail(events: &IMFMediaEventQueue, error: &windows::core::Error) {
    // SAFETY: a plain call; the parameter may be null.
    let _ = unsafe {
        let kind = MEError.0 as u32;
        events.QueueEventParamVar(kind, &GUID::zeroed(), error.code(), std::ptr::null())
    };
}

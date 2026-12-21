//! Polls the system audio (volume, speaker mute, mic mute) into the [`LiveHub`], so the
//! phone follows changes made on the computer.

use std::sync::Arc;
use std::time::Duration;

use deckstudio_audio::{AudioControl, AudioError};
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use crate::live::{AudioSnapshot, LiveHub};

pub struct SystemAudioWatcher;

impl SystemAudioWatcher {
    /// Reads once right away, then every `every`, on the blocking pool (the backends
    /// call into the OS). Any read error (no device, unsupported, backend failure) means
    /// `available = false`; the hub is only touched when the value changes, so a changed
    /// default device is picked up on the next read. Must run inside a tokio runtime.
    pub fn spawn(
        audio: Arc<dyn AudioControl>,
        hub: Arc<LiveHub>,
        every: Duration,
    ) -> JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
            loop {
                ticker.tick().await; // the first tick completes immediately
                let reader = audio.clone();
                let snapshot = tokio::task::spawn_blocking(move || read_audio(reader.as_ref()))
                    .await
                    .unwrap_or_else(|e| {
                        tracing::warn!("audio read task failed: {e}");
                        AudioSnapshot::default()
                    });
                hub.update_audio(snapshot); // no-op when unchanged
            }
        })
    }
}

/// Reads speakers (volume, mute) and microphone independently: a part that fails
/// (no device, unsupported, backend error) is unavailable, the other keeps working.
pub fn read_audio(audio: &dyn AudioControl) -> AudioSnapshot {
    let mut snap = AudioSnapshot::default();
    let speakers = || -> Result<(u8, bool), AudioError> { Ok((audio.volume()?, audio.muted()?)) };
    match speakers() {
        Ok((volume, muted)) => {
            snap.available = true;
            snap.volume = volume;
            snap.muted = muted;
        }
        Err(e) => log_unavailable("speakers", &e),
    }
    match audio.mic_muted() {
        Ok(m) => {
            snap.mic_available = true;
            snap.mic_muted = m;
        }
        Err(e) => log_unavailable("microphone", &e),
    }
    snap
}

/// Reads the audio state and puts it in the hub at once (the watcher's next read would be
/// up to one poll interval later). Blocking: call it from the blocking pool.
pub fn publish_audio(audio: &dyn AudioControl, hub: &LiveHub) {
    hub.update_audio(read_audio(audio));
}

fn log_unavailable(part: &str, e: &AudioError) {
    if let AudioError::Backend(_) = e {
        tracing::warn!("reading the {part} failed: {e}");
    }
}

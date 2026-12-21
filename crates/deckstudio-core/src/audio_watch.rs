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
                let snapshot = tokio::task::spawn_blocking(move || read(reader.as_ref()))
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

fn read(audio: &dyn AudioControl) -> AudioSnapshot {
    let all = || -> Result<AudioSnapshot, AudioError> {
        Ok(AudioSnapshot {
            available: true,
            volume: audio.volume()?,
            muted: audio.muted()?,
            mic_muted: audio.mic_muted()?,
        })
    };
    all().unwrap_or_default()
}

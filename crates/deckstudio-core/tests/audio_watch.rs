//! SystemAudioWatcher against a fake audio backend.

use std::sync::Arc;
use std::time::Duration;

use deckstudio_audio::{AudioControl, AudioError, FakeAudio};
use deckstudio_core::audio_watch::SystemAudioWatcher;
use deckstudio_core::live::{AudioSnapshot, LiveHub, LiveSnapshot};

const EVERY: Duration = Duration::from_millis(10);
const WAIT: Duration = Duration::from_secs(3);

async fn until(hub: &LiveHub, pred: impl Fn(&AudioSnapshot) -> bool) -> LiveSnapshot {
    let mut rx = hub.subscribe();
    tokio::time::timeout(WAIT, rx.wait_for(|s| pred(&s.audio)))
        .await
        .expect("timed out waiting for the hub")
        .unwrap()
        .clone()
}

#[tokio::test]
async fn watcher_publishes_only_on_change() {
    let audio = Arc::new(FakeAudio::new());
    let hub = Arc::new(LiveHub::new());
    let mut rx = hub.subscribe();
    let task = SystemAudioWatcher::spawn(audio.clone(), hub.clone(), EVERY);

    // The first read happens right away.
    let first = until(&hub, |a| a.available).await.audio;
    assert_eq!(
        first,
        AudioSnapshot {
            available: true,
            mic_available: true,
            volume: 50,
            muted: false,
            mic_muted: false
        }
    );
    rx.mark_unchanged();
    // Many ticks with nothing changing: the hub is not touched.
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(!rx.has_changed().unwrap(), "published without a change");

    audio.set_volume(30).unwrap();
    audio.set_mic_muted(true).unwrap();
    let s = until(&hub, |a| a.volume == 30 && a.mic_muted).await.audio;
    assert!(s.available && !s.muted);
    task.abort();
}

#[tokio::test]
async fn watcher_marks_unavailable_on_error() {
    let audio = Arc::new(FakeAudio::new());
    let hub = Arc::new(LiveHub::new());
    let task = SystemAudioWatcher::spawn(audio.clone(), hub.clone(), EVERY);
    until(&hub, |a| a.available).await;

    audio.set_error(Some(AudioError::NoDevice));
    let s = until(&hub, |a| !a.available).await.audio;
    assert_eq!(s, AudioSnapshot::default());

    // Headphones plugged in: back to normal on the next read.
    audio.set_error(None);
    until(&hub, |a| a.available && a.volume == 50).await;

    audio.set_error(Some(AudioError::Unsupported));
    until(&hub, |a| !a.available).await;
    audio.set_error(None);
    audio.set_error(Some(AudioError::Backend("boom".into())));
    until(&hub, |a| !a.available).await;
    task.abort();
}

#[tokio::test]
async fn missing_mic_keeps_speakers_available() {
    use deckstudio_audio::FakeOp;
    let audio = Arc::new(FakeAudio::new());
    audio.set_op_error(FakeOp::MicMuted, Some(AudioError::NoDevice));
    let hub = Arc::new(LiveHub::new());
    let task = SystemAudioWatcher::spawn(audio.clone(), hub.clone(), EVERY);
    let s = until(&hub, |a| a.available).await.audio;
    assert_eq!(
        s,
        AudioSnapshot {
            available: true,
            mic_available: false,
            volume: 50,
            muted: false,
            mic_muted: false
        }
    );
    // A speaker failure leaves the mic alone.
    audio.set_op_error(FakeOp::MicMuted, None);
    audio.set_op_error(FakeOp::Volume, Some(AudioError::Backend("x".into())));
    let s = until(&hub, |a| a.mic_available && !a.available).await.audio;
    assert!(!s.muted && s.volume == 0);
    task.abort();
}

use deckstudio_audio::{AudioControl, AudioError, FakeAudio, FakeOp, SystemAudio};

#[test]
fn fake_round_trips_and_can_fail() {
    let fake = FakeAudio::new();
    fake.set_volume(42).unwrap();
    assert_eq!(fake.volume().unwrap(), 42);
    fake.set_volume(250).unwrap();
    assert_eq!(fake.volume().unwrap(), 100, "volume is clamped to 0..=100");
    fake.set_muted(true).unwrap();
    assert!(fake.muted().unwrap());
    fake.set_mic_muted(true).unwrap();
    assert!(fake.mic_muted().unwrap());
    assert!(!FakeAudio::new().mic_muted().unwrap());

    fake.set_fail(true);
    assert!(matches!(fake.volume(), Err(AudioError::Backend(_))));
    assert!(fake.set_muted(false).is_err());
    assert!(fake.mic_muted().is_err());
    fake.set_error(Some(AudioError::NoDevice));
    assert_eq!(fake.muted(), Err(AudioError::NoDevice));
    fake.set_fail(false);
    assert_eq!(fake.volume().unwrap(), 100, "state survives failures");
    assert!(fake.muted().unwrap(), "a failed set does not change state");
}

#[test]
fn fake_fails_per_operation_and_records_last_sets() {
    let fake = FakeAudio::new();
    assert_eq!(fake.last_set_volume(), None);
    fake.set_volume(30).unwrap();
    fake.set_muted(true).unwrap();
    fake.set_mic_muted(true).unwrap();
    assert_eq!(fake.last_set_volume(), Some(30));
    assert_eq!(fake.last_set_muted(), Some(true));
    assert_eq!(fake.last_set_mic_muted(), Some(true));

    fake.set_op_error(FakeOp::SetVolume, Some(AudioError::NoDevice));
    assert_eq!(fake.set_volume(80), Err(AudioError::NoDevice));
    assert_eq!(
        fake.last_set_volume(),
        Some(30),
        "failed set is not recorded"
    );
    assert_eq!(fake.volume().unwrap(), 30, "other operations still work");
    fake.set_op_error(FakeOp::SetVolume, None);
    fake.set_volume(80).unwrap();
    assert_eq!(fake.last_set_volume(), Some(80));
}

#[test]
fn fake_is_usable_as_trait_object() {
    let fake: std::sync::Arc<dyn AudioControl> = std::sync::Arc::new(FakeAudio::new());
    fake.set_volume(7).unwrap();
    assert_eq!(fake.volume().unwrap(), 7);
}

#[test]
fn errors_display_in_english() {
    assert_eq!(
        AudioError::Unsupported.to_string(),
        "system audio is not supported on this platform"
    );
    assert_eq!(
        AudioError::NoDevice.to_string(),
        "no audio device available"
    );
    assert_eq!(
        AudioError::Backend("x".into()).to_string(),
        "audio backend error: x"
    );
}

/// Puts the real volume and mute state back, even when an assertion fails.
struct Restore<'a> {
    audio: &'a SystemAudio,
    volume: u8,
    muted: bool,
}

impl Drop for Restore<'_> {
    fn drop(&mut self) {
        let _ = self.audio.set_volume(self.volume);
        let _ = self.audio.set_muted(self.muted);
    }
}

/// Touches the real speaker only; the microphone is never changed.
#[test]
#[ignore = "changes the real system volume briefly; run with --ignored"]
fn real_audio_reads_and_restores_volume() {
    let audio = SystemAudio::new();
    let volume = audio.volume().expect("read volume");
    let muted = audio.muted().expect("read mute");
    let _restore = Restore {
        audio: &audio,
        volume,
        muted,
    };
    audio.mic_muted().expect("mic state is readable");

    let probe = if volume >= 50 { volume - 1 } else { volume + 1 };
    audio.set_volume(probe).unwrap();
    assert_eq!(audio.volume().unwrap(), probe);
    audio.set_volume(volume).unwrap();
    assert_eq!(audio.volume().unwrap(), volume);

    audio.set_muted(!muted).unwrap();
    assert_eq!(audio.muted().unwrap(), !muted);
    audio.set_muted(muted).unwrap();
    assert_eq!(audio.muted().unwrap(), muted);
}

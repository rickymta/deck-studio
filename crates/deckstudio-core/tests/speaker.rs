mod support;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use deckstudio_audio::AudioError;
use deckstudio_core::devices::StoreError;
use deckstudio_core::speaker::{
    End, FRAME_SAMPLES, JoinError, Listener, ListenerKind, MAX_BROWSERS, Next, Pushed, SpeakerHub,
    write_pcm,
};
use deckstudio_core::speaker_store::SpeakerStore;

use support::sound::FakeSource;

fn hub(source: &Arc<FakeSource>) -> Arc<SpeakerHub> {
    SpeakerHub::new(source.clone(), SpeakerStore::in_memory())
}

fn phone(id: &str) -> ListenerKind {
    ListenerKind::Phone {
        device_id: id.into(),
    }
}

fn browser() -> ListenerKind {
    ListenerKind::Browser {
        ip: "192.168.1.5".into(),
    }
}

async fn next(l: &mut Listener) -> Next {
    tokio::time::timeout(Duration::from_secs(3), l.next())
        .await
        .expect("nothing within 3 s")
}

/// First sample of the next frame.
async fn sample(l: &mut Listener) -> i16 {
    match next(l).await {
        Next::Frame(f) => {
            assert_eq!(f.len(), FRAME_SAMPLES);
            f[0]
        }
        Next::End(e) => panic!("ended: {e:?}"),
    }
}

#[tokio::test]
async fn captures_only_while_somebody_listens() {
    let source = FakeSource::new();
    let hub = hub(&source);
    assert_eq!(source.starts.load(Ordering::SeqCst), 0);
    let a = hub.join(phone("a")).unwrap();
    let b = hub.join(browser()).unwrap();
    source.wait_running(true).await;
    drop(a);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(source.running.load(Ordering::SeqCst), "b still listens");
    drop(b);
    source.wait_running(false).await;
    assert_eq!(source.starts.load(Ordering::SeqCst), 1);

    let mut c = hub.join(phone("c")).unwrap();
    source.wait_running(true).await;
    source.play_frame(5);
    assert_eq!(sample(&mut c).await, 5);
}

#[tokio::test]
async fn any_chunk_size_becomes_whole_frames() {
    let source = FakeSource::new();
    let hub = hub(&source);
    let mut l = hub.join(phone("a")).unwrap();
    let all: Vec<i16> = (0..FRAME_SAMPLES as i16 * 2).collect();
    for part in all.chunks(882) {
        source.play(part.to_vec());
    }
    for half in all.chunks(FRAME_SAMPLES) {
        assert_eq!(next(&mut l).await, Next::Frame(half.into()));
    }
}

#[tokio::test]
async fn a_slow_listener_skips_and_does_not_slow_the_others() {
    let source = FakeSource::new();
    let hub = hub(&source);
    let mut slow = hub.join(phone("slow")).unwrap();
    let mut fast = hub.join(phone("fast")).unwrap();
    for i in 0..200 {
        source.play_frame(i);
        assert_eq!(sample(&mut fast).await, i);
    }
    // Jumps to the present: the 200 old frames are gone, the next one is not.
    let (got, ()) = tokio::join!(sample(&mut slow), async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        source.play_frame(1000);
    });
    assert_eq!(got, 1000);
}

#[tokio::test]
async fn a_failing_capture_is_reported_and_tried_again() {
    let source = FakeSource::new();
    let hub = hub(&source);
    let mut l = hub.join(phone("a")).unwrap();
    source.wait_running(true).await;
    source.fail(AudioError::NoDevice);
    source.wait_running(false).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(hub.last_error(), Some(AudioError::NoDevice.to_string()));
    source.play_frame(7);
    assert_eq!(sample(&mut l).await, 7);
    assert_eq!(hub.last_error(), None);

    source.fail(AudioError::NoDevice);
    source.wait_running(false).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(hub.last_error().is_some());
    drop(l);
    assert_eq!(hub.last_error(), None, "nobody is waiting for sound");
}

#[tokio::test]
async fn joining_is_refused_when_it_cannot_work() {
    let hub_off = hub(&FakeSource::unsupported());
    assert_eq!(hub_off.join(phone("a")).err(), Some(JoinError::Unsupported));

    let hub = hub(&FakeSource::new());
    let browsers: Vec<_> = (0..MAX_BROWSERS)
        .map(|_| hub.join(browser()).unwrap())
        .collect();
    assert_eq!(hub.join(browser()).err(), Some(JoinError::Full));
    assert!(hub.join(phone("a")).is_ok(), "phones have no limit");
    drop(browsers);
    assert!(hub.join(browser()).is_ok());

    hub.shutdown();
    assert_eq!(hub.join(phone("a")).err(), Some(JoinError::Closed));
}

#[tokio::test]
async fn a_listener_learns_why_it_ended() {
    let hub = hub(&FakeSource::new());
    let mut a = hub.join(phone("a")).unwrap();
    let mut b = hub.join(phone("b")).unwrap();
    assert_eq!(
        hub.listeners().iter().map(|l| l.id).collect::<Vec<_>>(),
        [a.id(), b.id()]
    );
    assert!(hub.disconnect(a.id()));
    assert_eq!(next(&mut a).await, Next::End(End::Asked));
    assert_eq!(hub.listeners().len(), 1, "not listed while it unwinds");
    hub.drop_device("b");
    assert_eq!(next(&mut b).await, Next::End(End::Dropped));
    let id = a.id();
    drop(a);
    assert!(!hub.disconnect(id));
}

#[tokio::test]
async fn a_phone_that_comes_back_replaces_its_old_connection() {
    let source = FakeSource::new();
    let hub = hub(&source);
    let mut old = hub.join(phone("a")).unwrap();
    let mut new = hub.join(phone("a")).unwrap();
    assert_eq!(next(&mut old).await, Next::End(End::Dropped));
    drop(old);
    source.play_frame(3);
    assert_eq!(sample(&mut new).await, 3);
}

#[tokio::test]
async fn turning_browsers_off_or_changing_the_link_ends_browsers_only() {
    let source = FakeSource::new();
    let hub = hub(&source);
    assert_eq!(hub.browser_key(), None);
    hub.set_browser_enabled(true).unwrap();
    let first = hub.browser_key().unwrap();
    assert_eq!(first.len(), 22, "128 bits");

    let mut p = hub.join(phone("a")).unwrap();
    let mut b = hub.join(browser()).unwrap();
    hub.new_browser_key().unwrap();
    assert_ne!(hub.browser_key().unwrap(), first);
    assert_eq!(next(&mut b).await, Next::End(End::Dropped));

    let second = hub.browser_key();
    let mut b = hub.join(browser()).unwrap();
    hub.set_browser_enabled(false).unwrap();
    assert_eq!(hub.browser_key(), None);
    assert_eq!(next(&mut b).await, Next::End(End::Dropped));
    hub.set_browser_enabled(true).unwrap();
    assert_eq!(hub.browser_key(), second, "the same link works again");

    source.play_frame(9);
    assert_eq!(sample(&mut p).await, 9);
}

#[tokio::test]
async fn a_shared_tab_replaces_the_sound_of_the_computer() {
    let source = FakeSource::new();
    let hub = hub(&source);
    let mut l = hub.join(phone("a")).unwrap();
    source.wait_running(true).await;
    let mut tab = hub.share_tab();
    assert!(hub.tab_shared());
    source.play_frame(1);
    tokio::time::sleep(Duration::from_millis(50)).await;
    let half = vec![2; FRAME_SAMPLES / 2];
    assert_eq!(tab.push(&half), Pushed::Sent);
    assert_eq!(tab.push(&half), Pushed::Sent);
    assert_eq!(sample(&mut l).await, 2, "the computer is not heard");
    drop(tab);
    assert!(!hub.tab_shared());
    source.play_frame(3);
    assert_eq!(sample(&mut l).await, 3);
}

#[tokio::test]
async fn a_tab_ends_when_stopped_or_replaced() {
    let hub = hub(&FakeSource::new());
    let frame = [0; FRAME_SAMPLES];
    let mut old = hub.share_tab();
    let mut new = hub.share_tab();
    assert_eq!(old.push(&frame), Pushed::Replaced);
    drop(old);
    assert!(hub.tab_shared(), "the newer one goes on");
    assert_eq!(new.push(&frame), Pushed::Sent);
    hub.stop_tab();
    assert_eq!(new.push(&frame), Pushed::Stopped);
}

#[test]
fn settings_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("phone-audio.json");
    let store = SpeakerStore::load(path.clone()).unwrap();
    assert!(!path.exists(), "nothing to write yet");
    assert_eq!(store.volume("a"), 100);
    store.set_volume("a", 40).unwrap();
    store.set_volume("b", 0).unwrap();
    store.set_browser_enabled(true).unwrap();

    let again = SpeakerStore::load(path).unwrap();
    assert_eq!((again.volume("a"), again.volume("b")), (40, 0));
    assert_eq!(again.browser_key(), store.browser_key());
    again.forget_device("a").unwrap();
    assert_eq!(again.volume("a"), 100);
}

#[test]
fn a_damaged_file_is_reported_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("phone-audio.json");
    for text in ["{ not json", r#"{"version":9}"#] {
        std::fs::write(&path, text).unwrap();
        assert!(matches!(
            SpeakerStore::load(path.clone()),
            Err(StoreError::Corrupt { .. })
        ));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }
}

#[test]
fn pcm_is_little_endian_at_the_asked_volume() {
    let mut out = vec![1];
    write_pcm(&[1000, -1000, i16::MIN], 100, &mut out);
    assert_eq!(out, [1, 0xE8, 0x03, 0x18, 0xFC, 0x00, 0x80]);
    out.clear();
    write_pcm(&[1000, i16::MIN, i16::MAX], 50, &mut out);
    let half: Vec<u8> = [500i16, -16384, 16383]
        .iter()
        .flat_map(|s| s.to_le_bytes())
        .collect();
    assert_eq!(out, half);
    out.clear();
    write_pcm(&[1000], 0, &mut out);
    assert_eq!(out, [0, 0]);
}

#[tokio::test(start_paused = true)]
async fn a_phone_sent_away_over_a_dead_connection_is_told_when_it_comes_back() {
    let hub = hub(&FakeSource::new());
    let gone = hub.join(phone("a")).unwrap();
    assert!(hub.disconnect(gone.id()));
    drop(gone);
    assert_eq!(hub.join(phone("a")).err(), Some(JoinError::SentAway));
    assert!(hub.join(phone("b")).is_ok(), "only that phone");
    hub.told_to_stay_away("a");
    let again = hub.join(phone("a")).expect("its user wants it back");

    assert!(hub.disconnect(again.id()));
    tokio::time::advance(Duration::from_secs(20)).await;
    assert!(hub.join(phone("a")).is_ok(), "that was long ago");
}

//! Now playing: polls the system's media session on a dedicated thread while someone
//! looks at it and sends phones a `media` message when it changes.

use std::io::Cursor;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use deckstudio_core::icon_store::{IconStore, decode_square};
use deckstudio_core::plugins::MEDIA;
use deckstudio_core::protocol::{MediaMessage, MediaTrack};
use deckstudio_core::server::AgentState;
use deckstudio_media::{MediaSource, NowPlaying, changed};
use image::ImageFormat;

const POLL: Duration = Duration::from_millis(1000);
/// Longest the thread sleeps without looking at the shutdown flag.
const SHUTDOWN_POLL: Duration = Duration::from_millis(200);
/// Side of the cover sent to phones.
const ART_PX: u32 = 160;
/// After this many failed polls in a row the last track is no longer believed.
const MAX_FAILURES: u32 = 5;

/// What phones were last told.
struct Sent {
    at_ms: u64,
    now_playing: Option<NowPlaying>,
}

/// Decides which polls become messages.
#[derive(Default)]
struct Publisher {
    /// `None` until something was sent since media was last wanted.
    sent: Option<Sent>,
    /// Failed polls since the last good one.
    failures: u32,
}

impl Publisher {
    /// The message to send for a poll that returned `next` at `now_ms`, if any. The first
    /// poll always gives one: the state phones hold may date from long ago.
    fn offer(
        &mut self,
        next: Option<NowPlaying>,
        now_ms: u64,
        icons: &IconStore,
    ) -> Option<MediaMessage> {
        self.failures = 0;
        if let Some(sent) = &self.sent {
            let elapsed = now_ms.saturating_sub(sent.at_ms);
            if !changed(sent.now_playing.as_ref(), next.as_ref(), elapsed) {
                return None;
            }
        }
        let message = match &next {
            None => MediaMessage::Nothing,
            Some(n) => MediaMessage::Track(MediaTrack {
                app: n.app.clone(),
                title: n.title.clone(),
                artist: n.artist.clone(),
                album: n.album.clone(),
                playing: n.playing,
                position_ms: n.position_ms,
                duration_ms: n.duration_ms,
                at: now_ms,
                art: n
                    .art
                    .as_deref()
                    .and_then(art_png)
                    .map(|png| icons.put_transient(png)),
            }),
        };
        self.sent = Some(Sent {
            at_ms: now_ms,
            now_playing: next,
        });
        Some(message)
    }

    /// The message to send for a failed poll, if any. Phones keep the last state through a
    /// hiccup; [`MAX_FAILURES`] in a row tell them once that nothing is playing.
    fn offer_failure(&mut self, now_ms: u64) -> Option<MediaMessage> {
        self.failures = self.failures.saturating_add(1);
        if self.failures != MAX_FAILURES
            || matches!(&self.sent, Some(sent) if sent.now_playing.is_none())
        {
            return None;
        }
        self.sent = Some(Sent {
            at_ms: now_ms,
            now_playing: None,
        });
        Some(MediaMessage::Nothing)
    }

    fn forget(&mut self) {
        *self = Self::default();
    }
}

/// Square centre crop, 160×160, PNG. None when the bytes are not an image.
pub fn art_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let square = decode_square(bytes, ART_PX).ok()?;
    let mut png = Vec::new();
    square
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .ok()?;
    Some(png)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Sleeps for `POLL`, waking early (returning `false`) when the agent shuts down.
fn sleep_poll(state: &AgentState) -> bool {
    let deadline = Instant::now() + POLL;
    loop {
        if state.is_shutting_down() {
            return false;
        }
        let now = Instant::now();
        if now >= deadline {
            return true;
        }
        std::thread::sleep((deadline - now).min(SHUTDOWN_POLL));
    }
}

/// One round: polls `source` if anyone looks at media and publishes what changed.
fn step(
    state: &AgentState,
    icons: &IconStore,
    source: &mut dyn MediaSource,
    publisher: &mut Publisher,
) {
    if !state.plugin_on(MEDIA) || !state.media_wanted(now_ms()) {
        publisher.forget();
        // A phone that logs in later must not be shown a track from before the pause.
        state.clear_media();
        return;
    }
    let message = match source.poll() {
        Ok(next) => publisher.offer(next, now_ms(), icons),
        Err(e) => {
            let message = publisher.offer_failure(now_ms());
            // Only the first failure of a streak is logged as a warning.
            if publisher.failures == 1 {
                tracing::warn!("cannot read the media session: {e}");
            } else {
                tracing::debug!("cannot read the media session: {e}");
            }
            message
        }
    };
    if let Some(message) = message {
        match &message {
            MediaMessage::Track(t) => tracing::info!("media: {}", t.title),
            MediaMessage::Nothing => tracing::info!("media: nothing playing"),
        }
        state.publish_media(message);
    }
}

fn run(state: &AgentState, icons: &IconStore, source: &mut dyn MediaSource) {
    let mut publisher = Publisher::default();
    while sleep_poll(state) {
        step(state, icons, source, &mut publisher);
    }
}

/// Starts the media thread; it ends by itself after `state.shutdown()`.
pub fn spawn(state: AgentState, icons: Arc<IconStore>, mut source: Box<dyn MediaSource>) {
    let spawned = std::thread::Builder::new()
        .name("deckstudio-media".into())
        .spawn(move || run(&state, &icons, source.as_mut()));
    if let Err(e) = spawned {
        tracing::error!("cannot start the media watcher: {e}");
    }
}

#[cfg(test)]
mod tests {
    use deckstudio_media::{FakeMedia, MediaError};
    use image::{Rgba, RgbaImage};

    use super::*;
    use crate::test_state::{agent_state, with_plugins};

    /// A 40×20 PNG: a 20×20 blue centre between red sides.
    fn cover() -> Vec<u8> {
        let img = RgbaImage::from_fn(40, 20, |x, _| {
            if (10..30).contains(&x) {
                Rgba([0, 0, 255, 255])
            } else {
                Rgba([255, 0, 0, 255])
            }
        });
        let mut out = Vec::new();
        img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .unwrap();
        out
    }

    fn track(position_ms: u64) -> NowPlaying {
        NowPlaying {
            app: "Spotify".into(),
            title: "Song".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            playing: true,
            position_ms,
            duration_ms: 200_000,
            art: Some(cover()),
        }
    }

    fn icons() -> (tempfile::TempDir, IconStore) {
        let dir = tempfile::tempdir().unwrap();
        let icons = IconStore::open(dir.path().join("icons")).unwrap();
        (dir, icons)
    }

    #[test]
    fn art_png_is_160_square_png_and_rejects_garbage() {
        let png = art_png(&cover()).unwrap();
        assert_eq!(image::guess_format(&png).unwrap(), ImageFormat::Png);
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (160, 160));
        // Cropped, not squeezed: the red sides are gone.
        for (x, y) in [(3, 80), (80, 80), (156, 80)] {
            let p = img.get_pixel(x, y).0;
            assert!(p[2] > 200 && p[0] < 60, "({x},{y}) is {p:?}");
        }

        assert_eq!(art_png(b"not an image"), None);
        assert_eq!(art_png(&[]), None);
        assert_eq!(art_png(&cover()[..40]), None);
    }

    /// Scaling such an image before cropping it would need hundreds of MB, and would blend
    /// the red neighbours into the blue centre pixel.
    #[test]
    fn art_png_crops_an_extremely_long_cover_before_scaling() {
        for (w, h) in [(8191, 1), (1, 8191)] {
            let img = RgbaImage::from_fn(w, h, |x, y| {
                if x + y == 4095 {
                    Rgba([0, 0, 255, 255])
                } else {
                    Rgba([255, 0, 0, 255])
                }
            });
            let mut bytes = Vec::new();
            img.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
                .unwrap();
            let art = image::load_from_memory(&art_png(&bytes).unwrap())
                .unwrap()
                .to_rgba8();
            assert_eq!(art.dimensions(), (160, 160));
            assert!(
                art.pixels().all(|p| p.0 == [0, 0, 255, 255]),
                "{w}x{h}: neighbours leaked in"
            );
        }
    }

    #[test]
    fn task_publishes_track_then_nothing() {
        let (_dir, icons) = icons();
        let mut source = FakeMedia::new([
            Ok(Some(track(10_000))),
            Ok(Some(track(11_000))),
            Ok(None),
            Ok(None),
        ]);
        let mut publisher = Publisher::default();
        let sent: Vec<_> = (0..4)
            .filter_map(|i| publisher.offer(source.poll().unwrap(), 5_000 + i * 1_000, &icons))
            .collect();

        let [MediaMessage::Track(t), MediaMessage::Nothing] = sent.as_slice() else {
            panic!("unexpected messages: {sent:?}");
        };
        let hash = t.art.clone().unwrap();
        assert_eq!(icons.get(&hash), art_png(&cover()));
        assert_eq!(
            *t,
            MediaTrack {
                app: "Spotify".into(),
                title: "Song".into(),
                artist: "Artist".into(),
                album: "Album".into(),
                playing: true,
                position_ms: 10_000,
                duration_ms: 200_000,
                at: 5_000,
                art: Some(hash),
            }
        );
    }

    #[test]
    fn the_first_poll_after_a_pause_in_watching_is_always_sent() {
        let (_dir, icons) = icons();
        let mut publisher = Publisher::default();
        assert!(publisher.offer(Some(track(0)), 0, &icons).is_some());
        // Nobody watched while the song ended: phones must not keep showing it.
        publisher.forget();
        assert_eq!(
            publisher.offer(None, 60_000, &icons),
            Some(MediaMessage::Nothing)
        );
        assert_eq!(publisher.offer(None, 61_000, &icons), None);
    }

    #[test]
    fn five_failed_polls_in_a_row_mean_nothing_is_playing() {
        let (_dir, icons) = icons();
        let mut publisher = Publisher::default();
        assert!(publisher.offer(Some(track(0)), 0, &icons).is_some());
        // A hiccup changes nothing, and a good poll starts the count again.
        for i in 1..=4 {
            assert_eq!(publisher.offer_failure(i * 1_000), None);
        }
        assert_eq!(publisher.offer(Some(track(5_000)), 5_000, &icons), None);
        for i in 6..=9 {
            assert_eq!(publisher.offer_failure(i * 1_000), None);
        }
        assert_eq!(publisher.offer_failure(10_000), Some(MediaMessage::Nothing));
        // Told once, however long it lasts; the next good poll brings the track back.
        for i in 11..=30 {
            assert_eq!(publisher.offer_failure(i * 1_000), None);
        }
        assert!(matches!(
            publisher.offer(Some(track(31_000)), 31_000, &icons),
            Some(MediaMessage::Track(_))
        ));
    }

    #[test]
    fn failures_after_nothing_playing_say_nothing_new() {
        let (_dir, icons) = icons();
        let mut publisher = Publisher::default();
        assert!(publisher.offer(None, 0, &icons).is_some());
        for i in 1..=10 {
            assert_eq!(publisher.offer_failure(i * 1_000), None);
        }
        // Never read since media is wanted: phones may hold an old track.
        publisher.forget();
        let sent: Vec<_> = (11..=20)
            .filter_map(|i| publisher.offer_failure(i * 1_000))
            .collect();
        assert_eq!(sent, [MediaMessage::Nothing]);
    }

    #[test]
    fn the_cached_track_is_dropped_when_nobody_watches() {
        let dir = tempfile::tempdir().unwrap();
        let state = agent_state(dir.path());
        let (_icons_dir, icons) = icons();
        let mut source = FakeMedia::new([
            Ok(Some(track(0))),
            Err(MediaError::Os("gone".into())),
            Ok(Some(track(0))),
        ]);
        let mut publisher = Publisher::default();

        state.touch_preview(now_ms());
        step(&state, &icons, &mut source, &mut publisher);
        assert!(matches!(state.latest_media(), Some(MediaMessage::Track(_))));
        step(&state, &icons, &mut source, &mut publisher);
        assert!(matches!(state.latest_media(), Some(MediaMessage::Track(_))));

        // The page editor was last open long ago and no phone is connected.
        state.touch_preview(0);
        step(&state, &icons, &mut source, &mut publisher);
        assert_eq!(state.latest_media(), None);

        // Watched again: the same track is published anew.
        state.touch_preview(now_ms());
        step(&state, &icons, &mut source, &mut publisher);
        assert!(matches!(state.latest_media(), Some(MediaMessage::Track(_))));
    }

    /// Fails the test when it is read.
    struct Untouched;

    impl MediaSource for Untouched {
        fn poll(&mut self) -> Result<Option<NowPlaying>, MediaError> {
            panic!("read although the plugin is off")
        }
    }

    #[test]
    fn nothing_is_read_while_the_plugin_is_off() {
        let dir = tempfile::tempdir().unwrap();
        let state = with_plugins(dir.path());
        let (_icons_dir, icons) = icons();
        let mut publisher = Publisher::default();
        state.touch_preview(now_ms());
        let mut source = FakeMedia::new([Ok(Some(track(0)))]);
        step(&state, &icons, &mut source, &mut publisher);
        assert!(state.latest_media().is_some());

        state.enable_plugin(MEDIA, false).unwrap();
        step(&state, &icons, &mut Untouched, &mut publisher);
        assert_eq!(state.latest_media(), None);

        state.enable_plugin(MEDIA, true).unwrap();
        let mut source = FakeMedia::new([Ok(Some(track(0)))]);
        step(&state, &icons, &mut source, &mut publisher);
        assert!(state.latest_media().is_some());
    }

    #[test]
    fn a_broken_cover_is_left_out() {
        let (_dir, icons) = icons();
        let next = NowPlaying {
            art: Some(b"garbage".to_vec()),
            ..track(0)
        };
        let Some(MediaMessage::Track(t)) = Publisher::default().offer(Some(next), 0, &icons) else {
            panic!("the track must still be sent");
        };
        assert_eq!(t.art, None);
    }
}

//! What the computer is playing now.
//!
//! Callers use the [`MediaSource`] trait; [`SystemMedia`] is the real source (the
//! Windows media session, nothing elsewhere) and [`FakeMedia`] replays canned results
//! in tests of other crates.

use std::collections::VecDeque;

use thiserror::Error;

#[cfg(windows)]
mod windows;

/// Position jumps up to this size are ordinary playback jitter, not a seek.
const SEEK_MS: u64 = 2000;

/// The current track of the current media session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NowPlaying {
    /// Name of the app that is playing.
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    /// Where playback was when `poll` returned.
    pub position_ms: u64,
    /// 0 when the app does not report a length.
    pub duration_ms: u64,
    /// The cover as an encoded image (PNG, JPEG…).
    pub art: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MediaError {
    #[error("{0}")]
    Os(String),
}

pub trait MediaSource: Send {
    /// What is playing now; `None` without a media session. Synchronous, may block
    /// for a few seconds when the playing app does not answer.
    fn poll(&mut self) -> Result<Option<NowPlaying>, MediaError>;
}

/// The machine's real media session.
#[derive(Default)]
pub struct SystemMedia {
    #[cfg(windows)]
    inner: crate::windows::Backend,
}

impl SystemMedia {
    pub fn new() -> Self {
        Self::default()
    }
}

impl MediaSource for SystemMedia {
    #[cfg(windows)]
    fn poll(&mut self) -> Result<Option<NowPlaying>, MediaError> {
        self.inner.poll()
    }

    #[cfg(not(windows))]
    fn poll(&mut self) -> Result<Option<NowPlaying>, MediaError> {
        Ok(None)
    }
}

/// Replays the given results in order, then reports nothing playing.
pub struct FakeMedia {
    results: VecDeque<Result<Option<NowPlaying>, MediaError>>,
}

impl FakeMedia {
    pub fn new(results: impl IntoIterator<Item = Result<Option<NowPlaying>, MediaError>>) -> Self {
        Self {
            results: results.into_iter().collect(),
        }
    }
}

impl MediaSource for FakeMedia {
    fn poll(&mut self) -> Result<Option<NowPlaying>, MediaError> {
        self.results.pop_front().unwrap_or(Ok(None))
    }
}

/// True when `next` should be sent to phones given the last sent `prev`: any
/// text/playing/duration/art change, appearing or disappearing, or a position more than
/// 2000 ms away from where `prev` would be now (`elapsed_ms` since `prev` was sent,
/// advancing only while playing and never past the end). Without a known duration the
/// position means nothing to a viewer and is ignored.
pub fn changed(prev: Option<&NowPlaying>, next: Option<&NowPlaying>, elapsed_ms: u64) -> bool {
    let (prev, next) = match (prev, next) {
        (Some(prev), Some(next)) => (prev, next),
        (None, None) => return false,
        _ => return true,
    };
    if prev.app != next.app
        || prev.title != next.title
        || prev.artist != next.artist
        || prev.album != next.album
        || prev.playing != next.playing
        || prev.duration_ms != next.duration_ms
        || prev.art != next.art
    {
        return true;
    }
    let advanced = if prev.playing { elapsed_ms } else { 0 };
    let expected = prev
        .position_ms
        .saturating_add(advanced)
        .min(prev.duration_ms);
    next.duration_ms > 0 && expected.abs_diff(next.position_ms) > SEEK_MS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(position_ms: u64) -> NowPlaying {
        NowPlaying {
            app: "Spotify".into(),
            title: "Song".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            playing: true,
            position_ms,
            duration_ms: 200_000,
            art: Some(vec![1, 2, 3]),
        }
    }

    #[test]
    fn changed_on_new_track_pause_and_seek_but_not_on_normal_progress() {
        let prev = track(10_000);
        let is_changed = |next: &NowPlaying| changed(Some(&prev), Some(next), 3_000);
        assert!(!is_changed(&track(13_200)));
        // Exactly 2000 ms off is still normal, one more is a seek; both directions.
        assert!(!is_changed(&track(15_000)));
        assert!(is_changed(&track(15_001)));
        assert!(!is_changed(&track(11_000)));
        assert!(is_changed(&track(10_999)));
        assert!(is_changed(&track(60_000)));

        let edits: [fn(&mut NowPlaying); 7] = [
            |t| t.playing = false,
            |t| t.title = "Other".into(),
            |t| t.artist = "Other".into(),
            |t| t.album = "Other".into(),
            |t| t.app = "Other".into(),
            |t| t.duration_ms += 1,
            |t| t.art = None,
        ];
        for (i, edit) in edits.iter().enumerate() {
            let mut next = track(13_000);
            edit(&mut next);
            assert!(is_changed(&next), "edit {i}");
        }

        assert!(changed(Some(&prev), None, 3_000));
        assert!(changed(None, Some(&prev), 0));
        assert!(!changed(None, None, 3_000));
    }

    #[test]
    fn a_paused_track_is_expected_to_stand_still() {
        let paused = NowPlaying {
            playing: false,
            ..track(10_000)
        };
        assert!(!changed(Some(&paused), Some(&paused), 60_000));
        let moved = NowPlaying {
            position_ms: 70_000,
            ..paused.clone()
        };
        assert!(changed(Some(&paused), Some(&moved), 60_000));
    }

    #[test]
    fn waiting_at_the_end_or_without_a_duration_is_not_a_change() {
        // Played to the end: the position stays at the duration.
        assert!(!changed(
            Some(&track(199_000)),
            Some(&track(200_000)),
            30_000
        ));
        // A live stream: no duration, whatever the position does.
        let live = |position_ms| NowPlaying {
            duration_ms: 0,
            ..track(position_ms)
        };
        assert!(!changed(Some(&live(0)), Some(&live(0)), 30_000));
        assert!(!changed(Some(&live(0)), Some(&live(90_000)), 30_000));
    }

    #[test]
    fn fake_replays_its_results_then_nothing() {
        let err = MediaError::Os("gone".into());
        let mut fake = FakeMedia::new([Ok(Some(track(0))), Err(err.clone())]);
        assert_eq!(fake.poll(), Ok(Some(track(0))));
        assert_eq!(fake.poll(), Err(err));
        assert_eq!(fake.poll(), Ok(None));
    }

    /// Prints what this machine is playing now:
    /// `cargo test -p deckstudio-media -- --ignored --nocapture`.
    #[test]
    #[ignore = "reads the real media session"]
    fn print_system_media() {
        match SystemMedia::new().poll() {
            Ok(Some(t)) => println!(
                "{:?}, art: {:?} bytes",
                NowPlaying {
                    art: None,
                    ..t.clone()
                },
                t.art.map(|a| a.len())
            ),
            other => println!("{other:?}"),
        }
    }
}

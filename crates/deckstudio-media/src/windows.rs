//! Windows: the current session of `GlobalSystemMediaTransportControlsSessionManager`,
//! the one the volume flyout shows.
//!
//! The `windows` crate wraps these WinRT calls as safe functions, and starts the
//! process's multithreaded apartment itself on the first call from a plain thread.

use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::Foundation::{AsyncOperationCompletedHandler, IAsyncOperation};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::core::{Error, HRESULT, Result, RuntimeType};

use crate::{MediaError, NowPlaying};

/// Longest wait for one answer: the playing app serves some of the calls and may hang.
const CALL_TIMEOUT: Duration = Duration::from_secs(2);
/// Covers larger than this are ignored.
const MAX_ART_BYTES: u64 = 10 * 1024 * 1024;
/// `HRESULT_FROM_WIN32(ERROR_TIMEOUT)`.
const TIMED_OUT: HRESULT = HRESULT(0x8007_05B4_u32 as i32);
/// WinRT times count 100 ns ticks.
const TICKS_PER_MS: i64 = 10_000;

#[derive(Default)]
pub struct Backend {
    /// Requested on the first poll and again after a failed one.
    manager: Option<Manager>,
}

impl Backend {
    pub fn poll(&mut self) -> std::result::Result<Option<NowPlaying>, MediaError> {
        self.try_poll().map_err(|e| {
            self.manager = None;
            MediaError::Os(e.to_string())
        })
    }

    fn try_poll(&mut self) -> Result<Option<NowPlaying>> {
        let manager = match &self.manager {
            Some(m) => m,
            None => self.manager.insert(wait(&Manager::RequestAsync()?)?),
        };
        match non_null(manager.GetCurrentSession())? {
            Some(session) => read(&session).map(Some),
            None => Ok(None),
        }
    }
}

fn read(session: &Session) -> Result<NowPlaying> {
    let properties = wait(&session.TryGetMediaPropertiesAsync()?)?;
    let art = non_null(properties.Thumbnail())
        .and_then(|thumbnail| thumbnail.map(|t| read_art(&t)).transpose())
        .unwrap_or_else(|e| {
            tracing::debug!("cannot read the cover: {e}");
            None
        });
    // The position last: it must be as fresh as possible when `poll` returns.
    let playing = session.GetPlaybackInfo()?.PlaybackStatus()? == PlaybackStatus::Playing;
    let timeline = session.GetTimelineProperties()?;
    let start = timeline.StartTime()?.duration;
    let duration_ms = ticks_to_ms(timeline.EndTime()?.duration.saturating_sub(start));
    let position_ms = position_now(
        ticks_to_ms(timeline.Position()?.duration.saturating_sub(start)),
        timeline.LastUpdatedTime()?.unix_millis(),
        unix_now_ms(),
        playing,
        duration_ms,
    );
    Ok(NowPlaying {
        app: app_name(&session.SourceAppUserModelId()?.to_string_lossy()),
        title: properties.Title()?.to_string_lossy(),
        artist: properties.Artist()?.to_string_lossy(),
        album: properties.AlbumTitle()?.to_string_lossy(),
        playing,
        position_ms,
        duration_ms,
        art: art.flatten(),
    })
}

/// The encoded cover; `None` when it is empty or too large.
fn read_art(thumbnail: &IRandomAccessStreamReference) -> Result<Option<Vec<u8>>> {
    let stream = wait(&thumbnail.OpenReadAsync()?)?;
    let size = stream.Size()?;
    if size == 0 || size > MAX_ART_BYTES {
        return Ok(None);
    }
    let reader = DataReader::CreateDataReader(&stream)?;
    let loaded = wait(&reader.LoadAsync(size as u32)?)?;
    let mut bytes = vec![0; loaded as usize];
    reader.ReadBytes(&mut bytes)?;
    reader.Close()?;
    Ok(Some(bytes))
}

/// `IAsyncOperation::join` with a time limit.
fn wait<T: RuntimeType + 'static>(operation: &IAsyncOperation<T>) -> Result<T> {
    let (tx, rx) = mpsc::channel();
    // Runs at once when the operation has already finished.
    operation.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        // Nobody listens any more after a timeout.
        let _ = tx.send(());
        Ok(())
    }))?;
    if rx.recv_timeout(CALL_TIMEOUT).is_err() {
        let _ = operation.Cancel();
        return Err(Error::from_hresult(TIMED_OUT));
    }
    operation.GetResults()
}

/// Getters report a null object as an error whose code is success; that is "absent" here.
fn non_null<T>(result: Result<T>) -> Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.code().is_ok() => Ok(None),
        Err(e) => Err(e),
    }
}

fn ticks_to_ms(ticks: i64) -> u64 {
    u64::try_from(ticks / TICKS_PER_MS).unwrap_or(0)
}

fn unix_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Apps report the position only now and then (on play, pause, seek, or every few
/// seconds), so a playing track has moved on since `updated_ms`. An app that never
/// reported has an `updated_ms` before 1970; its position is taken as it is.
fn position_now(
    reported_ms: u64,
    updated_ms: i64,
    now_ms: i64,
    playing: bool,
    duration_ms: u64,
) -> u64 {
    let since = if playing && updated_ms > 0 {
        u64::try_from(now_ms - updated_ms).unwrap_or(0)
    } else {
        0
    };
    reported_ms.saturating_add(since).min(duration_ms)
}

/// `Spotify.exe` → `Spotify`, `Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic` →
/// `Microsoft.ZuneMusic_8wekyb3d8bbwe`.
fn app_name(id: &str) -> String {
    let id = id.split_once('!').map_or(id, |(package, _)| package);
    match id
        .len()
        .checked_sub(4)
        .and_then(|at| id.split_at_checked(at))
    {
        Some((name, ext)) if ext.eq_ignore_ascii_case(".exe") => name.into(),
        _ => id.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_name_drops_exe_and_app_suffix() {
        assert_eq!(app_name("Spotify.exe"), "Spotify");
        assert_eq!(app_name("VLC.EXE"), "VLC");
        assert_eq!(app_name("Chrome"), "Chrome");
        assert_eq!(
            app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"),
            "Microsoft.ZuneMusic_8wekyb3d8bbwe"
        );
        assert_eq!(app_name("nhạc"), "nhạc");
        assert_eq!(app_name(""), "");
    }

    #[test]
    fn position_moves_on_since_the_last_report_only_while_playing() {
        let now = 1_800_000_000_000;
        assert_eq!(
            position_now(10_000, now - 3_000, now, true, 200_000),
            13_000
        );
        assert_eq!(
            position_now(10_000, now - 3_000, now, false, 200_000),
            10_000
        );
        // Never past the end, never backwards when the clock was set back.
        assert_eq!(
            position_now(10_000, now - 900_000, now, true, 200_000),
            200_000
        );
        assert_eq!(
            position_now(10_000, now + 5_000, now, true, 200_000),
            10_000
        );
        // Never reported (1601).
        assert_eq!(position_now(0, -11_644_473_600_000, now, true, 200_000), 0);
    }

    #[test]
    fn ticks_are_100_ns() {
        assert_eq!(ticks_to_ms(1_800_000_000), 180_000);
        assert_eq!(ticks_to_ms(-5), 0);
        assert_eq!(ticks_to_ms(-50_000), 0);
    }

    #[test]
    fn null_objects_are_absent_and_failures_stay_errors() {
        assert_eq!(non_null(Ok(1)), Ok(Some(1)));
        assert_eq!(non_null::<i32>(Err(Error::empty())), Ok(None));
        let failure = Error::from_hresult(TIMED_OUT);
        assert_eq!(non_null::<i32>(Err(failure.clone())), Err(failure));
    }
}

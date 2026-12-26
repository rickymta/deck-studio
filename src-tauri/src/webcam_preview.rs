//! The small window with the picture of the phone's camera. It opens when a phone starts to send,
//! and closes when it stops. The page in it (`WebcamPreview.tsx`) asks the webcam plugin for
//! the pictures.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use deckstudio_core::persist::write_atomic;
use deckstudio_core::plugins::Plugins;
use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Manager, Monitor, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

/// Also the name by which `main.tsx` knows what to show.
pub const WINDOW: &str = "webcam-preview";
const PLUGIN: &str = "webcam";
const FILE: &str = "webcam-preview.json";
/// A phone that lost its Wi-Fi is back by then; otherwise the camera has stopped.
const GRACE: Duration = Duration::from_secs(5);
/// In logical pixels, without the title bar.
const SIZE: (f64, f64) = (400.0, 225.0);
const MIN_SIZE: (f64, f64) = (240.0, 135.0);
/// To the edges of the screen, the first time.
const MARGIN: f64 = 24.0;
/// About.
const TITLE_BAR: f64 = 40.0;

/// Where the user left the window, in physical pixels; the size is without the title bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Place {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    /// Open the window when a camera starts.
    auto: bool,
    place: Option<Place>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto: true,
            place: None,
        }
    }
}

/// The settings and their file.
pub struct Preview {
    file: Option<PathBuf>,
    settings: Mutex<Settings>,
}

impl Preview {
    /// The defaults when nothing was saved or the file is broken. Without a folder nothing is kept.
    pub fn load(dir: Option<&Path>) -> Self {
        let file = dir.map(|dir| dir.join(FILE));
        let read = file.as_ref().and_then(|file| std::fs::read(file).ok());
        let settings = read.and_then(|read| {
            serde_json::from_slice(&read)
                .inspect_err(|e| tracing::warn!("{FILE} is broken, the defaults are used: {e}"))
                .ok()
        });
        Self {
            file,
            settings: Mutex::new(settings.unwrap_or_default()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Settings> {
        self.settings.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let mut settings = self.lock();
        let before = settings.clone();
        change(&mut settings);
        match &self.file {
            Some(file) if *settings != before => {
                write_atomic(file, &*settings).map_err(|e| e.to_string())
            }
            _ => Ok(()),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Change {
    Open,
    Close,
}

/// When the window opens and closes by itself. One that the user closed stays closed until the
/// camera has really stopped and starts again.
#[derive(Default)]
struct Follow {
    /// A camera is on, or was a moment ago.
    on: bool,
    gone: Option<Instant>,
}

impl Follow {
    fn step(&mut self, sends: bool, auto: bool, now: Instant) -> Option<Change> {
        if sends {
            self.gone = None;
            let starts = !std::mem::replace(&mut self.on, true);
            return (starts && auto).then_some(Change::Open);
        }
        if !self.on {
            return None;
        }
        let gone = *self.gone.get_or_insert(now);
        if now.duration_since(gone) < GRACE {
            return None;
        }
        *self = Self::default();
        Some(Change::Close)
    }
}

/// Whether a phone sends its camera.
fn sends(plugins: &Plugins) -> bool {
    let list = plugins.list();
    let state = list.into_iter().find(|p| p.id == PLUGIN);
    state
        .and_then(|plugin| plugin.state)
        .is_some_and(|state| state["source"].is_object())
}

/// Opens and closes the window from now on.
pub fn spawn(app: AppHandle, plugins: Arc<Plugins>) {
    let mut changes = plugins.changes();
    tauri::async_runtime::spawn(async move {
        let mut follow = Follow::default();
        loop {
            let auto = app.state::<Preview>().lock().auto;
            match follow.step(sends(&plugins), auto, Instant::now()) {
                Some(Change::Open) => {
                    if let Err(e) = open(&app) {
                        tracing::warn!("cannot open the webcam preview: {e}");
                    }
                }
                Some(Change::Close) => close(&app),
                None => {}
            }
            let changed = changes.changed();
            let changed = match follow.gone {
                // Nothing may change any more: look again when the time is up.
                Some(gone) => {
                    let left = (gone + GRACE).saturating_duration_since(Instant::now());
                    tokio::time::timeout(left, changed).await.unwrap_or(Ok(()))
                }
                None => changed.await,
            };
            if changed.is_err() {
                return;
            }
        }
    });
}

/// Opens the window unless it is there, without taking the keyboard from the program in use.
fn open(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    if let Some(window) = app.get_webview_window(WINDOW) {
        return Ok(window);
    }
    let screens = app.available_monitors()?;
    let kept = app.state::<Preview>().lock().place;
    let kept = kept.and_then(|place| {
        let on = |m: &&Monitor| visible_on(&place, *m.position(), *m.size());
        Some((place, screens.iter().find(on)?.scale_factor()))
    });
    let corner = || app.primary_monitor().ok().flatten().map(|m| corner(&m));
    let place = kept.or_else(corner);

    let mut builder = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::default())
        .title("Webcam preview")
        .inner_size(SIZE.0, SIZE.1)
        .min_inner_size(MIN_SIZE.0, MIN_SIZE.1)
        .always_on_top(true)
        .minimizable(false)
        .maximizable(false)
        // Works only for a window that is visible from the start: `show` always takes the focus.
        .focused(false);
    if let Some((place, scale)) = place {
        builder = builder
            .position(f64::from(place.x) / scale, f64::from(place.y) / scale)
            .inner_size(
                f64::from(place.width) / scale,
                f64::from(place.height) / scale,
            );
    }
    let window = builder.build()?;
    if let Some((place, _)) = place {
        // Exactly, also when the screens have different scales.
        window.set_position(PhysicalPosition::new(place.x, place.y))?;
        window.set_size(PhysicalSize::new(place.width, place.height))?;
    }
    Ok(window)
}

/// Whether the title bar can be reached on this screen.
fn visible_on(place: &Place, at: PhysicalPosition<i32>, size: PhysicalSize<u32>) -> bool {
    let inside = |n: i64, from: i32, len: u32| {
        (i64::from(from)..i64::from(from) + i64::from(len)).contains(&n)
    };
    let middle = i64::from(place.x) + i64::from(place.width) / 2;
    inside(middle, at.x, size.width) && inside(i64::from(place.y) + 10, at.y, size.height)
}

/// The lower right corner of the screen, above the taskbar, and the scale there.
fn corner(screen: &Monitor) -> (Place, f64) {
    let (area, scale) = (screen.work_area(), screen.scale_factor());
    let pixels = |n: f64| (n * scale) as i32;
    let (width, height) = (pixels(SIZE.0), pixels(SIZE.1));
    let right = area.position.x + area.size.width as i32;
    let bottom = area.position.y + area.size.height as i32;
    let place = Place {
        x: right - width - pixels(MARGIN),
        y: bottom - height - pixels(MARGIN + TITLE_BAR),
        width: width as u32,
        height: height as u32,
    };
    (place, scale)
}

fn close(app: &AppHandle) {
    keep_place(app);
    if let Some(window) = app.get_webview_window(WINDOW)
        && let Err(e) = window.destroy()
    {
        tracing::warn!("cannot close the webcam preview: {e}");
    }
}

/// Remembers where the window is, if it is open. Call before it closes.
pub fn keep_place(app: &AppHandle) {
    let Some(window) = app.get_webview_window(WINDOW) else {
        return;
    };
    let (Ok(at), Ok(size)) = (window.outer_position(), window.inner_size()) else {
        return;
    };
    let place = Place {
        x: at.x,
        y: at.y,
        width: size.width,
        height: size.height,
    };
    let kept = app.state::<Preview>().change(|s| s.place = Some(place));
    if let Err(e) = kept {
        tracing::warn!("cannot save the place of the webcam preview: {e}");
    }
}

// `async`: on Windows a window cannot be made in a command that blocks the main thread.
#[tauri::command]
pub async fn show_webcam_preview(app: AppHandle) -> Result<(), String> {
    open(&app)
        .and_then(|window| window.set_focus())
        .map_err(|e| format!("The preview could not be opened: {e}"))
}

/// Whether the window opens by itself.
#[tauri::command]
pub fn webcam_preview_auto(preview: State<'_, Preview>) -> bool {
    preview.lock().auto
}

#[tauri::command]
pub fn set_webcam_preview_auto(preview: State<'_, Preview>, on: bool) -> Result<(), String> {
    preview
        .change(|s| s.auto = on)
        .map_err(|e| format!("This could not be saved: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn opens_with_the_camera_and_closes_after_it() {
        let (mut follow, now) = (Follow::default(), Instant::now());
        assert_eq!(follow.step(false, true, now), None);
        assert_eq!(follow.step(true, true, now), Some(Change::Open));
        // Every change of the state comes here. A window closed by the user stays closed.
        assert_eq!(follow.step(true, true, now), None);
        // The Wi-Fi of the phone was away.
        assert_eq!(follow.step(false, true, now), None);
        assert_eq!(follow.step(true, true, now + 2 * SECOND), None);
        // The time starts again with every gap.
        assert_eq!(follow.step(false, true, now + 4 * SECOND), None);
        assert_eq!(follow.step(false, true, now + 8 * SECOND), None);
        let end = now + 4 * SECOND + GRACE;
        assert_eq!(follow.step(false, true, end), Some(Change::Close));
        assert_eq!(follow.step(false, true, end + GRACE), None);
        assert_eq!(follow.step(true, true, end), Some(Change::Open));
    }

    #[test]
    fn stays_away_when_it_is_not_wanted() {
        let (mut follow, now) = (Follow::default(), Instant::now());
        assert_eq!(follow.step(true, false, now), None);
        // Turned on while the camera runs: from the next time on.
        assert_eq!(follow.step(true, true, now), None);
        // One opened with the button closes all the same.
        assert_eq!(follow.step(false, false, now), None);
        let end = now + GRACE;
        assert_eq!(follow.step(false, false, end), Some(Change::Close));
    }

    #[test]
    fn is_not_put_on_a_screen_that_is_gone() {
        let screen = |x, y| (PhysicalPosition::new(x, y), PhysicalSize::new(1920, 1080));
        let at = |x, y| Place {
            x,
            y,
            width: 400,
            height: 225,
        };
        let visible = |place: Place, screens: &[(PhysicalPosition<i32>, PhysicalSize<u32>)]| {
            screens
                .iter()
                .any(|(at, size)| visible_on(&place, *at, *size))
        };
        let both = [screen(0, 0), screen(-1920, 0)];
        assert!(visible(at(1500, 800), &both));
        assert!(visible(at(-1000, 0), &both));
        assert!(!visible(at(-1000, 0), &both[..1]));
        assert!(!visible(at(100, 1075), &both));
        assert!(!visible(at(1800, 100), &both));
        assert!(!visible(at(i32::MAX, i32::MIN), &both));
    }

    #[test]
    fn settings_are_kept_and_a_broken_file_means_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let preview = Preview::load(Some(dir.path()));
        assert_eq!(*preview.lock(), Settings::default());
        preview.change(|s| s.auto = false).unwrap();
        assert!(!Preview::load(Some(dir.path())).lock().auto);

        std::fs::write(dir.path().join(FILE), "{").unwrap();
        assert_eq!(*Preview::load(Some(dir.path())).lock(), Settings::default());
        Preview::load(None).change(|s| s.auto = false).unwrap();
    }
}

//! Whether the main window is on screen, for work that only makes sense while someone
//! looks at it.
//!
//! The UI is told through an event: on Windows the webview is not told when its window is
//! hidden, so the page's own `document.visibilityState` can stay `visible` in the tray.

use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Emitter, Manager};

use crate::tray::MAIN_WINDOW;

/// Frontend event; the payload is whether the main window is on screen.
const WINDOW_SHOWN_EVENT: &str = "window-shown";

/// The last state the UI was told.
#[derive(Default)]
pub struct Reported(Mutex<Option<bool>>);

impl Reported {
    /// Records `shown`; whether it differs from the last one.
    fn changes_to(&self, shown: bool) -> bool {
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        last.replace(shown) != Some(shown)
    }
}

/// A minimized window still counts as visible to the system.
fn on_screen(visible: bool, minimized: bool) -> bool {
    visible && !minimized
}

/// Whether the main window is neither hidden in the tray nor minimized.
pub fn is_shown(app: &AppHandle) -> bool {
    app.get_webview_window(MAIN_WINDOW).is_some_and(|w| {
        on_screen(
            w.is_visible().unwrap_or(false),
            w.is_minimized().unwrap_or(false),
        )
    })
}

/// Tells the UI whether the window is on screen, if that changed.
pub fn report(app: &AppHandle, shown: bool) {
    if app.state::<Reported>().changes_to(shown)
        && let Err(e) = app.emit(WINDOW_SHOWN_EVENT, shown)
    {
        tracing::warn!("cannot emit {WINDOW_SHOWN_EVENT}: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_and_minimized_windows_are_off_screen() {
        assert!(on_screen(true, false));
        assert!(!on_screen(true, true));
        assert!(!on_screen(false, false));
        assert!(!on_screen(false, true));
    }

    #[test]
    fn only_changes_are_reported() {
        let reported = Reported::default();
        let changes = [true, true, false, false, true].map(|shown| reported.changes_to(shown));
        assert_eq!(changes, [true, false, true, false, true]);
    }
}

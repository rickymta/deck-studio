//! System tray icon: tooltip with the live connection count and an open/add/quit menu.

use deckstudio_core::server::AgentState;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::broadcast::error::RecvError;

use crate::window_shown;

pub const MAIN_WINDOW: &str = "main";
const MENU_OPEN: &str = "open";
const MENU_ADD: &str = "add";
const MENU_QUIT: &str = "quit";
/// Frontend event that makes the pairing panel start pairing.
const ADD_DEVICE_EVENT: &str = "tray-add-device";

/// Tooltip shown on the tray icon for `connected` live sessions.
pub fn tooltip_text(connected: usize) -> String {
    match connected {
        0 => "DeckStudio — no devices connected".to_owned(),
        1 => "DeckStudio — 1 device connected".to_owned(),
        n => format!("DeckStudio — {n} devices connected"),
    }
}

/// Shows and focuses the main window (it may be hidden in the tray).
pub fn show_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };
    match window.unminimize().and_then(|()| window.show()) {
        Ok(()) => window_shown::report(app, true),
        Err(e) => tracing::warn!("cannot show main window: {e}"),
    }
    if let Err(e) = window.set_focus() {
        tracing::warn!("cannot focus main window: {e}");
    }
}

/// Creates the tray icon; keeps its tooltip in sync with `state` when the agent is running.
pub fn setup(app: &AppHandle, state: Option<&AgentState>) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, MENU_OPEN, "Open DeckStudio", true, None::<&str>)?;
    let add = MenuItem::with_id(app, MENU_ADD, "Add device…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &add, &quit])?;

    let initial = state.map_or(0, AgentState::connected);
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip(tooltip_text(initial))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_OPEN => show_main_window(app),
            MENU_ADD => {
                show_main_window(app);
                if let Err(e) = app.emit(ADD_DEVICE_EVENT, ()) {
                    tracing::warn!("cannot emit {ADD_DEVICE_EVENT}: {e}");
                }
            }
            MENU_QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let tray = builder.build(app)?;

    if let Some(state) = state {
        watch_connections(tray, state.clone());
    }
    Ok(())
}

/// Refreshes the tooltip after every agent event.
fn watch_connections(tray: TrayIcon, state: AgentState) {
    let mut events = state.subscribe();
    tauri::async_runtime::spawn(async move {
        // Lagged only means events were missed; the tooltip reads the live count anyway.
        while let Ok(_) | Err(RecvError::Lagged(_)) = events.recv().await {
            if let Err(e) = tray.set_tooltip(Some(tooltip_text(state.connected()))) {
                tracing::debug!("cannot update tray tooltip: {e}");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltip_text_counts_connections() {
        assert_eq!(tooltip_text(0), "DeckStudio — no devices connected");
        assert_eq!(tooltip_text(1), "DeckStudio — 1 device connected");
        assert_eq!(tooltip_text(2), "DeckStudio — 2 devices connected");
    }
}

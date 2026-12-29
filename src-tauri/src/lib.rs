//! DeckStudio desktop shell: runs the agent server and exposes its status to the UI.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use deckstudio_audio::{AudioControl, SystemAudio, SystemLoopback};
use deckstudio_core::audio_watch::SystemAudioWatcher;
use deckstudio_core::dashboard::DashboardStore;
use deckstudio_core::deck_store::DeckStore;
use deckstudio_core::devices::{DeviceStore, StoreError};
use deckstudio_core::discovery::{Advertiser, advertise};
use deckstudio_core::dispatcher::{Actions, ObsClientControl, SystemLauncher};
use deckstudio_core::icon_store::IconStore;
use deckstudio_core::input::{InputBackend, InputError};
use deckstudio_core::launcher::Launcher;
use deckstudio_core::live::LiveHub;
use deckstudio_core::obs::{ObsClient, keep_watched_in_sync, watched_from};
use deckstudio_core::obs_settings::{ObsSettings, ObsSettingsStore, SecretStore};
use deckstudio_core::pairing::PairingManager;
use deckstudio_core::panel::first_run_panel;
use deckstudio_core::panel_store::PanelStore;
use deckstudio_core::runner::{BrightnessControl, ProcessRunner, SystemBrightness, SystemPower};
use deckstudio_core::server::{AgentState, bind, serve};
use deckstudio_core::speaker::SpeakerHub;
use deckstudio_core::speaker_store::SpeakerStore;
use deckstudio_core::timers::{SystemClock, Timers};
use deckstudio_input::EnigoBackend;
use deckstudio_media::SystemMedia;
use deckstudio_sensors::SystemProcesses;
use deckstudio_sound::{RodioOut, SoundPlayer, SoundStore};
use serde::Serialize;
use tauri::{Emitter, LogicalSize, Manager, State};
use tokio::sync::broadcast::error::RecvError;

mod alerts_task;
mod browsers;
mod cable_cmd;
mod config_dir;
mod dashboard_cmd;
mod deck_cmd;
mod media_task;
mod obs_cmd;
mod pairing_cmd;
mod panel_cmd;
mod phone_audio_cmd;
mod plugins_cmd;
mod sampler;
mod secret_store;
#[cfg(test)]
mod test_state;
mod tray;
mod weather_task;
mod webcam_preview;
mod window_shown;

pub use cable_cmd::answer_installer;
use config_dir::config_dir;
use deck_cmd::DeckApi;

const DEFAULT_PORT: u16 = 8787;
/// How often the system volume and mute states are read.
const AUDIO_POLL: Duration = Duration::from_millis(500);

/// What the OBS settings commands (Task 7) work on: the connection, its settings, the
/// password store and the live state everything writes to.
#[derive(Clone)]
struct ObsParts {
    client: Arc<ObsClient>,
    settings: Arc<ObsSettingsStore>,
    /// Why `obs.json` could not be read (OBS is then disabled), if it could not.
    settings_error: Option<String>,
    secrets: Arc<dyn SecretStore>,
    hub: Arc<LiveHub>,
    audio: Arc<dyn AudioControl>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub addresses: Vec<String>,
    pub port: u16,
    pub connected: usize,
    pub error: Option<String>,
    pub agent_id: Option<String>,
    /// The configuration folder in use.
    pub config_dir: Option<String>,
}

/// Shared with the UI: the running server (if any) plus the port and any startup error.
struct Agent {
    state: Option<AgentState>,
    /// Commands of the button editor; `None` when the agent failed to start.
    deck_api: Option<Arc<DeckApi>>,
    /// OBS client, settings, password store and live hub; `None` when the agent failed to start.
    obs: Option<ObsParts>,
    /// Why `phone-audio.json` could not be read (its settings are then not kept), if so.
    speaker_error: Option<String>,
    port: u16,
    error: Option<String>,
    /// One HTTP client for every request (`None` if TLS setup failed).
    http: Option<reqwest::Client>,
    /// Process readings of the page editor's preview.
    processes: Arc<Mutex<SystemProcesses>>,
    /// Keeps the mDNS advertisement alive; dropped on quit so the goodbye packet goes out.
    advertiser: Mutex<Option<Advertiser>>,
    /// Set once the orderly shutdown has started.
    exiting: AtomicBool,
    /// Set when the shutdown finished and the next exit request may proceed.
    exit_ready: AtomicBool,
}

/// Longest the quit waits for sessions to release their keys.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(1);
/// Extra time after the last session left, for the main-thread key releases to run.
const SHUTDOWN_SETTLE: Duration = Duration::from_millis(200);

/// First exit request: release held keys, say goodbye on mDNS, then exit for real.
/// The event loop keeps running meanwhile (key releases go through the main thread).
fn begin_shutdown(app: &tauri::AppHandle) {
    let agent = app.state::<Agent>();
    if agent.exiting.swap(true, Ordering::SeqCst) {
        return; // already shutting down; the pending exit will follow
    }
    if let Some(state) = &agent.state {
        state.shutdown();
    }
    drop(
        agent
            .advertiser
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take(),
    );
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let agent = app.state::<Agent>();
        // Takes at most as long as a plugin may need to end (3 s).
        let plugins = agent.state.as_ref().and_then(|s| s.plugins().cloned());
        let plugins = tauri::async_runtime::spawn_blocking(move || {
            if let Some(plugins) = plugins {
                plugins.shutdown();
            }
        });
        let deadline = tokio::time::Instant::now() + SHUTDOWN_WAIT;
        if let Some(state) = &agent.state {
            while state.connected() > 0 && tokio::time::Instant::now() < deadline {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }
        tokio::time::sleep(SHUTDOWN_SETTLE).await;
        let _ = plugins.await;
        agent.exit_ready.store(true, Ordering::SeqCst);
        app.exit(0);
    });
}

/// The Android app to offer to phones: the one shipped with the installer (see release.yml), or
/// in a development build the APK last built from this checkout.
fn apk_file(app: &tauri::AppHandle) -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        let built = "../android/app/build/outputs/apk/debug/app-debug.apk";
        return Some(Path::new(env!("CARGO_MANIFEST_DIR")).join(built));
    }
    app.path()
        .resolve("deckstudio.apk", tauri::path::BaseDirectory::Resource)
        .ok()
}

fn port_from_env() -> u16 {
    std::env::var("DECKSTUDIO_PORT")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(DEFAULT_PORT)
}

/// Non-loopback IPv4 addresses of this machine.
fn lan_ipv4_addresses() -> Vec<Ipv4Addr> {
    local_ip_address::list_afinet_netifas()
        .map(|ifaces| {
            ifaces
                .into_iter()
                .filter_map(|(_, ip)| match ip {
                    IpAddr::V4(v4) if !v4.is_loopback() => Some(v4),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn lan_addresses() -> Vec<String> {
    lan_ipv4_addresses()
        .iter()
        .map(Ipv4Addr::to_string)
        .collect()
}

/// macOS needs keyboard-layout lookups (Text Services Manager) on the main thread.
#[cfg(target_os = "macos")]
fn create_backend(app_handle: &tauri::AppHandle) -> Result<EnigoBackend, InputError> {
    let handle = app_handle.clone();
    EnigoBackend::with_main_thread_runner(Arc::new(move |job| {
        if let Err(e) = handle.run_on_main_thread(job) {
            tracing::warn!("cannot schedule input job on the main thread: {e}");
        }
    }))
}

#[cfg(not(target_os = "macos"))]
fn create_backend(_app_handle: &tauri::AppHandle) -> Result<EnigoBackend, InputError> {
    EnigoBackend::new()
}

/// A running agent: its state, the button-editor commands and the mDNS advertisement.
struct Started {
    state: AgentState,
    icons: Arc<IconStore>,
    deck_api: Arc<DeckApi>,
    obs: ObsParts,
    speaker_error: Option<String>,
    advertiser: Option<Advertiser>,
}

/// Starts the server. Failures are returned as the message shown in the UI.
fn start_server(
    port: u16,
    app_handle: &tauri::AppHandle,
    http: Option<reqwest::Client>,
) -> Result<Started, String> {
    let config_dir =
        config_dir().ok_or_else(|| "Cannot find the user configuration folder".to_owned())?;
    let devices =
        DeviceStore::load_or_create(config_dir.join("devices.json")).map_err(|e| e.to_string())?;
    let dashboard = DashboardStore::load_or_create(config_dir.join("dashboard.json"))
        .map_err(|e| e.to_string())?;
    // A corrupt deck.json is reported (and left untouched) instead of being replaced.
    let deck = Arc::new(
        DeckStore::load_or_create(config_dir.join("deck.json"))
            .map_err(|e| deck_cmd::deck_load_message(&e))?,
    );
    // Same for panel.json; the first run picks its pages from the stored slides and the deck.
    let panel = Arc::new(
        PanelStore::load_or_create(config_dir.join("panel.json"), || {
            first_run_panel(&dashboard.slides(), &deck.get())
        })
        .map_err(|e| panel_load_message(&e))?,
    );
    let icons = Arc::new(IconStore::open(config_dir.join("icons")).map_err(|e| e.to_string())?);
    let sound_store =
        Arc::new(SoundStore::open(config_dir.join("sounds")).map_err(|e| e.to_string())?);
    let sounds = Arc::new(SoundPlayer::new(Arc::new(RodioOut::new())));
    let backend: Arc<dyn InputBackend> = Arc::new(
        create_backend(app_handle).map_err(|e| format!("Cannot simulate keyboard input: {e}"))?,
    );
    let launcher: Arc<dyn Launcher> = Arc::new(SystemLauncher);
    // A corrupt obs.json does not stop the agent: OBS stays disabled, the file is left
    // untouched and the message is kept for the OBS settings UI.
    let (obs_settings, obs_settings_error) =
        match ObsSettingsStore::load_or_create(config_dir.join("obs.json")) {
            Ok(store) => (Arc::new(store), None),
            Err(e) => {
                let message = obs_load_message(&e);
                tracing::error!("{message}");
                (
                    Arc::new(ObsSettingsStore::in_memory(ObsSettings::default())),
                    Some(message),
                )
            }
        };
    let secrets = secret_store::open_secret_store(config_dir.join("obs.secret"));
    // Bind before spawning any background task: a failed bind must not leave watchers behind.
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port);
    let listener = tauri::async_runtime::block_on(bind(addr)).map_err(|e| e.to_string())?;
    let hub = Arc::new(LiveHub::new());
    let (watched_tx, watched_rx) = tokio::sync::watch::channel(watched_from(&deck.get()));
    // The client and the watchers spawn tasks: create them inside the app's runtime.
    let obs_client = tauri::async_runtime::block_on(async {
        keep_watched_in_sync(deck.clone(), watched_tx);
        ObsClient::spawn(
            obs_settings.clone(),
            secrets.clone(),
            hub.clone(),
            watched_rx,
        )
    });
    let obs_control = Arc::new(ObsClientControl::new(
        obs_client.clone(),
        tauri::async_runtime::handle().inner().clone(),
    ));
    let audio: Arc<dyn AudioControl> = Arc::new(SystemAudio::new());
    tauri::async_runtime::block_on(async {
        SystemAudioWatcher::spawn(audio.clone(), hub.clone(), AUDIO_POLL);
    });
    let audio_control = audio.clone();
    // Pomodoro: the end time lives here; a finished timer raises a desktop notification.
    let notifier = alerts_task::TauriNotify(app_handle.clone());
    let timers = Arc::new(Timers::new(
        Arc::new(SystemClock::new()),
        hub.clone(),
        Box::new(move |_| {
            alerts_task::Notify::notify(&notifier, "Pomodoro finished", "Time for a break.");
        }),
    ));
    tauri::async_runtime::block_on(async {
        timers.spawn(deck.clone());
    });
    // Whether the screen brightness can be changed is probed once, off the setup thread
    // (PowerShell is slow to start); until then the brightness buttons stay dark.
    let brightness: Arc<dyn BrightnessControl> = Arc::new(SystemBrightness);
    {
        let (brightness, hub) = (brightness.clone(), hub.clone());
        std::thread::spawn(move || hub.set_brightness_available(brightness.probe()));
    }
    let actions = Actions {
        runner: Arc::new(ProcessRunner::new(hub.clone())),
        power: Arc::new(SystemPower),
        brightness,
        timers,
    };
    // A corrupt phone-audio.json does not stop the agent either; the file is left untouched.
    let (speaker_store, speaker_error) =
        match SpeakerStore::load(config_dir.join("phone-audio.json")) {
            Ok(store) => (store, None),
            Err(e) => {
                let message = phone_audio_load_message(&e);
                tracing::error!("{message}");
                (SpeakerStore::in_memory(), Some(message))
            }
        };
    let speaker = SpeakerHub::new(Arc::new(SystemLoopback), speaker_store);
    let name = gethostname::gethostname().to_string_lossy().into_owned();
    let state = AgentState::new(
        deck.clone(),
        icons.clone(),
        backend.clone(),
        launcher.clone(),
        sounds.clone(),
        sound_store.clone(),
        hub.clone(),
        obs_control,
        audio.clone(),
        Arc::new(devices),
        Arc::new(PairingManager::new()),
        Arc::new(dashboard),
        panel,
        name.clone(),
        env!("CARGO_PKG_VERSION").to_string(),
    )
    .with_actions(actions.clone())?
    .with_apk(apk_file(app_handle))
    .with_speaker(speaker)
    .with_plugins(plugins_cmd::load(config_dir, http));
    let serving = state.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = serve(listener, serving).await {
            tracing::error!("server stopped: {e}");
        }
    });
    let advertiser = match advertise(&state.devices().agent_id(), &name, port) {
        Ok(advertiser) => Some(advertiser),
        Err(e) => {
            tracing::warn!("mDNS advertisement failed: {e}");
            None
        }
    };
    let deck_api = Arc::new(
        DeckApi::new(deck, icons.clone(), sound_store, backend, launcher, sounds)
            .with_actions(actions),
    );
    Ok(Started {
        state,
        icons,
        deck_api,
        obs: ObsParts {
            client: obs_client,
            settings: obs_settings,
            settings_error: obs_settings_error,
            secrets,
            hub,
            audio: audio_control,
        },
        speaker_error,
        advertiser,
    })
}

/// The message shown in the UI when `panel.json` cannot be opened.
fn panel_load_message(e: &StoreError) -> String {
    match e {
        StoreError::Corrupt { path, reason } => format!(
            "panel.json is corrupt: {reason} — fix or delete the file at {}",
            path.display()
        ),
        other => other.to_string(),
    }
}

/// The message shown in the UI when `obs.json` cannot be opened.
fn obs_load_message(e: &StoreError) -> String {
    match e {
        StoreError::Corrupt { path, reason } => format!(
            "obs.json is corrupt: {reason} — fix or delete the file at {}",
            path.display()
        ),
        other => other.to_string(),
    }
}

/// The message shown in the UI when `phone-audio.json` cannot be opened.
fn phone_audio_load_message(e: &StoreError) -> String {
    match e {
        StoreError::Corrupt { path, reason } => format!(
            "phone-audio.json is corrupt: {reason} — fix or delete the file at {}. Until then, \
             changes here are lost when DeckStudio closes.",
            path.display()
        ),
        other => other.to_string(),
    }
}

/// Forwards agent events to the UI as `devices-changed`.
fn forward_events(app: tauri::AppHandle, state: &AgentState) {
    let mut events = state.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) => {
                    if let Some(payload) = pairing_cmd::event_payload(&event)
                        && let Err(e) = app.emit("devices-changed", payload)
                    {
                        tracing::debug!("cannot emit devices-changed: {e}");
                    }
                }
                // Missed some events: the UI refreshes the whole list anyway.
                Err(RecvError::Lagged(_)) => {
                    let _ = app.emit("devices-changed", serde_json::json!({ "kind": "lagged" }));
                }
                Err(RecvError::Closed) => break,
            }
        }
    });
}

/// Forwards every deck store change (from any source) to the UI as `deck-changed`.
fn forward_deck_events(app: tauri::AppHandle, state: &AgentState) {
    let mut events = state.deck().subscribe();
    tauri::async_runtime::spawn(async move {
        // A missed event still means "the deck changed": same refresh.
        while let Ok(()) | Err(RecvError::Lagged(_)) = events.recv().await {
            if let Err(e) = app.emit("deck-changed", ()) {
                tracing::debug!("cannot emit deck-changed: {e}");
            }
        }
    });
}

/// Forwards dashboard store changes to the UI as `dashboard-changed`.
fn forward_dashboard_events(app: tauri::AppHandle, state: &AgentState) {
    let mut events = state.dashboard().subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            let payload = match events.recv().await {
                Ok(event) => dashboard_cmd::event_payload(&event),
                // Missed some events: tell the UI to refresh everything it shows.
                Err(RecvError::Lagged(_)) => {
                    for kind in ["agenda", "slides", "place", "alerts"] {
                        let _ = app.emit("dashboard-changed", serde_json::json!({ "kind": kind }));
                    }
                    continue;
                }
                Err(RecvError::Closed) => break,
            };
            if let Err(e) = app.emit("dashboard-changed", payload) {
                tracing::debug!("cannot emit dashboard-changed: {e}");
            }
        }
    });
}

#[tauri::command]
fn server_info(agent: State<'_, Agent>) -> ServerInfo {
    ServerInfo {
        addresses: lan_addresses(),
        port: agent.port,
        connected: agent.state.as_ref().map_or(0, AgentState::connected),
        error: agent.error.clone(),
        agent_id: agent.state.as_ref().map(|s| s.devices().agent_id()),
        config_dir: config_dir().map(|dir| dir.display().to_string()),
    }
}

/// Logs to stderr; `RUST_LOG` overrides the default `info` level.
fn init_tracing() {
    use tracing_subscriber::EnvFilter;
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    // Ignore the error: a subscriber may already be installed (e.g. in tests).
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init();
}

/// The window never opens smaller than this (logical pixels).
const MIN_WINDOW: (f64, f64) = (900.0, 600.0);

/// The first and the smallest size of the window (logical pixels): 80 % of the screen, and
/// [`MIN_WINDOW`] or the whole screen where that is smaller.
fn window_sizes(screen_width: f64, screen_height: f64, scale: f64) -> [(f64, f64); 2] {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let (width, height) = (screen_width / scale, screen_height / scale);
    let least = (MIN_WINDOW.0.min(width), MIN_WINDOW.1.min(height));
    let first = (
        (width * 0.8).round().max(least.0),
        (height * 0.8).round().max(least.1),
    );
    [first, least]
}

/// Sizes the main window to 80 % of its screen, centres it and shows it. The window is created
/// hidden (`tauri.conf.json`) so it does not flash at the fallback size. Without monitor
/// information it keeps the configured size. It is always shown, whatever fails.
fn size_main_window(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten());
    if let Some(monitor) = monitor {
        let size = monitor.size();
        let [(w, h), (min_w, min_h)] = window_sizes(
            f64::from(size.width),
            f64::from(size.height),
            monitor.scale_factor(),
        );
        if let Err(e) = window
            .set_min_size(Some(LogicalSize::new(min_w, min_h)))
            .and_then(|()| window.set_size(LogicalSize::new(w, h)))
            .and_then(|()| window.center())
        {
            tracing::warn!("cannot size window: {e}");
        }
    }
    match window.show() {
        Ok(()) => window_shown::report(app, true),
        Err(e) => tracing::warn!("cannot show window: {e}"),
    }
}

pub fn run() {
    init_tracing();
    tauri::Builder::default()
        .manage(window_shown::Reported::default())
        .manage(webcam_preview::Preview::load(config_dir().as_deref()))
        .setup(|app| {
            size_main_window(app.handle());
            let port = port_from_env();
            let http = match deckstudio_weather::build_client() {
                Ok(client) => Some(client),
                Err(e) => {
                    tracing::error!("weather and downloads disabled, no HTTP client: {e}");
                    None
                }
            };
            let (state, deck_api, obs, speaker_error, advertiser, error) =
                match start_server(port, app.handle(), http.clone()) {
                    Ok(Started {
                        state,
                        icons,
                        deck_api,
                        obs,
                        speaker_error,
                        advertiser,
                    }) => {
                        forward_events(app.handle().clone(), &state);
                        forward_deck_events(app.handle().clone(), &state);
                        forward_dashboard_events(app.handle().clone(), &state);
                        obs_cmd::spawn_forwarders(app.handle().clone(), &obs);
                        sampler::spawn(state.clone());
                        media_task::spawn(state.clone(), icons, Box::new(SystemMedia::new()));
                        match config_dir() {
                            Some(dir) => {
                                alerts_task::spawn(app.handle().clone(), state.clone(), dir);
                            }
                            None => tracing::error!("alerts disabled, no configuration folder"),
                        }
                        if let Some(client) = http.clone() {
                            weather_task::spawn(app.handle().clone(), state.clone(), client);
                        }
                        if let Some(plugins) = state.plugins() {
                            webcam_preview::spawn(app.handle().clone(), plugins.clone());
                            plugins_cmd::spawn(
                                app.handle().clone(),
                                plugins.clone(),
                                obs.client.clone(),
                            );
                        }
                        (
                            Some(state),
                            Some(deck_api),
                            Some(obs),
                            speaker_error,
                            advertiser,
                            None,
                        )
                    }
                    Err(message) => {
                        tracing::error!("{message}");
                        eprintln!("deckstudio: {message}");
                        (None, None, None, None, None, Some(message))
                    }
                };
            tray::setup(app.handle(), state.as_ref())?;
            app.manage(Agent {
                state,
                deck_api,
                obs,
                speaker_error,
                port,
                error,
                http,
                processes: Arc::new(Mutex::new(SystemProcesses::new())),
                advertiser: Mutex::new(advertiser),
                exiting: AtomicBool::new(false),
                exit_ready: AtomicBool::new(false),
            });
            Ok(())
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .on_window_event(|window, event| match event {
            // This one really closes; the camera goes on.
            tauri::WindowEvent::CloseRequested { .. }
                if window.label() == webcam_preview::WINDOW =>
            {
                webcam_preview::keep_place(window.app_handle());
            }
            // Closing the window keeps the agent running in the tray; "Quit" exits.
            tauri::WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                match window.hide() {
                    Ok(()) => window_shown::report(window.app_handle(), false),
                    Err(e) => tracing::warn!("cannot hide window: {e}"),
                }
            }
            // Minimizing and restoring have no event of their own.
            tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Focused(_) => {
                let app = window.app_handle();
                window_shown::report(app, window_shown::is_shown(app));
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            server_info,
            pairing_cmd::app_download,
            pairing_cmd::start_pairing,
            pairing_cmd::cancel_pairing,
            pairing_cmd::list_devices,
            pairing_cmd::revoke_device,
            phone_audio_cmd::phone_audio,
            phone_audio_cmd::play_on_phone,
            phone_audio_cmd::set_speaker_volume,
            phone_audio_cmd::disconnect_listener,
            phone_audio_cmd::set_browser_listening,
            phone_audio_cmd::new_browser_link,
            phone_audio_cmd::tab_browsers,
            phone_audio_cmd::open_tab_page,
            phone_audio_cmd::stop_tab,
            plugins_cmd::plugins,
            plugins_cmd::plugins_problem,
            plugins_cmd::plugin_call,
            plugins_cmd::install_plugin,
            plugins_cmd::uninstall_plugin,
            plugins_cmd::enable_plugin,
            plugins_cmd::open_link,
            cable_cmd::cable,
            cable_cmd::install_cable,
            webcam_preview::show_webcam_preview,
            webcam_preview::webcam_preview_auto,
            webcam_preview::set_webcam_preview_auto,
            dashboard_cmd::search_places,
            dashboard_cmd::set_place,
            dashboard_cmd::get_place,
            dashboard_cmd::weather_now,
            dashboard_cmd::list_todos,
            dashboard_cmd::add_todo,
            dashboard_cmd::update_todo,
            dashboard_cmd::set_todo_done,
            dashboard_cmd::remove_todo,
            dashboard_cmd::reorder_todos,
            alerts_task::get_alerts,
            alerts_task::set_alerts,
            panel_cmd::get_panel,
            panel_cmd::widget_catalog,
            panel_cmd::panel_templates,
            panel_cmd::preview_data,
            deck_cmd::get_deck,
            deck_cmd::save_screen,
            deck_cmd::template_button_sets,
            deck_cmd::import_icon,
            deck_cmd::import_sound,
            deck_cmd::icon_data,
            deck_cmd::builtin_icons,
            deck_cmd::list_presets,
            deck_cmd::run_action,
            deck_cmd::confirm_command,
            deck_cmd::command_output,
            deck_cmd::run_power_confirmed,
            obs_cmd::get_obs_settings,
            obs_cmd::save_obs_settings,
            obs_cmd::set_obs_password,
            obs_cmd::test_obs,
            obs_cmd::obs_lists,
            obs_cmd::obs_status,
            obs_cmd::audio_status
        ])
        .build(tauri::generate_context!())
        .expect("error while building DeckStudio")
        .run(|app, event| {
            // Every exit path (tray Quit, Cmd+Q, app.exit) lands here first: hold it back
            // until sessions released their keys, then let the second request through.
            if let tauri::RunEvent::ExitRequested { api, .. } = &event
                && app
                    .try_state::<Agent>()
                    .is_some_and(|agent| !agent.exit_ready.load(Ordering::SeqCst))
            {
                api.prevent_exit();
                webcam_preview::keep_place(app);
                begin_shutdown(app);
            }
            // macOS: clicking the Dock icon while the window is hidden brings it back.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                tray::show_main_window(app);
            }
        });
}

#[cfg(test)]
mod window_size_tests {
    use super::{MIN_WINDOW, window_sizes};

    #[test]
    fn is_eighty_percent_of_the_logical_screen() {
        assert_eq!(
            window_sizes(1920.0, 1080.0, 1.0),
            [(1536.0, 864.0), MIN_WINDOW]
        );
        // 4K at 200 %: logical 1920x1080.
        assert_eq!(
            window_sizes(3840.0, 2160.0, 2.0),
            [(1536.0, 864.0), MIN_WINDOW]
        );
    }

    #[test]
    fn never_below_the_minimum() {
        assert_eq!(window_sizes(1000.0, 700.0, 1.0), [MIN_WINDOW, MIN_WINDOW]);
        assert_eq!(
            window_sizes(1000.0, 500.0, 0.0),
            [(900.0, 500.0), (900.0, 500.0)]
        );
    }
}

#[cfg(test)]
mod panel_load_tests {
    use super::*;

    #[test]
    fn corrupt_panel_file_is_reported_and_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("panel.json");
        std::fs::write(&path, b"{ not json").unwrap();
        let err = PanelStore::load_or_create(path.clone(), || panic!("must not be recreated"))
            .err()
            .unwrap();
        let StoreError::Corrupt { reason, .. } = &err else {
            panic!("expected a corrupt file, got {err:?}");
        };
        assert_eq!(
            panel_load_message(&err),
            format!(
                "panel.json is corrupt: {reason} — fix or delete the file at {}",
                path.display()
            )
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"{ not json");
    }
}

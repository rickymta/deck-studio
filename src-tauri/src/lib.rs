//! DeckStudio desktop shell: runs the agent server and exposes its status to the UI.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

use deckstudio_core::input::InputError;
use deckstudio_core::layout::default_page;
use deckstudio_core::server::{AgentState, bind, serve};
use deckstudio_input::EnigoBackend;
use serde::Serialize;
use tauri::{Manager, State};

const DEFAULT_PORT: u16 = 8787;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub addresses: Vec<String>,
    pub port: u16,
    pub connected: usize,
    pub error: Option<String>,
}

/// Shared with the UI: the running server (if any) plus the port and any startup error.
struct Agent {
    state: Option<AgentState>,
    port: u16,
    error: Option<String>,
}

fn port_from_env() -> u16 {
    std::env::var("DECKSTUDIO_PORT")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(DEFAULT_PORT)
}

/// Non-loopback IPv4 addresses of this machine.
fn lan_addresses() -> Vec<String> {
    local_ip_address::list_afinet_netifas()
        .map(|ifaces| {
            ifaces
                .into_iter()
                .filter_map(|(_, ip)| match ip {
                    IpAddr::V4(v4) if !v4.is_loopback() => Some(v4.to_string()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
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

/// Starts the server. Failures are returned as the message shown in the UI.
fn start_server(port: u16, app_handle: &tauri::AppHandle) -> Result<AgentState, String> {
    let backend =
        create_backend(app_handle).map_err(|e| format!("Cannot simulate keyboard input: {e}"))?;
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port);
    let listener = tauri::async_runtime::block_on(bind(addr)).map_err(|e| e.to_string())?;
    let name = gethostname::gethostname().to_string_lossy().into_owned();
    let state = AgentState::new(
        Arc::new(default_page()),
        Arc::new(backend),
        name,
        env!("CARGO_PKG_VERSION").to_string(),
    );
    let serving = state.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = serve(listener, serving).await {
            tracing::error!("server stopped: {e}");
        }
    });
    Ok(state)
}

#[tauri::command]
fn server_info(agent: State<'_, Agent>) -> ServerInfo {
    ServerInfo {
        addresses: lan_addresses(),
        port: agent.port,
        connected: agent.state.as_ref().map_or(0, AgentState::connected),
        error: agent.error.clone(),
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

pub fn run() {
    init_tracing();
    tauri::Builder::default()
        .setup(|app| {
            let port = port_from_env();
            let (state, error) = match start_server(port, app.handle()) {
                Ok(state) => (Some(state), None),
                Err(message) => {
                    tracing::error!("{message}");
                    eprintln!("deckstudio: {message}");
                    (None, Some(message))
                }
            };
            app.manage(Agent { state, port, error });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![server_info])
        .run(tauri::generate_context!())
        .expect("error while running DeckStudio");
}

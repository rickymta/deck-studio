//! Tauri commands of the "Plugins" page, and where the plugins are downloaded from.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use deckstudio_core::launcher::{Launcher, SystemLauncher};
use deckstudio_core::obs::ObsClient;
use deckstudio_core::plugins::process::Timing;
use deckstudio_core::plugins::{Config, Fetch, OBS, PluginInfo, Plugins, Release};
use deckstudio_core::server::AgentState;
use serde_json::Value;
use tauri::{AppHandle, Emitter, State};

use crate::Agent;
use crate::deck_cmd::blocking;
use crate::pairing_cmd::running;

/// Release files are at `<this>/v<version>/<file>`.
const RELEASES: &str = "https://github.com/rickymta/deck-studio/releases/download";
/// Hashes of the plugins released with this app; empty in a build that is not a release.
const SUMS: &str = include_str!(concat!(env!("OUT_DIR"), "/plugin-sums.txt"));
/// Folder with release files, for builds without hashes.
const LOCAL_DIR: &str = "DECKSTUDIO_PLUGINS_DIR";
const MAX_DOWNLOAD: usize = 256 * 1024 * 1024;
/// Longest wait for the next piece of a download.
const STALLED: Duration = Duration::from_secs(30);

/// Files of one release on a web server.
struct Web {
    /// Folder of the release, without a slash at the end.
    base: String,
    /// `None` if TLS setup failed.
    client: Option<reqwest::Client>,
    runtime: tokio::runtime::Handle,
    max: usize,
    stalled: Duration,
}

impl Fetch for Web {
    fn fetch(&self, file: &str) -> Result<Vec<u8>, String> {
        let client = self.client.as_ref().ok_or("Downloads do not work here")?;
        self.runtime.block_on(self.get(client, file)).map_err(|e| {
            tracing::warn!("cannot download {file}: {e}");
            e.for_user().to_owned()
        })
    }
}

#[derive(Debug, thiserror::Error)]
enum WebError {
    #[error("{0}")]
    Http(#[from] reqwest::Error),
    #[error("status {0}")]
    Status(reqwest::StatusCode),
    #[error("stalled")]
    Stalled,
    #[error("too large")]
    TooLarge,
}

impl WebError {
    fn for_user(&self) -> &'static str {
        match self {
            Self::Http(_) | Self::Stalled => {
                "The download did not finish. Check the internet connection and try again."
            }
            Self::Status(s) if *s == reqwest::StatusCode::NOT_FOUND => {
                "There is no download for this version of DeckStudio."
            }
            Self::Status(_) => "The download server has a problem. Try again later.",
            Self::TooLarge => "The download is not what it should be.",
        }
    }
}

impl Web {
    async fn get(&self, client: &reqwest::Client, file: &str) -> Result<Vec<u8>, WebError> {
        let request = client.get(format!("{}/{file}", self.base)).send();
        let mut response = self.in_time(request).await?;
        if !response.status().is_success() {
            return Err(WebError::Status(response.status()));
        }
        let mut bytes = Vec::new();
        while let Some(piece) = self.in_time(response.chunk()).await? {
            if bytes.len() + piece.len() > self.max {
                return Err(WebError::TooLarge);
            }
            bytes.extend_from_slice(&piece);
        }
        Ok(bytes)
    }

    async fn in_time<T>(
        &self,
        step: impl Future<Output = reqwest::Result<T>>,
    ) -> Result<T, WebError> {
        let step = tokio::time::timeout(self.stalled, step).await;
        Ok(step.map_err(|_| WebError::Stalled)??)
    }
}

/// The plugins of this app; nothing runs yet.
pub fn load(dir: PathBuf, client: Option<reqwest::Client>) -> Arc<Plugins> {
    let version = env!("CARGO_PKG_VERSION");
    let plugins = Plugins::new(Config {
        dir,
        release: Release::new(version, env!("DECKSTUDIO_TARGET"), SUMS),
        local: std::env::var_os(LOCAL_DIR)
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from),
        fetch: Arc::new(Web {
            base: format!("{RELEASES}/v{version}"),
            client,
            runtime: tauri::async_runtime::handle().inner().clone(),
            max: MAX_DOWNLOAD,
            stalled: STALLED,
        }),
        windows_build: deckstudio_sensors::windows_build(),
        timing: Timing::default(),
    });
    if let Some(problem) = plugins.problem() {
        tracing::error!("{problem}");
    }
    plugins
}

/// Starts what is on (an update may be downloaded first), tells the window about every change
/// and keeps the connection to OBS in step with its plugin.
pub fn spawn(app: AppHandle, plugins: Arc<Plugins>, obs: Arc<ObsClient>) {
    let mut changes = plugins.changes();
    tauri::async_runtime::spawn(async move {
        while changes.changed().await.is_ok() {
            if let Err(e) = app.emit("plugins-changed", ()) {
                tracing::debug!("cannot emit plugins-changed: {e}");
            }
        }
    });
    tauri::async_runtime::spawn(follow_obs(plugins.ids(), obs));
    let started = std::thread::Builder::new()
        .name("deckstudio-plugins".into())
        .spawn(move || plugins.start());
    if let Err(e) = started {
        tracing::error!("cannot start the plugins: {e}");
    }
}

async fn follow_obs(mut ids: tokio::sync::watch::Receiver<Vec<String>>, obs: Arc<ObsClient>) {
    loop {
        let on = ids.borrow_and_update().iter().any(|id| id == OBS);
        obs.set_on(on);
        if ids.changed().await.is_err() {
            return;
        }
    }
}

fn plugins_of(state: &AgentState) -> Result<&Arc<Plugins>, String> {
    state
        .plugins()
        .ok_or_else(|| "There are no plugins".to_owned())
}

#[tauri::command]
pub fn plugins(agent: State<'_, Agent>) -> Result<Vec<PluginInfo>, String> {
    Ok(plugins_of(running(&agent)?)?.list())
}

/// Why `plugins.json` cannot be used, if so: nothing can be turned on or off then.
#[tauri::command]
pub fn plugins_problem(agent: State<'_, Agent>) -> Result<Option<String>, String> {
    let problem = plugins_of(running(&agent)?)?.problem();
    Ok(problem.map(str::to_owned))
}

/// Asks a running plugin; its answer, or its error for the user.
#[tauri::command]
pub async fn plugin_call(
    agent: State<'_, Agent>,
    id: String,
    method: String,
    params: Value,
) -> Result<Value, String> {
    let plugins = plugins_of(running(&agent)?)?.clone();
    plugins.call(&id, &method, params).await
}

#[tauri::command]
pub async fn install_plugin(agent: State<'_, Agent>, id: String) -> Result<(), String> {
    let plugins = plugins_of(running(&agent)?)?.clone();
    blocking(move || plugins.install(&id)).await
}

#[tauri::command]
pub async fn uninstall_plugin(agent: State<'_, Agent>, id: String) -> Result<(), String> {
    let plugins = plugins_of(running(&agent)?)?.clone();
    blocking(move || plugins.uninstall(&id)).await
}

#[tauri::command]
pub async fn enable_plugin(agent: State<'_, Agent>, id: String, on: bool) -> Result<(), String> {
    let state = running(&agent)?.clone();
    blocking(move || state.enable_plugin(&id, on)).await
}

/// Pages that a plugin may send the user to: the driver of the virtual microphone.
const LINKS: [&str; 1] = ["https://vb-audio.com/Cable/"];

fn open_known(launcher: &dyn Launcher, url: &str) -> Result<(), String> {
    if !LINKS.contains(&url) {
        return Err("DeckStudio does not open this page.".to_owned());
    }
    launcher
        .open_url(url)
        .map_err(|_| "Cannot open the browser.".to_owned())
}

/// Opens one of [`LINKS`] in the browser of the user.
#[tauri::command]
pub fn open_link(url: String) -> Result<(), String> {
    open_known(&SystemLauncher, &url)
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use deckstudio_core::launcher::{LaunchCall, RecordingLauncher};

    use super::*;

    #[test]
    fn only_the_pages_plugins_need_are_opened() {
        let launcher = RecordingLauncher::default();
        for url in [
            "https://example.com/",
            "https://vb-audio.com/Cable/../x",
            "https://vb-audio.com.example.com/Cable/",
            "calc.exe",
            "",
        ] {
            assert!(open_known(&launcher, url).is_err(), "{url}");
        }
        open_known(&launcher, "https://vb-audio.com/Cable/").unwrap();
        let opened = LaunchCall::Url("https://vb-audio.com/Cable/".to_owned());
        assert_eq!(launcher.calls(), [opened]);
        assert!(open_known(&RecordingLauncher::failing("no"), LINKS[0]).is_err());
    }

    /// Answers one request with `answer` and then waits; returns the URL and the request.
    fn serve(answer: &'static [u8]) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let asked = std::thread::spawn(move || {
            let (mut peer, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut byte = [0];
            while !request.ends_with(b"\r\n\r\n") {
                peer.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            peer.write_all(answer).unwrap();
            // Until the client hangs up.
            let _ = peer.read(&mut byte);
            String::from_utf8(request).unwrap()
        });
        (base, asked)
    }

    fn get(base: String, max: usize) -> Result<Vec<u8>, String> {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let web = Web {
            base,
            client: Some(deckstudio_weather::build_client().unwrap()),
            runtime: runtime.handle().clone(),
            max,
            stalled: Duration::from_millis(500),
        };
        web.fetch("a.zip")
    }

    #[test]
    fn downloads_a_file_of_the_release() {
        let (base, asked) = serve(b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\nbytes");
        assert_eq!(get(base, 5).unwrap(), b"bytes");
        assert!(asked.join().unwrap().starts_with("GET /v1/a.zip HTTP/1.1"));
    }

    #[test]
    fn too_much_is_refused() {
        let (base, _asked) = serve(b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\nbytes");
        assert_eq!(get(base, 4).unwrap_err(), WebError::TooLarge.for_user());
    }

    #[test]
    fn a_missing_file_and_a_broken_server_are_told_apart() {
        let (base, _asked) = serve(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n");
        assert!(get(base, 9).unwrap_err().contains("this version"));
        let (base, _asked) = serve(b"HTTP/1.1 500 Oops\r\ncontent-length: 0\r\n\r\n");
        assert!(get(base, 9).unwrap_err().contains("later"));
    }

    #[test]
    fn a_download_that_stops_or_never_starts_ends() {
        let (base, _asked) = serve(b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\nby");
        assert!(get(base, 9).unwrap_err().contains("internet"));
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr();
        let nobody = format!("http://{}", port.unwrap());
        assert!(get(nobody, 9).unwrap_err().contains("internet"));
    }

    /// The build script checks the list; here only that it is there in a release build.
    #[test]
    fn the_list_of_hashes_matches_the_build() {
        let expected = std::env::var("DECKSTUDIO_PLUGIN_SUMS").is_ok_and(|v| !v.is_empty());
        assert_eq!(!SUMS.is_empty(), expected);
        assert!(!env!("DECKSTUDIO_TARGET").is_empty());
    }
}

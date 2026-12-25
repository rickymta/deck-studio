//! The installed browsers the page for sending a tab can be opened in.

use std::ffi::OsString;
use std::path::PathBuf;

use deckstudio_core::launcher::Launcher;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Browser {
    Chrome,
    Edge,
    Chromium,
    Safari,
    Firefox,
}

impl Browser {
    /// Whether its pages can get at the sound of a tab. Safari and Firefox leave the sound out of
    /// `getDisplayMedia` (Firefox: bug 1541425).
    fn shares_tab_sound(self) -> bool {
        !matches!(self, Self::Safari | Self::Firefox)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserView {
    pub id: Browser,
    pub shares_tab_sound: bool,
}

pub fn installed() -> Vec<BrowserView> {
    find(std::env::consts::OS, |name| std::env::var_os(name))
        .into_iter()
        .map(|(id, _)| BrowserView {
            id,
            shares_tab_sound: id.shares_tab_sound(),
        })
        .collect()
}

/// Opens `url` in `browser`; a running one opens it in a new tab.
pub fn open(launcher: &dyn Launcher, browser: Browser, url: &str) -> Result<(), String> {
    let os = std::env::consts::OS;
    let (_, path) = find(os, |name| std::env::var_os(name))
        .into_iter()
        .find(|(b, _)| *b == browser)
        .ok_or("This browser is not installed.")?;
    let (program, args) = command(os, path.to_string_lossy().into_owned(), url);
    // Not the launcher's own text: the address holds a secret.
    launcher
        .launch(&program, &args)
        .map_err(|_| "Cannot open the browser.".to_owned())
}

fn command(os: &str, path: String, url: &str) -> (String, Vec<String>) {
    if os == "macos" {
        (
            "open".to_owned(),
            vec!["-a".to_owned(), path, url.to_owned()],
        )
    } else {
        (path, vec![url.to_owned()])
    }
}

/// The browsers found on this computer, with the program or app of each.
fn find(os: &str, var: impl Fn(&str) -> Option<OsString>) -> Vec<(Browser, PathBuf)> {
    use Browser::{Chrome, Chromium, Edge, Firefox, Safari};
    let dir = |name: &str| var(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let (dirs, names): (Vec<PathBuf>, &[(Browser, &[&str])]) = match os {
        "windows" => (
            ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
                .into_iter()
                .filter_map(dir)
                .collect(),
            &[
                (Chrome, &["Google/Chrome/Application/chrome.exe"]),
                (Edge, &["Microsoft/Edge/Application/msedge.exe"]),
            ],
        ),
        "macos" => (
            [
                Some(PathBuf::from("/Applications")),
                dir("HOME").map(|h| h.join("Applications")),
            ]
            .into_iter()
            .flatten()
            .collect(),
            &[
                (Chrome, &["Google Chrome.app"]),
                (Edge, &["Microsoft Edge.app"]),
                (Safari, &["Safari.app"]),
            ],
        ),
        _ => (
            var("PATH")
                .map(|p| std::env::split_paths(&p).collect())
                .unwrap_or_default(),
            &[
                (Chrome, &["google-chrome", "google-chrome-stable"]),
                (Edge, &["microsoft-edge", "microsoft-edge-stable"]),
                (Chromium, &["chromium", "chromium-browser"]),
                (Firefox, &["firefox"]),
            ],
        ),
    };
    names
        .iter()
        .filter_map(|(browser, names)| {
            let path = names
                .iter()
                .flat_map(|name| dirs.iter().map(move |d| d.join(name)))
                .find(|p| p.is_absolute() && p.exists())?;
            Some((*browser, path))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: PathBuf) -> PathBuf {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "").unwrap();
        path
    }

    #[test]
    fn finds_what_is_installed_on_windows() {
        let dir = tempfile::tempdir().unwrap();
        let (x86, local) = (dir.path().join("x86"), dir.path().join("local"));
        let edge = touch(x86.join("Microsoft/Edge/Application/msedge.exe"));
        let var = |name: &str| match name {
            "ProgramFiles(x86)" => Some(x86.clone().into_os_string()),
            "LOCALAPPDATA" => Some(local.clone().into_os_string()),
            "ProgramFiles" => Some(OsString::new()),
            _ => None,
        };
        assert_eq!(find("windows", var), [(Browser::Edge, edge.clone())]);
        // Installed for one user only.
        let chrome = touch(local.join("Google/Chrome/Application/chrome.exe"));
        assert_eq!(
            find("windows", var),
            [(Browser::Chrome, chrome), (Browser::Edge, edge)]
        );
    }

    #[test]
    fn finds_what_is_on_the_path_on_linux() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        let chrome = touch(b.join("google-chrome-stable"));
        let firefox = touch(a.join("firefox"));
        let path = std::env::join_paths([&a, &b]).unwrap();
        let var = |name: &str| (name == "PATH").then(|| path.clone());
        assert_eq!(
            find("linux", var),
            [(Browser::Chrome, chrome), (Browser::Firefox, firefox)]
        );
        assert!(find("linux", |_| None).is_empty());
    }

    #[test]
    fn the_address_is_one_argument() {
        let url = "http://127.0.0.1:1/tab#k=K";
        assert_eq!(
            command("windows", "C:/chrome.exe".to_owned(), url),
            ("C:/chrome.exe".to_owned(), vec![url.to_owned()])
        );
        let (program, args) = command("macos", "/Applications/Safari.app".to_owned(), url);
        assert_eq!(program, "open");
        assert_eq!(args, ["-a", "/Applications/Safari.app", url]);
    }

    #[test]
    fn only_chromium_browsers_share_the_sound_of_a_tab() {
        let view = |id: Browser| {
            let shares_tab_sound = id.shares_tab_sound();
            serde_json::to_value(BrowserView {
                id,
                shares_tab_sound,
            })
            .unwrap()
        };
        assert_eq!(
            view(Browser::Edge),
            serde_json::json!({"id":"edge","sharesTabSound":true})
        );
        assert_eq!(view(Browser::Safari)["sharesTabSound"], false);
        assert_eq!(view(Browser::Firefox)["sharesTabSound"], false);
    }
}

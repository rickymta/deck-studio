//! Opening programs and web addresses on the host (the `launch` and `url` actions).

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;

use crate::deck::check_http_url;

/// Starts things on the machine the agent runs on. Implementations must never
/// pass `target`, `args` or `url` through a shell.
pub trait Launcher: Send + Sync {
    /// Starts the program or opens the document at `target`; `args` are
    /// separate argv entries.
    fn launch(&self, target: &str, args: &[String]) -> Result<(), String>;
    /// Opens an `http`/`https` address in the default browser.
    fn open_url(&self, url: &str) -> Result<(), String>;
}

/// The real launcher: direct process spawn (no shell) and the `open` crate
/// (Windows: ShellExecuteExW; macOS: `open`; Linux: `xdg-open`).
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemLauncher;

impl SystemLauncher {
    fn spawn(mut cmd: Command) -> std::io::Result<()> {
        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        // Reap the child so a short-lived program does not stay a zombie.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}

impl Launcher for SystemLauncher {
    fn launch(&self, target: &str, args: &[String]) -> Result<(), String> {
        if target.trim().is_empty() {
            return Err("the launch target is empty".into());
        }
        // macOS application bundles go through `open -a`; arguments after `--args`.
        let cmd = if cfg!(target_os = "macos") && target.ends_with(".app") {
            let mut c = Command::new("open");
            c.arg("-a").arg(target);
            if !args.is_empty() {
                c.arg("--args").args(args);
            }
            c
        } else {
            let mut c = Command::new(target);
            c.args(args);
            c
        };
        match Self::spawn(cmd) {
            Ok(()) => Ok(()),
            // Windows: a program registered only under "App Paths" (e.g. `outlook.exe`)
            // is not found by CreateProcess; ShellExecuteExW resolves it.
            Err(e) if cfg!(windows) && app_paths_fallback(target, args, e.kind()) => {
                open::that_detached(target).map_err(|e| format!("cannot open `{target}`: {e}"))
            }
            Err(e)
                if cfg!(windows) && !args.is_empty() && bare_name_not_found(target, e.kind()) =>
            {
                Err(format!(
                    "`{target}` was not found on PATH; use the full path to the program"
                ))
            }
            // Not an executable but an existing document: open it with its default program.
            Err(_) if args.is_empty() && Path::new(target).exists() => {
                open::that_detached(target).map_err(|e| format!("cannot open `{target}`: {e}"))
            }
            Err(e) => Err(format!("cannot start `{target}`: {e}")),
        }
    }

    fn open_url(&self, url: &str) -> Result<(), String> {
        // Only the exact validated string is opened, never a trimmed or rewritten one.
        check_http_url(url).map_err(|why| format!("refusing to open `{url}`: {why}"))?;
        open::that_detached(url).map_err(|e| format!("cannot open `{url}`: {e}"))
    }
}

/// Whether a failed spawn of `target` should be retried through the shell, which
/// resolves programs registered only under Windows "App Paths". Only a bare
/// `name.exe` without arguments qualifies: no path separator, no URI scheme.
/// (Pure and OS-independent so it can be tested everywhere.)
pub fn app_paths_fallback(target: &str, args: &[String], kind: std::io::ErrorKind) -> bool {
    args.is_empty()
        && bare_name_not_found(target, kind)
        && target.to_ascii_lowercase().ends_with(".exe")
}

/// A not-found spawn error for a bare program name (no path separator, no `:`).
fn bare_name_not_found(target: &str, kind: std::io::ErrorKind) -> bool {
    kind == std::io::ErrorKind::NotFound && !target.contains(['/', '\\', ':'])
}

/// Records calls instead of starting anything (tests); can be told to fail.
#[derive(Debug, Default)]
pub struct RecordingLauncher {
    calls: Mutex<Vec<LaunchCall>>,
    fail_with: Mutex<Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchCall {
    Launch { target: String, args: Vec<String> },
    Url(String),
}

impl RecordingLauncher {
    /// A launcher whose every call fails with `message`.
    pub fn failing(message: &str) -> Self {
        Self {
            calls: Mutex::default(),
            fail_with: Mutex::new(Some(message.to_owned())),
        }
    }

    pub fn calls(&self) -> Vec<LaunchCall> {
        self.calls.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn record(&self, call: LaunchCall) -> Result<(), String> {
        self.calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(call);
        match self
            .fail_with
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            Some(m) => Err(m),
            None => Ok(()),
        }
    }
}

impl Launcher for RecordingLauncher {
    fn launch(&self, target: &str, args: &[String]) -> Result<(), String> {
        self.record(LaunchCall::Launch {
            target: target.to_owned(),
            args: args.to_vec(),
        })
    }

    fn open_url(&self, url: &str) -> Result<(), String> {
        self.record(LaunchCall::Url(url.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind::{NotFound, PermissionDenied};

    #[test]
    fn app_paths_fallback_only_for_bare_exe_without_args() {
        assert!(app_paths_fallback("outlook.exe", &[], NotFound));
        assert!(app_paths_fallback("OUTLOOK.EXE", &[], NotFound));
        // Other error kinds, arguments, paths and URIs never fall back.
        assert!(!app_paths_fallback("outlook.exe", &[], PermissionDenied));
        assert!(!app_paths_fallback(
            "outlook.exe",
            &["/x".to_owned()],
            NotFound
        ));
        assert!(!app_paths_fallback("C:\\Apps\\a.exe", &[], NotFound));
        assert!(!app_paths_fallback("dir/a.exe", &[], NotFound));
        assert!(!app_paths_fallback("mailto:a@b.exe", &[], NotFound));
        assert!(!app_paths_fallback("notepad", &[], NotFound));
    }
}

//! External effects of the `command`, `power` and `brightness` actions, each behind a trait
//! so tests use fakes. Nothing here ever goes through a shell: the program and every argument
//! are separate argv entries, and `power`/`brightness` use fixed strings from this file.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::deck::PowerOp;
use crate::live::LiveHub;

/// Longest a `command` may run before it is killed.
pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Output lines kept per button (stdout and stderr combined).
pub const OUTPUT_LINES: usize = 20;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------- command

/// Runs `command` buttons. `start` returns once the process is started (or failed to start);
/// the process runs in the background.
pub trait CommandRunner: Send + Sync {
    /// Starts `program` with `args` in `cwd`. A second call for a button that is still
    /// running does nothing and returns `Ok`.
    fn start(
        &self,
        button_id: &str,
        program: &str,
        args: &[String],
        cwd: Option<&str>,
    ) -> Result<(), String>;

    /// Exit code and last [`OUTPUT_LINES`] lines of the latest finished run of the button.
    fn last_output(&self, button_id: &str) -> Option<(i32, Vec<String>)>;
}

/// A runner for when none is wired in: every start fails.
pub struct NoRunner;

impl CommandRunner for NoRunner {
    fn start(&self, _: &str, _: &str, _: &[String], _: Option<&str>) -> Result<(), String> {
        Err("commands are not available".into())
    }

    fn last_output(&self, _: &str) -> Option<(i32, Vec<String>)> {
        None
    }
}

#[derive(Default)]
struct RunnerState {
    running: HashSet<String>,
    last: HashMap<String, (i32, Vec<String>)>,
}

/// The real runner: one child process per running button, killed after `timeout`.
///
/// Platform notes: the timeout kills only the direct child, not processes it started. On
/// Windows `.bat`/`.cmd` files run through `cmd.exe` and std refuses arguments it cannot
/// pass safely (that is a start error), and tools shipped as scripts need their real
/// file name (`npm.cmd`, not `npm`).
pub struct ProcessRunner {
    hub: Arc<LiveHub>,
    timeout: Duration,
    state: Arc<Mutex<RunnerState>>,
}

impl ProcessRunner {
    pub fn new(hub: Arc<LiveHub>) -> Self {
        Self {
            hub,
            timeout: COMMAND_TIMEOUT,
            state: Arc::default(),
        }
    }

    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

/// The longest line kept; the rest of a longer line is dropped up to its newline.
const MAX_LINE: usize = 4096;

/// Hands over the lines of `r` (lossy UTF-8, each cut at [`MAX_LINE`] bytes) until it ends or
/// `each` returns false.
pub(crate) fn read_lines(r: impl Read, mut each: impl FnMut(String) -> bool) {
    let mut r = std::io::BufReader::new(r);
    let mut buf = Vec::new();
    let mut skipping = false;
    loop {
        buf.clear();
        // Never reads more than the cap (+1 for the newline) into memory.
        let mut got = Read::take(&mut r, (MAX_LINE + 1) as u64);
        match std::io::BufRead::read_until(&mut got, b'\n', &mut buf) {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                let complete = buf.last() == Some(&b'\n');
                if skipping {
                    // The tail of a line already sent (cut): drop it.
                    skipping = !complete;
                    continue;
                }
                if !complete && buf.len() > MAX_LINE {
                    buf.truncate(MAX_LINE);
                    skipping = true;
                }
                let line = String::from_utf8_lossy(&buf);
                if !each(line.trim_end_matches(['\r', '\n']).to_owned()) {
                    return;
                }
            }
        }
    }
}

fn keep(lines: &mut VecDeque<String>, line: String) {
    if lines.len() == OUTPUT_LINES {
        lines.pop_front();
    }
    lines.push_back(line);
}

impl CommandRunner for ProcessRunner {
    fn start(
        &self,
        button_id: &str,
        program: &str,
        args: &[String],
        cwd: Option<&str>,
    ) -> Result<(), String> {
        // Claim the button first and release the lock before spawning (spawning can be slow).
        if !lock(&self.state).running.insert(button_id.to_owned()) {
            return Ok(());
        }
        let unclaim = || {
            lock(&self.state).running.remove(button_id);
        };
        let mut cmd = Command::new(program);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(cwd) = cwd {
            cmd.current_dir(cwd);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = cmd.spawn().map_err(|e| {
            unclaim();
            e.to_string()
        })?;
        let (tx, rx) = mpsc::channel::<String>();
        if let Some(out) = child.stdout.take() {
            let tx = tx.clone();
            std::thread::spawn(move || read_lines(out, |line| tx.send(line).is_ok()));
        }
        if let Some(err) = child.stderr.take() {
            let tx = tx.clone();
            std::thread::spawn(move || read_lines(err, |line| tx.send(line).is_ok()));
        }
        drop(tx);
        self.hub.update_running(button_id, true);

        let (id, hub, shared, timeout) = (
            button_id.to_owned(),
            self.hub.clone(),
            self.state.clone(),
            self.timeout,
        );
        std::thread::spawn(move || {
            let started = Instant::now();
            let mut lines = VecDeque::new();
            let mut timed_out = false;
            let code = loop {
                while let Ok(l) = rx.try_recv() {
                    keep(&mut lines, l);
                }
                match child.try_wait() {
                    Ok(Some(status)) => break status.code().unwrap_or(-1),
                    Ok(None) if started.elapsed() >= timeout => {
                        timed_out = true;
                        let _ = child.kill();
                        let _ = child.wait();
                        break -1;
                    }
                    Ok(None) => std::thread::sleep(Duration::from_millis(15)),
                    Err(_) => break -1,
                }
            };
            // The readers end when the pipes close; a grandchild that keeps them open
            // must not hold us up for long.
            let deadline = Instant::now() + Duration::from_millis(300);
            while let Some(left) = deadline.checked_duration_since(Instant::now()) {
                match rx.recv_timeout(left) {
                    Ok(l) => keep(&mut lines, l),
                    Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
                }
            }
            // The exit code is logged, never the output (it may hold secrets).
            if code != 0 {
                tracing::warn!("command button `{id}` exited with {code} (timed out: {timed_out})");
            }
            {
                let mut st = lock(&shared);
                st.running.remove(&id);
                st.last.insert(id.clone(), (code, lines.into()));
            }
            hub.update_running(&id, false);
            if code != 0 {
                hub.report_command_failure(&id);
            }
        });
        Ok(())
    }

    fn last_output(&self, button_id: &str) -> Option<(i32, Vec<String>)> {
        lock(&self.state).last.get(button_id).cloned()
    }
}

/// One call of [`RecordingRunner::start`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunCall {
    pub button_id: String,
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
}

/// Records starts instead of running anything (tests); a started button counts as running
/// in the hub until [`RecordingRunner::finish`].
pub struct RecordingRunner {
    hub: Arc<LiveHub>,
    calls: Mutex<Vec<RunCall>>,
}

impl RecordingRunner {
    pub fn new(hub: Arc<LiveHub>) -> Self {
        Self {
            hub,
            calls: Mutex::default(),
        }
    }

    pub fn calls(&self) -> Vec<RunCall> {
        lock(&self.calls).clone()
    }

    pub fn finish(&self, button_id: &str) {
        self.hub.update_running(button_id, false);
    }
}

impl CommandRunner for RecordingRunner {
    fn start(
        &self,
        button_id: &str,
        program: &str,
        args: &[String],
        cwd: Option<&str>,
    ) -> Result<(), String> {
        lock(&self.calls).push(RunCall {
            button_id: button_id.to_owned(),
            program: program.to_owned(),
            args: args.to_vec(),
            cwd: cwd.map(str::to_owned),
        });
        self.hub.update_running(button_id, true);
        Ok(())
    }

    fn last_output(&self, _: &str) -> Option<(i32, Vec<String>)> {
        None
    }
}

// ------------------------------------------------------------------ power

/// Puts the computer to sleep, restarts or shuts it down.
pub trait PowerControl: Send + Sync {
    fn run(&self, op: PowerOp) -> Result<(), String>;
}

/// A [`PowerControl`] for when none is wired in: every call fails.
pub struct NoPower;

impl PowerControl for NoPower {
    fn run(&self, _: PowerOp) -> Result<(), String> {
        Err("power actions are not available".into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostOs {
    Windows,
    MacOs,
    Other,
}

impl HostOs {
    pub const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Other
        }
    }
}

/// The fixed program and argv for a power operation; `None` where it is not supported.
pub fn power_argv(os: HostOs, op: PowerOp) -> Option<(&'static str, Vec<&'static str>)> {
    match (os, op) {
        (HostOs::Windows, PowerOp::Sleep) => Some((
            "rundll32.exe",
            vec!["powrprof.dll,SetSuspendState", "0,1,0"],
        )),
        (HostOs::Windows, PowerOp::Restart) => Some(("shutdown", vec!["/r", "/t", "0"])),
        (HostOs::Windows, PowerOp::Shutdown) => Some(("shutdown", vec!["/s", "/t", "0"])),
        (HostOs::MacOs, PowerOp::Sleep) => Some(("pmset", vec!["sleepnow"])),
        (HostOs::MacOs, PowerOp::Restart) => Some((
            "osascript",
            vec!["-e", "tell app \"System Events\" to restart"],
        )),
        (HostOs::MacOs, PowerOp::Shutdown) => Some((
            "osascript",
            vec!["-e", "tell app \"System Events\" to shut down"],
        )),
        (HostOs::Other, _) => None,
    }
}

/// The real [`PowerControl`]. On Windows "sleep" may hibernate instead when hibernation is
/// enabled (`SetSuspendState` follows the system setting).
pub struct SystemPower;

impl PowerControl for SystemPower {
    fn run(&self, op: PowerOp) -> Result<(), String> {
        let (program, args) =
            power_argv(HostOs::current(), op).ok_or("power actions are not supported here")?;
        let mut cmd = Command::new(program);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let status = cmd.status().map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("{program} exited with {status}"))
        }
    }
}

/// Records the operations it is asked for (tests).
#[derive(Default)]
pub struct RecordingPower {
    calls: Mutex<Vec<PowerOp>>,
}

impl RecordingPower {
    pub fn calls(&self) -> Vec<PowerOp> {
        lock(&self.calls).clone()
    }
}

impl PowerControl for RecordingPower {
    fn run(&self, op: PowerOp) -> Result<(), String> {
        lock(&self.calls).push(op);
        Ok(())
    }
}

// ------------------------------------------------------------- brightness

/// Changes the screen brightness in steps of 10.
pub trait BrightnessControl: Send + Sync {
    /// Raises or lowers the brightness by 10 (clamped to 0..=100); returns the new level.
    fn step(&self, up: bool) -> Result<u8, String>;
    /// Whether this computer's screen brightness can be read and set. May be slow.
    fn probe(&self) -> bool;
}

/// Brightness is not supported (not Windows, or not wired in).
pub struct NoBrightness;

impl BrightnessControl for NoBrightness {
    fn step(&self, _: bool) -> Result<u8, String> {
        Err("unsupported".into())
    }

    fn probe(&self) -> bool {
        false
    }
}

/// Strict parse of the one number the PowerShell scripts print: 0..=100, nothing else.
pub fn parse_brightness(out: &str) -> Result<u8, String> {
    let t = out.trim();
    if t.is_empty() || !t.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("unexpected brightness output ({} bytes)", t.len()));
    }
    match t.parse::<u8>() {
        Ok(v) if v <= 100 => Ok(v),
        _ => Err("brightness out of range".into()),
    }
}

#[cfg(windows)]
const SCRIPT_PROBE: &str = "$ErrorActionPreference='Stop'; \
(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness | Select-Object -First 1).CurrentBrightness";

#[cfg(windows)]
const SCRIPT_UP: &str = "$ErrorActionPreference='Stop'; \
$c=(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness | Select-Object -First 1).CurrentBrightness; \
$v=[Math]::Max(0,[Math]::Min(100,[int]$c+10)); \
Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods | Select-Object -First 1 | \
Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{Timeout=[uint32]1;Brightness=[byte]$v} | Out-Null; \
Write-Output $v";

#[cfg(windows)]
const SCRIPT_DOWN: &str = "$ErrorActionPreference='Stop'; \
$c=(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness | Select-Object -First 1).CurrentBrightness; \
$v=[Math]::Max(0,[Math]::Min(100,[int]$c-10)); \
Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods | Select-Object -First 1 | \
Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{Timeout=[uint32]1;Brightness=[byte]$v} | Out-Null; \
Write-Output $v";

/// The real [`BrightnessControl`]: Windows only, through WMI via `powershell.exe` with fixed
/// scripts. Elsewhere it is unsupported.
pub struct SystemBrightness;

/// Longest a PowerShell brightness call may take before it is killed.
#[cfg(windows)]
const POWERSHELL_TIMEOUT: Duration = Duration::from_secs(5);

#[cfg(windows)]
fn powershell(script: &str) -> Result<u8, String> {
    use std::os::windows::process::CommandExt;
    let mut child = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn()
        .map_err(|e| e.to_string())?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None if started.elapsed() >= POWERSHELL_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("powershell timed out".into());
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    if !status.success() {
        return Err(format!("powershell exited with {status}"));
    }
    let mut out = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        stdout.read_to_string(&mut out).map_err(|e| e.to_string())?;
    }
    parse_brightness(&out)
}

#[cfg(windows)]
impl BrightnessControl for SystemBrightness {
    fn step(&self, up: bool) -> Result<u8, String> {
        powershell(if up { SCRIPT_UP } else { SCRIPT_DOWN })
    }

    fn probe(&self) -> bool {
        powershell(SCRIPT_PROBE).is_ok()
    }
}

#[cfg(not(windows))]
impl BrightnessControl for SystemBrightness {
    fn step(&self, _: bool) -> Result<u8, String> {
        Err("unsupported".into())
    }

    fn probe(&self) -> bool {
        false
    }
}

/// A scripted brightness for tests: records steps, level moves by 10.
pub struct FakeBrightness {
    available: bool,
    level: Mutex<u8>,
    steps: Mutex<Vec<bool>>,
    failing: Mutex<bool>,
}

impl FakeBrightness {
    pub fn new(available: bool, level: u8) -> Self {
        Self {
            available,
            level: Mutex::new(level),
            steps: Mutex::default(),
            failing: Mutex::default(),
        }
    }

    pub fn steps(&self) -> Vec<bool> {
        lock(&self.steps).clone()
    }

    pub fn fail(&self) {
        *lock(&self.failing) = true;
    }
}

impl BrightnessControl for FakeBrightness {
    fn step(&self, up: bool) -> Result<u8, String> {
        if *lock(&self.failing) {
            return Err("secret detail".into());
        }
        lock(&self.steps).push(up);
        let mut l = lock(&self.level);
        *l = if up {
            l.saturating_add(10).min(100)
        } else {
            l.saturating_sub(10)
        };
        Ok(*l)
    }

    fn probe(&self) -> bool {
        self.available
    }
}

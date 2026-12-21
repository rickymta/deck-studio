//! Keyboard synthesis backend built on `enigo`.
//!
//! `Enigo` is neither `Send` nor `Sync` on every platform, and typing long text blocks. So
//! [`EnigoBackend`] owns a dedicated OS thread that holds the `Enigo` instance; trait calls
//! only enqueue a command, which keeps all key operations strictly ordered.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use deckstudio_core::deck::MediaKey;
use deckstudio_core::input::{InputBackend, InputError};
use deckstudio_core::keys::Key;
use enigo::{Direction, Enigo, Keyboard, Settings};

/// Maps a DeckStudio key to the enigo key for the current OS.
///
/// Keys the current OS cannot produce (e.g. F21–F24 on macOS, F0, F25+) are `Unsupported`.
pub fn map_key(key: Key) -> Result<enigo::Key, InputError> {
    use enigo::Key as E;
    let mapped = match key {
        Key::Ctrl => E::Control,
        Key::Shift => E::Shift,
        Key::Alt => E::Alt,
        Key::Meta => E::Meta,
        Key::Char(c) => E::Unicode(c),
        Key::F(n) => return map_function_key(n).ok_or(InputError::Unsupported(key)),
        Key::Enter => E::Return,
        Key::Escape => E::Escape,
        Key::Tab => E::Tab,
        Key::Space => E::Space,
        Key::Backspace => E::Backspace,
        Key::Delete => E::Delete,
        Key::Up => E::UpArrow,
        Key::Down => E::DownArrow,
        Key::Left => E::LeftArrow,
        Key::Right => E::RightArrow,
        Key::Home => E::Home,
        Key::End => E::End,
        Key::PageUp => E::PageUp,
        Key::PageDown => E::PageDown,
    };
    Ok(mapped)
}

fn map_function_key(n: u8) -> Option<enigo::Key> {
    use enigo::Key as E;
    Some(match n {
        1 => E::F1,
        2 => E::F2,
        3 => E::F3,
        4 => E::F4,
        5 => E::F5,
        6 => E::F6,
        7 => E::F7,
        8 => E::F8,
        9 => E::F9,
        10 => E::F10,
        11 => E::F11,
        12 => E::F12,
        13 => E::F13,
        14 => E::F14,
        15 => E::F15,
        16 => E::F16,
        17 => E::F17,
        18 => E::F18,
        19 => E::F19,
        20 => E::F20,
        #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
        21 => E::F21,
        #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
        22 => E::F22,
        #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
        23 => E::F23,
        #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
        24 => E::F24,
        _ => return None,
    })
}

enum Command {
    Key(enigo::Key, Direction),
    Text(String),
}

/// Runs a job on a specific thread (on macOS: the main thread, which the Text Services Manager
/// requires for keyboard-layout lookups). The job must eventually run, but may be dropped.
pub type MainThreadRunner = Arc<dyn Fn(Box<dyn FnOnce() + Send + 'static>) + Send + Sync>;

/// How long the worker waits for one runner job before moving on (e.g. when the app is quitting).
const JOB_TIMEOUT: Duration = Duration::from_secs(2);

/// Drains `rx` in order, handing each command to `runner` and waiting for it to finish, so
/// commands never overlap. A dropped or stuck job is logged and skipped; this never panics.
fn run_queue<C: Send + 'static>(
    rx: Receiver<C>,
    runner: &MainThreadRunner,
    exec: Arc<dyn Fn(C) + Send + Sync>,
    timeout: Duration,
) {
    // Ends when every sender is dropped.
    while let Ok(cmd) = rx.recv() {
        let (done_tx, done_rx) = mpsc::channel::<()>();
        let exec = Arc::clone(&exec);
        runner(Box::new(move || {
            exec(cmd);
            let _ = done_tx.send(());
        }));
        match done_rx.recv_timeout(timeout) {
            Ok(()) => {}
            Err(RecvTimeoutError::Disconnected) => {
                tracing::warn!("main-thread runner dropped an input job");
            }
            Err(RecvTimeoutError::Timeout) => {
                tracing::warn!("main-thread input job timed out after {timeout:?}");
            }
        }
    }
}

thread_local! {
    /// The `Enigo` used in runner mode; lives on whichever thread the runner executes jobs on.
    static RUNNER_ENIGO: RefCell<Option<Enigo>> = const { RefCell::new(None) };
}

fn execute(enigo: &mut Enigo, cmd: Command) {
    let result = match cmd {
        Command::Key(key, dir) => enigo.key(key, dir),
        Command::Text(text) => enigo.text(&text),
    };
    if let Err(e) = result {
        tracing::warn!("input synthesis failed: {e}");
    }
}

/// Executes a command on the runner thread, creating `Enigo` lazily on first use.
fn execute_on_runner_thread(cmd: Command) {
    RUNNER_ENIGO.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            match Enigo::new(&Settings::default()) {
                Ok(enigo) => *slot = Some(enigo),
                Err(e) => {
                    tracing::warn!("cannot create enigo: {e}");
                    return;
                }
            }
        }
        if let Some(enigo) = slot.as_mut() {
            execute(enigo, cmd);
        }
    });
}

/// Real keyboard backend. Cheap to share; all calls are queued to one worker thread.
#[derive(Debug)]
pub struct EnigoBackend {
    tx: Sender<Command>,
}

impl EnigoBackend {
    /// Synthesizes input on the dedicated worker thread (Windows/Linux, examples).
    pub fn new() -> Result<Self, InputError> {
        Self::start(None)
    }

    /// Like [`EnigoBackend::new`], but performs the enigo calls through `runner` (the main
    /// thread on macOS). Ordering is preserved: the worker waits for each job to finish.
    /// Never blocks on `runner` during construction, so it is safe to call from the main thread.
    pub fn with_main_thread_runner(runner: MainThreadRunner) -> Result<Self, InputError> {
        Self::start(Some(runner))
    }

    fn start(runner: Option<MainThreadRunner>) -> Result<Self, InputError> {
        let (tx, rx) = mpsc::channel::<Command>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), InputError>>();
        thread::Builder::new()
            .name("deckstudio-input".into())
            .spawn(move || {
                // Readiness check (e.g. missing Accessibility permission) on this thread.
                let enigo = match Enigo::new(&Settings::default()) {
                    Ok(enigo) => {
                        let _ = ready_tx.send(Ok(()));
                        enigo
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(InputError::Backend(e.to_string())));
                        return;
                    }
                };
                if let Some(runner) = runner {
                    drop(enigo);
                    run_queue(rx, &runner, Arc::new(execute_on_runner_thread), JOB_TIMEOUT);
                } else {
                    let mut enigo = enigo;
                    while let Ok(cmd) = rx.recv() {
                        execute(&mut enigo, cmd);
                    }
                }
            })
            .map_err(|e| InputError::Backend(e.to_string()))?;
        ready_rx
            .recv()
            .map_err(|_| InputError::Backend("input thread exited during startup".into()))??;
        Ok(Self { tx })
    }

    fn send(&self, cmd: Command) -> Result<(), InputError> {
        self.tx
            .send(cmd)
            .map_err(|_| InputError::Backend("input thread has stopped".into()))
    }
}

impl InputBackend for EnigoBackend {
    fn key_down(&self, key: Key) -> Result<(), InputError> {
        self.send(Command::Key(map_key(key)?, Direction::Press))
    }

    fn key_up(&self, key: Key) -> Result<(), InputError> {
        self.send(Command::Key(map_key(key)?, Direction::Release))
    }

    fn type_text(&self, text: &str) -> Result<(), InputError> {
        self.send(Command::Text(text.to_owned()))
    }

    fn media(&self, key: MediaKey) -> Result<(), InputError> {
        // Media and volume keys are not synthesized on macOS (the UI says so).
        #[cfg(target_os = "macos")]
        {
            Err(InputError::MediaUnsupported(key))
        }
        #[cfg(not(target_os = "macos"))]
        {
            self.send(Command::Key(map_media_key(key), Direction::Click))
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn map_media_key(key: MediaKey) -> enigo::Key {
    use enigo::Key as E;
    match key {
        MediaKey::PlayPause => E::MediaPlayPause,
        MediaKey::Next => E::MediaNextTrack,
        MediaKey::Prev => E::MediaPrevTrack,
        MediaKey::Mute => E::VolumeMute,
        MediaKey::VolUp => E::VolumeUp,
        MediaKey::VolDown => E::VolumeDown,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::{Duration, Instant};

    use deckstudio_core::keys::Key;

    use super::{MainThreadRunner, map_key, run_queue};

    /// A runner executing jobs in order on its own thread; `drop_every` > 0 drops every n-th job.
    fn fake_runner(drop_every: usize) -> (MainThreadRunner, thread::ThreadId) {
        let (job_tx, job_rx) = mpsc::channel::<Box<dyn FnOnce() + Send>>();
        let handle = thread::spawn(move || {
            let mut n = 0usize;
            while let Ok(job) = job_rx.recv() {
                n += 1;
                if drop_every > 0 && n.is_multiple_of(drop_every) {
                    continue;
                }
                job();
            }
        });
        let id = handle.thread().id();
        let job_tx = Mutex::new(job_tx);
        let runner: MainThreadRunner = Arc::new(move |job| {
            let _ = job_tx.lock().unwrap().send(job);
        });
        (runner, id)
    }

    fn drive(
        runner: MainThreadRunner,
        count: u32,
        timeout: Duration,
    ) -> Vec<(u32, thread::ThreadId)> {
        let log = Arc::new(Mutex::new(Vec::new()));
        let (tx, rx) = mpsc::channel::<u32>();
        for i in 0..count {
            tx.send(i).unwrap();
        }
        drop(tx);
        let sink = Arc::clone(&log);
        run_queue(
            rx,
            &runner,
            Arc::new(move |i| sink.lock().unwrap().push((i, thread::current().id()))),
            timeout,
        );
        log.lock().unwrap().clone()
    }

    #[test]
    fn runs_in_order_on_runner_thread() {
        let (runner, runner_id) = fake_runner(0);
        let log = drive(runner, 20, Duration::from_secs(2));
        let order: Vec<u32> = log.iter().map(|(i, _)| *i).collect();
        assert_eq!(order, (0..20).collect::<Vec<_>>());
        assert!(log.iter().all(|(_, id)| *id == runner_id));
        assert_ne!(runner_id, thread::current().id());
    }

    #[test]
    fn dropped_jobs_do_not_hang_queue() {
        let (runner, _) = fake_runner(3);
        let start = Instant::now();
        let log = drive(runner, 9, Duration::from_secs(5));
        assert!(start.elapsed() < Duration::from_secs(2));
        let order: Vec<u32> = log.iter().map(|(i, _)| *i).collect();
        assert_eq!(order, vec![0, 1, 3, 4, 6, 7]);
    }

    #[test]
    fn stuck_runner_times_out() {
        let runner: MainThreadRunner = Arc::new(|job| {
            // Keep the job alive but never run it.
            thread::spawn(move || {
                thread::sleep(Duration::from_secs(1));
                drop(job);
            });
        });
        let start = Instant::now();
        let log = drive(runner, 2, Duration::from_millis(50));
        assert!(log.is_empty());
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn media_is_unsupported_on_macos() {
        use deckstudio_core::deck::MediaKey;
        use deckstudio_core::input::{InputBackend, InputError};
        let (tx, _rx) = mpsc::channel();
        let backend = super::EnigoBackend { tx };
        assert_eq!(
            backend.media(MediaKey::VolUp),
            Err(InputError::MediaUnsupported(MediaKey::VolUp))
        );
    }

    #[test]
    fn maps_keys() {
        assert_eq!(map_key(Key::Ctrl), Ok(enigo::Key::Control));
        assert_eq!(map_key(Key::Meta), Ok(enigo::Key::Meta));
        assert_eq!(map_key(Key::Char('c')), Ok(enigo::Key::Unicode('c')));
        assert_eq!(map_key(Key::F(13)), Ok(enigo::Key::F13));
        assert_eq!(map_key(Key::Enter), Ok(enigo::Key::Return));
        assert_eq!(map_key(Key::Escape), Ok(enigo::Key::Escape));
        assert_eq!(map_key(Key::PageUp), Ok(enigo::Key::PageUp));
        assert_eq!(map_key(Key::Left), Ok(enigo::Key::LeftArrow));
        assert!(map_key(Key::F(0)).is_err());
        assert!(map_key(Key::F(25)).is_err());
    }
}

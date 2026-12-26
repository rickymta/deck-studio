//! The process of one plugin: started, watched, started again after a crash, and ended.
//!
//! One thread looks after the process ([`supervise`]); for every start, one more reads its stdout,
//! one writes its stdin and one passes its stderr to the log. The plugin ends when its stdin does,
//! so it does not outlive DeckStudio, however that ends.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use deckstudio_plugin::{
    Frame, HostMessage, PROTOCOL, PluginMessage, read_frame, write_data, write_message,
};
use serde::Serialize;
use serde_json::Value;
use tokio::sync::{mpsc as async_mpsc, oneshot};

use crate::runner::read_lines;

/// Most bytes waiting for a plugin, or for one of its phones, before the phone is dropped.
const MAX_WAITING: usize = 8 * 1024 * 1024;
/// How often a silent process is asked whether it still runs. Usually the end of its stdout says so.
const LOOK_EVERY: Duration = Duration::from_millis(500);
/// How long to wait for a new program that is still open for writing.
const BUSY_LIMIT: Duration = Duration::from_secs(2);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Off,
    Installing,
    Starting,
    Running,
    Failed,
}

/// How long things may take. The default is what `PLUGINS.md` says.
#[derive(Clone, Debug)]
pub struct Timing {
    /// From the start to `ready`.
    pub ready: Duration,
    /// From a `call` to its `reply`.
    pub reply: Duration,
    /// From `shutdown` to the end.
    pub stop: Duration,
    /// The waits before a plugin that ended by itself is started again; then it has failed.
    pub restart: Vec<Duration>,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            ready: Duration::from_secs(10),
            reply: Duration::from_secs(30),
            stop: Duration::from_secs(3),
            restart: [1, 5, 30].map(Duration::from_secs).to_vec(),
        }
    }
}

/// What to start.
#[derive(Clone, Debug)]
pub struct Launch {
    pub id: String,
    /// For messages to the user.
    pub name: String,
    pub dir: PathBuf,
    /// File name in `dir`.
    pub program: String,
    pub data_dir: PathBuf,
    pub app_version: String,
}

/// Hears from a plugin on one of its threads; must not block.
pub trait Listener: Send + Sync {
    /// [`Process::view`] is different now.
    fn changed(&self);
    /// The plugin has something for a phone.
    fn tell(&self, plugin: &str, device_id: &str, data: Value);
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub status: Status,
    /// Why it does not run (any more), for the user.
    pub error: Option<String>,
    /// The last `state` of the plugin.
    pub state: Option<Value>,
}

enum Event {
    Ready,
    /// Nothing more comes from the plugin; the text says why, unless it just ended.
    Silent(Option<String>),
    Stop,
}

/// Events carry the number of the start they belong to; `Stop` is for all.
type Inbox = mpsc::Receiver<(u32, Event)>;

struct Shared {
    launch: Launch,
    timing: Timing,
    listener: Arc<dyn Listener>,
    view: Mutex<View>,
    /// The running process, from `ready` on.
    link: Mutex<Option<Arc<Link>>>,
}

impl Shared {
    fn change(&self, f: impl FnOnce(&mut View)) {
        let changed = {
            let mut view = lock(&self.view);
            let before = view.clone();
            f(&mut view);
            *view != before
        };
        if changed {
            self.listener.changed();
        }
    }

    fn link(&self) -> Option<Arc<Link>> {
        lock(&self.link).clone()
    }
}

pub struct Process {
    shared: Arc<Shared>,
    events: mpsc::Sender<(u32, Event)>,
    supervisor: Mutex<Option<JoinHandle<()>>>,
}

impl Process {
    /// Starts the plugin in the background; [`Self::view`] tells how it goes.
    pub fn start(launch: Launch, timing: Timing, listener: Arc<dyn Listener>) -> Self {
        let shared = Arc::new(Shared {
            launch,
            timing,
            listener,
            view: Mutex::new(View {
                status: Status::Starting,
                error: None,
                state: None,
            }),
            link: Mutex::default(),
        });
        let (events, inbox) = mpsc::channel();
        let supervisor = {
            let (shared, events) = (shared.clone(), events.clone());
            std::thread::spawn(move || supervise(&shared, &events, &inbox))
        };
        Self {
            shared,
            events,
            supervisor: Mutex::new(Some(supervisor)),
        }
    }

    pub fn view(&self) -> View {
        lock(&self.shared.view).clone()
    }

    /// Ends the plugin and waits for that (blocking).
    pub fn stop(&self) {
        let _ = self.events.send((0, Event::Stop));
        // Held while waiting: a second caller waits as well.
        if let Some(supervisor) = lock(&self.supervisor).take()
            // The last owner may be let go by a listener, on this very thread.
            && supervisor.thread().id() != std::thread::current().id()
        {
            let _ = supervisor.join();
        }
    }

    /// Something the user did in the window.
    ///
    /// # Errors
    /// A sentence for the user.
    pub async fn call(&self, method: &str, params: Value) -> Result<Value, String> {
        let name = &self.shared.launch.name;
        let link = self.shared.link();
        let Some((link, id, answer)) = link.and_then(|link| {
            let (id, answer) = link.call(method, params)?;
            Some((link, id, answer))
        }) else {
            return Err(format!("{name} is not running"));
        };
        match tokio::time::timeout(self.shared.timing.reply, answer).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(format!("{name} stopped before it answered")),
            Err(_) => {
                lock(&link.calls).remove(&id);
                Err(format!("{name} did not answer"))
            }
        }
    }

    /// Connects a phone; `None` when the plugin does not run.
    pub fn open(&self, device_id: &str, device_name: &str) -> Option<PhoneStream> {
        self.shared.link()?.open(device_id, device_name)
    }

    /// Ends the streams of a phone.
    pub fn drop_device(&self, device_id: &str) {
        if let Some(link) = self.shared.link() {
            link.close_where(|phone| phone.device_id == device_id);
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.stop();
    }
}

// ------------------------------------------------------------- supervisor

enum Ended {
    Asked,
    /// By itself; the view says so and why.
    Alone,
}

fn supervise(shared: &Arc<Shared>, events: &mpsc::Sender<(u32, Event)>, inbox: &Inbox) {
    let mut waits = shared.timing.restart.iter();
    for run in 1.. {
        let wait = waits.next();
        let next = wait.map_or(Status::Failed, |_| Status::Starting);
        if matches!(run_once(shared, run, next, events, inbox), Ended::Asked) {
            break;
        }
        let Some(wait) = wait else { return };
        if stop_within(inbox, *wait) {
            break;
        }
    }
    shared.change(|v| {
        *v = View {
            status: Status::Off,
            error: None,
            state: None,
        }
    });
}

/// Waits; true as soon as the plugin shall stop.
fn stop_within(inbox: &Inbox, wait: Duration) -> bool {
    let until = Instant::now() + wait;
    loop {
        match inbox.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok((_, Event::Stop)) | Err(RecvTimeoutError::Disconnected) => return true,
            Ok(_) => {} // left over from the process that ended
            Err(RecvTimeoutError::Timeout) => return false,
        }
    }
}

/// One start of the process, to its end. `next` is the status after an end by itself.
fn run_once(
    shared: &Arc<Shared>,
    run: u32,
    next: Status,
    events: &mpsc::Sender<(u32, Event)>,
    inbox: &Inbox,
) -> Ended {
    let failed = |why: String| {
        tracing::warn!("plugin {}: {why}", shared.launch.id);
        shared.change(|v| {
            *v = View {
                status: next,
                error: Some(why),
                state: None,
            }
        });
        Ended::Alone
    };
    let mut child = match spawn(&shared.launch) {
        Ok(child) => child,
        Err(e) => return failed(format!("{} could not be started: {e}", shared.launch.name)),
    };
    let link = attach(shared, run, &mut child, events);
    let why = watch(shared, run, &link, &mut child, inbox);
    lock(&shared.link).take();
    link.over.store(true, Ordering::SeqCst);
    // Before anyone who waits for the plugin is let go: they may look at the view.
    let ended = why.map_or(Ended::Asked, failed);
    link.end();
    if matches!(ended, Ended::Asked) && !ends_within(&mut child, shared.timing.stop) {
        tracing::warn!("plugin {} did not stop in time", shared.launch.id);
    }
    // Whatever happened above, nothing of it stays.
    let _ = child.kill();
    let _ = child.wait();
    ended
}

fn spawn(launch: &Launch) -> std::io::Result<Child> {
    std::fs::create_dir_all(&launch.data_dir)?;
    let mut command = Command::new(launch.dir.join(&launch.program));
    command
        .current_dir(&launch.dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    no_window(&mut command);
    start(&mut command)
}

/// Starts a program that may just have been written. While another thread is starting a program,
/// that one holds a copy of every open file for a moment, and Linux runs no file that somebody
/// still has open for writing ("Text file busy").
pub(super) fn start(command: &mut Command) -> std::io::Result<Child> {
    let until = Instant::now() + BUSY_LIMIT;
    loop {
        match command.spawn() {
            Err(e) if e.kind() == ErrorKind::ExecutableFileBusy && Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(10));
            }
            other => return other,
        }
    }
}

/// Keeps a console program from opening a window.
pub(super) fn no_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// Starts the threads that talk to `child`, and says hello.
fn attach(
    shared: &Arc<Shared>,
    run: u32,
    child: &mut Child,
    events: &mpsc::Sender<(u32, Event)>,
) -> Arc<Link> {
    let (queue, queued) = mpsc::channel();
    let link = Arc::new(Link {
        queue: Mutex::new(Some(queue)),
        waiting: AtomicUsize::new(0),
        phones: Mutex::default(),
        calls: Mutex::default(),
        over: AtomicBool::new(false),
    });
    let id = &shared.launch.id;
    if let Some(stdin) = child.stdin.take() {
        let (link, id) = (link.clone(), id.clone());
        std::thread::spawn(move || write_all(&id, stdin, &queued, &link));
    }
    if let Some(stdout) = child.stdout.take() {
        let (link, shared, events) = (link.clone(), shared.clone(), events.clone());
        std::thread::spawn(move || {
            let why = read_all(&shared, stdout, &link, &|| {
                let _ = events.send((run, Event::Ready));
            });
            let _ = events.send((run, Event::Silent(why)));
        });
    }
    if let Some(stderr) = child.stderr.take() {
        let id = id.clone();
        std::thread::spawn(move || {
            read_lines(stderr, |line| {
                tracing::info!("plugin {id}: {line}");
                true
            });
        });
    }
    link.send(HostMessage::Hello {
        protocol: PROTOCOL,
        app_version: shared.launch.app_version.clone(),
        data_dir: shared.launch.data_dir.to_string_lossy().into_owned(),
    });
    link
}

/// Follows a started process until it shall end (`None`) or has to because of what is returned.
fn watch(
    shared: &Shared,
    run: u32,
    link: &Arc<Link>,
    child: &mut Child,
    inbox: &Inbox,
) -> Option<String> {
    let name = &shared.launch.name;
    let ready_by = Instant::now() + shared.timing.ready;
    let mut ready = false;
    loop {
        let wait = if ready {
            LOOK_EVERY
        } else {
            LOOK_EVERY.min(ready_by.saturating_duration_since(Instant::now()))
        };
        match inbox.recv_timeout(wait) {
            Ok((_, Event::Stop)) | Err(RecvTimeoutError::Disconnected) => return None,
            Ok((from, _)) if from != run => {}
            Ok((_, Event::Ready)) => {
                ready = true;
                *lock(&shared.link) = Some(link.clone());
                shared.change(|v| {
                    v.status = Status::Running;
                    v.error = None;
                });
            }
            Ok((_, Event::Silent(Some(why)))) => {
                return Some(format!("{name} does not work with DeckStudio: {why}"));
            }
            Ok((_, Event::Silent(None))) => {
                // The exit code comes right after the end of stdout.
                ends_within(child, Duration::from_secs(1));
                return Some(stopped(name, child));
            }
            Err(RecvTimeoutError::Timeout) => {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    return Some(stopped(name, child));
                }
                if !ready && Instant::now() >= ready_by {
                    return Some(format!("{name} did not start in time"));
                }
            }
        }
    }
}

fn stopped(name: &str, child: &mut Child) -> String {
    let code = child.try_wait().ok().flatten().and_then(|s| s.code());
    match code {
        Some(code) => format!("{name} stopped unexpectedly (exit code {code})"),
        None => format!("{name} stopped unexpectedly"),
    }
}

fn ends_within(child: &mut Child, limit: Duration) -> bool {
    let until = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) | Err(_) => return false,
            Ok(Some(_)) => return true,
        }
    }
}

// ------------------------------------------------------------------- link

enum Out {
    Message(HostMessage),
    Data(u32, Vec<u8>),
}

struct Phone {
    device_id: String,
    queue: async_mpsc::UnboundedSender<Vec<u8>>,
    waiting: Arc<AtomicUsize>,
}

#[derive(Default)]
struct Phones {
    last: u32,
    open: HashMap<u32, Phone>,
}

#[derive(Default)]
struct Calls {
    last: u64,
    open: HashMap<u64, oneshot::Sender<Result<Value, String>>>,
}

impl Calls {
    fn remove(&mut self, id: &u64) -> Option<oneshot::Sender<Result<Value, String>>> {
        self.open.remove(id)
    }
}

/// The conversation with one started process.
struct Link {
    /// To the thread that writes stdin; `None` once the process ends.
    queue: Mutex<Option<mpsc::Sender<Out>>>,
    /// Bytes of phones in `queue`.
    waiting: AtomicUsize,
    phones: Mutex<Phones>,
    calls: Mutex<Calls>,
    /// The view is about another start now.
    over: AtomicBool,
}

impl Link {
    fn send(&self, message: HostMessage) -> bool {
        self.push(Out::Message(message))
    }

    fn push(&self, out: Out) -> bool {
        lock(&self.queue)
            .as_ref()
            .is_some_and(|queue| queue.send(out).is_ok())
    }

    fn call(
        &self,
        method: &str,
        params: Value,
    ) -> Option<(u64, oneshot::Receiver<Result<Value, String>>)> {
        let (answer, answered) = oneshot::channel();
        let id = {
            let mut calls = lock(&self.calls);
            calls.last += 1;
            let id = calls.last;
            calls.open.insert(id, answer);
            id
        };
        let sent = self.send(HostMessage::Call {
            id,
            method: method.to_owned(),
            params,
        });
        if !sent {
            lock(&self.calls).remove(&id);
        }
        sent.then_some((id, answered))
    }

    fn open(self: Arc<Self>, device_id: &str, device_name: &str) -> Option<PhoneStream> {
        let (queue, queued) = async_mpsc::unbounded_channel();
        let waiting = Arc::new(AtomicUsize::new(0));
        let mut phones = lock(&self.phones);
        phones.last += 1;
        let stream = phones.last;
        // Under the lock, so that `end` finds the phone or `send` finds the queue closed.
        let sent = self.send(HostMessage::Open {
            stream,
            device_id: device_id.to_owned(),
            device_name: device_name.to_owned(),
        });
        if !sent {
            return None;
        }
        phones.open.insert(
            stream,
            Phone {
                device_id: device_id.to_owned(),
                queue,
                waiting: waiting.clone(),
            },
        );
        drop(phones);
        Some(PhoneStream {
            stream,
            link: self,
            queued,
            waiting,
        })
    }

    /// Ends a stream from this side.
    fn close(&self, stream: u32) {
        if lock(&self.phones).open.remove(&stream).is_some() {
            self.send(HostMessage::Close { stream });
        }
    }

    fn close_where(&self, which: impl Fn(&Phone) -> bool) {
        let streams: Vec<u32> = lock(&self.phones)
            .open
            .iter()
            .filter(|(_, phone)| which(phone))
            .map(|(stream, _)| *stream)
            .collect();
        for stream in streams {
            self.close(stream);
        }
    }

    /// Asks the process to end and lets go of everyone who waits for it.
    fn end(&self) {
        // Without the sender the writer closes stdin once everything is written.
        if let Some(queue) = lock(&self.queue).take() {
            let _ = queue.send(Out::Message(HostMessage::Shutdown {}));
        }
        lock(&self.phones).open.clear();
        lock(&self.calls).open.clear();
    }

    /// Data from the plugin for a phone.
    fn deliver(&self, stream: u32, bytes: Vec<u8>) {
        let keeps_up = {
            let phones = lock(&self.phones);
            let Some(phone) = phones.open.get(&stream) else {
                return;
            };
            let waiting = phone.waiting.fetch_add(bytes.len(), Ordering::SeqCst) + bytes.len();
            waiting <= MAX_WAITING && phone.queue.send(bytes).is_ok()
        };
        if !keeps_up {
            self.close(stream);
        }
    }
}

fn write_all(id: &str, mut to: ChildStdin, queued: &mpsc::Receiver<Out>, link: &Link) {
    for out in queued {
        let written = match out {
            Out::Message(message) => write_message(&mut to, &message),
            Out::Data(stream, bytes) => {
                let written = write_data(&mut to, stream, &bytes);
                link.waiting.fetch_sub(bytes.len(), Ordering::SeqCst);
                written
            }
        };
        match written {
            Ok(()) => {}
            // Too long: nothing of it was written.
            Err(e) if e.kind() == ErrorKind::InvalidData => {
                tracing::warn!("plugin {id}: not sent: {e}");
            }
            Err(_) => return, // the plugin is gone; its stdout says so too
        }
    }
}

/// Handles what the plugin says until it stops talking; `Some` when it broke the protocol.
fn read_all(
    shared: &Shared,
    mut from: ChildStdout,
    link: &Arc<Link>,
    ready: &dyn Fn(),
) -> Option<String> {
    loop {
        let message = match read_frame::<PluginMessage>(&mut from) {
            Ok(Some(Frame::Message(message))) => message,
            Ok(Some(Frame::Data { stream, bytes })) => {
                link.deliver(stream, bytes);
                continue;
            }
            Ok(None) => return None,
            Err(e) if e.kind() == ErrorKind::InvalidData => return Some(e.to_string()),
            Err(_) => return None, // cut off by its end
        };
        match message {
            PluginMessage::Ready {} => ready(),
            PluginMessage::Reply { id, result, error } => {
                if let Some(answer) = lock(&link.calls).remove(&id) {
                    let _ = answer.send(error.map_or(Ok(result), Err));
                }
            }
            PluginMessage::State { state } => shared.change(|v| {
                if !link.over.load(Ordering::SeqCst) {
                    v.state = Some(state);
                }
            }),
            PluginMessage::Tell { device_id, data } => {
                shared.listener.tell(&shared.launch.id, &device_id, data);
            }
            PluginMessage::Close { stream } => {
                lock(&link.phones).open.remove(&stream);
            }
        }
    }
}

/// The connection of one phone with the plugin. Dropping it tells the plugin.
pub struct PhoneStream {
    stream: u32,
    link: Arc<Link>,
    queued: async_mpsc::UnboundedReceiver<Vec<u8>>,
    waiting: Arc<AtomicUsize>,
}

impl PhoneStream {
    /// The number the plugin knows this connection by.
    pub fn number(&self) -> u32 {
        self.stream
    }

    /// Passes data on to the plugin. False when the phone has to go: the plugin does not run any
    /// more, sent it away or does not keep up.
    pub fn send(&self, bytes: &[u8]) -> bool {
        if !lock(&self.link.phones).open.contains_key(&self.stream) {
            return false;
        }
        let waiting = &self.link.waiting;
        if waiting.fetch_add(bytes.len(), Ordering::SeqCst) + bytes.len() > MAX_WAITING {
            waiting.fetch_sub(bytes.len(), Ordering::SeqCst);
            tracing::warn!("a plugin does not keep up; dropping a phone");
            return false;
        }
        self.link.push(Out::Data(self.stream, bytes.to_vec()))
    }

    /// The next data from the plugin; `None` when the connection is over.
    pub async fn recv(&mut self) -> Option<Vec<u8>> {
        let bytes = self.queued.recv().await?;
        self.waiting.fetch_sub(bytes.len(), Ordering::SeqCst);
        Some(bytes)
    }
}

impl Drop for PhoneStream {
    fn drop(&mut self) {
        self.link.close(self.stream);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_program_that_is_still_being_written_is_waited_for() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("program");
        std::fs::copy("/bin/true", &program).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let open = std::fs::OpenOptions::new()
            .append(true)
            .open(&program)
            .unwrap();
        let busy = Command::new(&program).spawn().unwrap_err();
        assert_eq!(busy.kind(), ErrorKind::ExecutableFileBusy);

        let writer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(open);
        });
        let mut child = start(&mut Command::new(&program)).unwrap();
        assert!(child.wait().unwrap().success());
        writer.join().unwrap();
    }
}

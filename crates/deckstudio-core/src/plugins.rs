//! Plugins: which ones exist, which are on, and the processes of the downloaded ones.
//! See `protocol/PLUGINS.md`.
//!
//! The built-in ones are parts of the app that can be turned off; the parts look at
//! [`Plugins::is_on`] themselves.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, TryLockError, Weak};

use deckstudio_plugin::Manifest;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::watch;

mod install;
pub mod process;
mod store;

use install::Installer;
pub use install::{Fetch, Release};
use process::{Launch, Listener, PhoneStream, Process, Status, Timing};
use store::Store;

pub const PHONE_AUDIO: &str = "phone-audio";
pub const OBS: &str = "obs";
pub const HARDWARE: &str = "hardware";
pub const MEDIA: &str = "media";
pub const WEATHER: &str = "weather";
pub const PLANNER: &str = "planner";

/// The plugins that are parts of the app.
pub const BUILT_IN: [&str; 6] = [PHONE_AUDIO, OBS, HARDWARE, MEDIA, WEATHER, PLANNER];

struct Known {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    built_in: bool,
    /// Where a downloaded one exists (Rust target triples).
    targets: &'static [&'static str],
    /// The first Windows build it works on.
    windows_build: u32,
}

const fn built_in(id: &'static str, name: &'static str, description: &'static str) -> Known {
    Known {
        id,
        name,
        description,
        built_in: true,
        targets: &[],
        windows_build: 0,
    }
}

/// Every plugin, in the order of the page.
const KNOWN: [Known; 8] = [
    Known {
        id: "webcam",
        name: "Webcam",
        description: "Use the camera of a phone as a webcam in Zoom, Teams and other apps. \
                      Needs Windows 11.",
        built_in: false,
        targets: &["x86_64-pc-windows-msvc"],
        windows_build: 22000,
    },
    Known {
        id: "microphone",
        name: "Microphone",
        description: "Use a phone as a microphone in Zoom, Teams and other apps. \
                      Needs the VB-CABLE driver.",
        built_in: false,
        targets: &["x86_64-pc-windows-msvc"],
        windows_build: 0,
    },
    built_in(
        PHONE_AUDIO,
        "Phone audio",
        "Play the sound of this computer, or of one browser tab, on phones and in browsers.",
    ),
    built_in(
        OBS,
        "OBS",
        "Buttons that switch scenes, record, stream and mute in OBS Studio.",
    ),
    built_in(
        HARDWARE,
        "Hardware monitor",
        "Widgets and buttons with processor, memory, graphics, disk and network readings.",
    ),
    built_in(
        MEDIA,
        "Now playing",
        "The widget with the song that is playing and its controls.",
    ),
    built_in(WEATHER, "Weather", "The weather widget and its forecast."),
    built_in(
        PLANNER,
        "To-dos",
        "Your to-do list and its reminders on the computer and on phones.",
    ),
];

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One plugin as the desktop window shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub built_in: bool,
    pub supported: bool,
    pub installed: bool,
    pub enabled: bool,
    pub status: Status,
    /// What went wrong last, for the user.
    pub error: Option<String>,
    pub state: Option<Value>,
}

pub struct Config {
    /// The config folder of the app.
    pub dir: PathBuf,
    pub release: Release,
    /// Folder with release files for a build that is not a release (`DECKSTUDIO_PLUGINS_DIR`).
    pub local: Option<PathBuf>,
    pub fetch: Arc<dyn Fetch>,
    /// Build number of Windows, if it is known.
    pub windows_build: Option<u32>,
    pub timing: Timing,
}

/// What there is to know about a downloaded plugin.
struct Slot {
    known: &'static Known,
    /// Held during everything that starts, stops or replaces the plugin.
    busy: Mutex<()>,
    installing: AtomicBool,
    installed: Mutex<Option<Manifest>>,
    error: Mutex<Option<String>>,
    process: Mutex<Option<Arc<Process>>>,
}

impl Slot {
    fn process(&self) -> Option<Arc<Process>> {
        lock(&self.process).clone()
    }

    fn manifest(&self) -> Option<Manifest> {
        lock(&self.installed).clone()
    }

    /// Ends the process, if there is one (blocking). Its threads look at `process`: not under
    /// the lock.
    fn stop(&self) {
        let process = lock(&self.process).take();
        if let Some(process) = process {
            process.stop();
        }
    }
}

type Tell = Box<dyn Fn(&str, &str, Value) + Send + Sync>;

/// All plugins. Methods that install, start or stop something block until it is done.
pub struct Plugins {
    /// For the threads of the processes.
    me: Weak<Self>,
    dir: PathBuf,
    windows_build: Option<u32>,
    timing: Timing,
    store: Store,
    installer: Installer,
    slots: Vec<Slot>,
    closed: AtomicBool,
    ids: watch::Sender<Vec<String>>,
    changes: watch::Sender<()>,
    tell: OnceLock<Tell>,
}

struct Ear(Weak<Plugins>);

impl Listener for Ear {
    fn changed(&self) {
        if let Some(plugins) = self.0.upgrade() {
            plugins.changed();
        }
    }

    fn tell(&self, plugin: &str, device_id: &str, data: Value) {
        if let Some(plugins) = self.0.upgrade()
            && let Some(tell) = plugins.tell.get()
        {
            tell(plugin, device_id, data);
        }
    }
}

impl Plugins {
    /// Looks at what is installed; nothing runs before [`Self::start`].
    pub fn new(config: Config) -> Arc<Self> {
        let installer = Installer {
            root: config.dir.join("plugins"),
            release: config.release,
            local: config.local,
            fetch: config.fetch,
        };
        let slots = KNOWN.iter().filter(|k| !k.built_in).map(|known| {
            installer.recover(known.id);
            Slot {
                known,
                busy: Mutex::default(),
                installing: AtomicBool::new(false),
                installed: Mutex::new(installer.installed(known.id)),
                error: Mutex::default(),
                process: Mutex::default(),
            }
        });
        let slots = slots.collect();
        let plugins = Arc::new_cyclic(|me| Self {
            me: me.clone(),
            store: Store::load(config.dir.join("plugins.json")),
            dir: config.dir,
            windows_build: config.windows_build,
            timing: config.timing,
            installer,
            slots,
            closed: AtomicBool::new(false),
            ids: watch::Sender::default(),
            changes: watch::Sender::default(),
            tell: OnceLock::new(),
        });
        plugins.changed();
        plugins
    }

    /// Why `plugins.json` could not be used, for the user.
    pub fn problem(&self) -> Option<&str> {
        self.store.problem()
    }

    /// Hands what plugins `tell` to `f` (plugin, device id, data), which must not block. Once only.
    pub fn on_tell(&self, f: impl Fn(&str, &str, Value) + Send + Sync + 'static) {
        if self.tell.set(Box::new(f)).is_err() {
            tracing::error!("on_tell called twice");
        }
    }

    /// Starts the downloaded plugins that are on, after an update if they need one.
    pub fn start(&self) {
        for slot in &self.slots {
            if slot.manifest().is_some() && self.store.is_on(slot.known.id) {
                let _busy = lock(&slot.busy);
                // The error shows in the list.
                let _ = self.run(slot);
            }
        }
    }

    /// Ends every plugin for good (the app quits).
    pub fn shutdown(&self) {
        self.closed.store(true, Ordering::SeqCst);
        std::thread::scope(|s| {
            for slot in &self.slots {
                s.spawn(|| slot.stop());
            }
        });
        self.changed();
    }

    pub fn list(&self) -> Vec<PluginInfo> {
        KNOWN.iter().map(|known| self.info(known)).collect()
    }

    fn info(&self, known: &'static Known) -> PluginInfo {
        let mut info = PluginInfo {
            id: known.id,
            name: known.name,
            description: known.description,
            built_in: known.built_in,
            supported: self.supports(known),
            installed: true,
            enabled: self.store.is_on(known.id),
            status: Status::Off,
            error: None,
            state: None,
        };
        let Some(slot) = self.slot(known.id) else {
            if info.enabled {
                info.status = Status::Running;
            }
            return info;
        };
        info.installed = slot.manifest().is_some();
        info.enabled &= info.installed;
        info.error = lock(&slot.error).clone();
        if slot.installing.load(Ordering::SeqCst) {
            info.status = Status::Installing;
        } else if let Some(process) = slot.process() {
            let view = process.view();
            info.status = view.status;
            info.error = view.error.or(info.error);
            info.state = view.state;
        } else if info.error.is_some() {
            info.status = Status::Failed;
        }
        info
    }

    fn slot(&self, id: &str) -> Option<&Slot> {
        self.slots.iter().find(|slot| slot.known.id == id)
    }

    /// The slot of a plugin that is not part of the app.
    fn downloaded(&self, id: &str) -> Result<&Slot, String> {
        self.slot(id)
            .ok_or_else(|| "There is no such plugin to install or remove".to_owned())
    }

    fn supports(&self, known: &Known) -> bool {
        known.built_in
            || (known
                .targets
                .contains(&self.installer.release.target.as_str())
                && self.installer.release.has(known.id)
                && self.windows_build.is_none_or(|b| b >= known.windows_build))
    }

    /// Whether the plugin does its work: a built-in one is on, a downloaded one runs.
    pub fn is_on(&self, id: &str) -> bool {
        match self.slot(id) {
            Some(slot) => slot
                .process()
                .is_some_and(|p| p.view().status == Status::Running),
            None => self.store.is_on(id),
        }
    }

    /// The plugins for which [`Self::is_on`] is true, now and after every change.
    pub fn ids(&self) -> watch::Receiver<Vec<String>> {
        self.ids.subscribe()
    }

    /// Changes whenever [`Self::list`] does.
    pub fn changes(&self) -> watch::Receiver<()> {
        self.changes.subscribe()
    }

    fn changed(&self) {
        self.ids.send_if_modified(|ids| {
            let on = KNOWN.iter().filter(|k| self.is_on(k.id));
            let now: Vec<String> = on.map(|k| k.id.to_owned()).collect();
            let changed = *ids != now;
            *ids = now;
            changed
        });
        self.changes.send_replace(());
    }

    /// Turns a plugin on or off. Turning one on that is on but failed tries it again.
    ///
    /// # Errors
    /// A sentence for the user.
    pub fn enable(&self, id: &str, on: bool) -> Result<(), String> {
        let known = KNOWN.iter().find(|k| k.id == id);
        let known = known.ok_or_else(|| format!("There is no plugin {id:?}"))?;
        let Some(slot) = self.slot(id) else {
            self.store.set(id, on)?;
            self.changed();
            return Ok(());
        };
        let _busy = lock(&slot.busy);
        if slot.manifest().is_none() {
            return Err(format!("{} is not installed", known.name));
        }
        self.store.set(id, on)?;
        lock(&slot.error).take();
        if on {
            return self.run(slot);
        }
        slot.stop();
        self.changed();
        Ok(())
    }

    /// Downloads a plugin and starts it.
    ///
    /// # Errors
    /// A sentence for the user.
    pub fn install(&self, id: &str) -> Result<(), String> {
        let slot = self.downloaded(id)?;
        let name = slot.known.name;
        if !self.supports(slot.known) {
            return Err(format!("{name} does not work on this computer"));
        }
        let _busy = match slot.busy.try_lock() {
            Ok(busy) => busy,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => return Err(format!("{name} is busy")),
        };
        self.replace(slot)?;
        self.store.set(id, true)?;
        self.run(slot)
    }

    /// Removes a plugin from the computer; its settings stay.
    ///
    /// # Errors
    /// A sentence for the user. The plugin is then still there.
    pub fn uninstall(&self, id: &str) -> Result<(), String> {
        let slot = self.downloaded(id)?;
        let _busy = lock(&slot.busy);
        let Some(manifest) = slot.manifest() else {
            return Err(format!("{} is not installed", slot.known.name));
        };
        slot.stop();
        if let Err(e) = self.installer.remove(id, &manifest) {
            if self.store.is_on(id) {
                let _ = self.run(slot);
            }
            *lock(&slot.error) = Some(e.clone());
            self.changed();
            return Err(e);
        }
        lock(&slot.installed).take();
        lock(&slot.error).take();
        // The next install starts anew.
        let forgotten = self.store.set(id, true);
        self.changed();
        forgotten
    }

    /// Gets the plugin of this release in place of whatever is there.
    fn replace(&self, slot: &Slot) -> Result<(), String> {
        let known = slot.known;
        slot.installing.store(true, Ordering::SeqCst);
        lock(&slot.error).take();
        self.changed();
        let result = self.installer.get(known.id, known.name).and_then(|bytes| {
            slot.stop();
            self.installer.install(known.id, &bytes)
        });
        slot.installing.store(false, Ordering::SeqCst);
        let result = match result {
            Ok(manifest) => {
                *lock(&slot.installed) = Some(manifest);
                Ok(())
            }
            Err(e) => {
                tracing::warn!("cannot install plugin {}: {e}", known.id);
                *lock(&slot.error) = Some(e.clone());
                Err(e)
            }
        };
        self.changed();
        result
    }

    /// Starts an installed plugin unless it runs, after an update if it needs one.
    fn run(&self, slot: &Slot) -> Result<(), String> {
        let stale = |m: &Manifest| !self.installer.release.fits(m);
        if slot.manifest().is_some_and(|m| stale(&m)) {
            self.replace(slot)?;
        }
        let Some(manifest) = slot.manifest() else {
            return Ok(());
        };
        if let Some(process) = slot.process() {
            if process.view().status != Status::Failed {
                return Ok(());
            }
            slot.stop();
        }
        if self.closed.load(Ordering::SeqCst) {
            return Ok(());
        }
        let id = slot.known.id;
        let launch = Launch {
            id: id.to_owned(),
            name: slot.known.name.to_owned(),
            dir: self.installer.folder(id),
            program: manifest.program,
            data_dir: self.dir.join("plugin-data").join(id),
            app_version: self.installer.release.version.clone(),
        };
        let ear = Arc::new(Ear(self.me.clone()));
        let process = Arc::new(Process::start(launch, self.timing.clone(), ear));
        *lock(&slot.process) = Some(process);
        if self.closed.load(Ordering::SeqCst) {
            slot.stop(); // `shutdown` may have looked before
        }
        self.changed();
        Ok(())
    }

    /// Passes a user action on to a plugin.
    ///
    /// # Errors
    /// A sentence for the user.
    pub async fn call(&self, id: &str, method: &str, params: Value) -> Result<Value, String> {
        let slot = self.slot(id).ok_or("There is no such plugin")?;
        match slot.process() {
            Some(process) => process.call(method, params).await,
            None => Err(format!("{} is not running", slot.known.name)),
        }
    }

    /// Connects a phone with a plugin; `None` when it does not run.
    pub fn open(&self, id: &str, device_id: &str, device_name: &str) -> Option<PhoneStream> {
        self.slot(id)?.process()?.open(device_id, device_name)
    }

    /// Ends all connections of a phone with plugins.
    pub fn drop_device(&self, device_id: &str) {
        for process in self.slots.iter().filter_map(Slot::process) {
            process.drop_device(device_id);
        }
    }
}

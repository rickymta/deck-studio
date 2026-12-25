//! Which plugins are installed and on. The `fake_plugin` example plays the webcam.

#[path = "support/plugin.rs"]
mod plugin;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use deckstudio_core::plugins::process::{Status, Timing};
use deckstudio_core::plugins::{Config, Fetch, PluginInfo, Plugins, Release};
use plugin::{release, wait_for, zip};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const TARGET: &str = "x86_64-pc-windows-msvc";
const VERSION: &str = "1.2.3";
const FILE: &str = "deckstudio-plugin-webcam_1.2.3_x86_64-pc-windows-msvc.zip";

/// The release page: one file, or none.
#[derive(Default)]
struct Site {
    file: Mutex<Option<Vec<u8>>>,
    asked: Mutex<Vec<String>>,
}

impl Fetch for Site {
    fn fetch(&self, file: &str) -> Result<Vec<u8>, String> {
        self.asked.lock().unwrap().push(file.to_owned());
        let file = self.file.lock().unwrap().clone();
        file.ok_or_else(|| "The computer is offline".to_owned())
    }
}

struct Rig {
    dir: tempfile::TempDir,
    site: Arc<Site>,
}

fn sums(bytes: &[u8]) -> String {
    let hex: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("{hex}  {FILE}\n")
}

impl Rig {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            site: Arc::default(),
        }
    }

    fn config(&self, version: &str, sums: &str) -> Config {
        Config {
            dir: self.dir.path().to_owned(),
            release: Release::new(version, TARGET, sums),
            local: None,
            fetch: self.site.clone(),
            windows_build: None,
            timing: Timing {
                restart: vec![],
                ..Timing::default()
            },
        }
    }

    /// The app of a release whose plugin file is `file`.
    fn app(&self, file: &[u8]) -> Arc<Plugins> {
        *self.site.file.lock().unwrap() = Some(file.to_vec());
        Plugins::new(self.config(VERSION, &sums(file)))
    }

    fn folder(&self) -> PathBuf {
        self.dir.path().join("plugins").join("webcam")
    }

    fn setup_log(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("plugins/setup.log")).unwrap_or_default()
    }

    /// Files and folders of plugins, but not the log of the fake one.
    fn left(&self) -> Vec<String> {
        names(&self.dir.path().join("plugins"))
            .into_iter()
            .filter(|n| n != "setup.log")
            .collect()
    }
}

fn names(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn info(plugins: &Plugins, id: &str) -> PluginInfo {
    let list = plugins.list();
    list.into_iter().find(|p| p.id == id).unwrap()
}

fn wait_running(plugins: &Plugins) {
    wait_for("the plugin to run", || {
        info(plugins, "webcam").status == Status::Running
    });
}

#[test]
fn a_new_computer_has_the_built_in_ones_on_and_no_downloads() {
    let rig = Rig::new();
    let plugins = Plugins::new(rig.config(VERSION, ""));
    let list = plugins.list();
    let ids: Vec<&str> = list.iter().map(|p| p.id).collect();
    assert_eq!(
        ids,
        [
            "webcam",
            "microphone",
            "phone-audio",
            "obs",
            "hardware",
            "media",
            "weather",
            "planner"
        ]
    );
    for p in &list[2..] {
        assert!(
            p.built_in && p.supported && p.installed && p.enabled,
            "{p:?}"
        );
        assert_eq!(p.status, Status::Running);
    }
    for (info, name) in list.iter().zip(["Webcam", "Microphone"]) {
        let json = serde_json::to_value(info).unwrap();
        assert_eq!(
            json,
            json!({
                "id": info.id,
                "name": name,
                "description": json["description"],
                "builtIn": false,
                "supported": true,
                "installed": false,
                "enabled": false,
                "status": "off",
                "error": null,
                "state": null,
            })
        );
    }
    assert_eq!(*plugins.ids().borrow(), ids[2..]);
}

#[test]
fn a_built_in_one_stays_off() {
    let rig = Rig::new();
    let plugins = Plugins::new(rig.config(VERSION, ""));
    let mut changes = plugins.changes();
    plugins.enable("obs", false).unwrap();
    assert!(changes.has_changed().unwrap());
    changes.mark_unchanged();
    assert!(!plugins.is_on("obs") && plugins.is_on("media"));
    assert_eq!(info(&plugins, "obs").status, Status::Off);
    assert!(!plugins.ids().borrow().contains(&"obs".to_owned()));

    let again = Plugins::new(rig.config(VERSION, ""));
    assert!(!again.is_on("obs"), "kept in plugins.json");
    again.enable("obs", true).unwrap();
    assert!(Plugins::new(rig.config(VERSION, "")).is_on("obs"));
}

#[test]
fn unknown_and_wrong_requests_are_refused() {
    let rig = Rig::new();
    let plugins = Plugins::new(rig.config(VERSION, ""));
    assert!(plugins.enable("../x", true).is_err());
    assert!(plugins.install("obs").is_err(), "nothing to download");
    assert!(plugins.uninstall("obs").is_err(), "part of the app");
    assert!(plugins.enable("webcam", true).is_err(), "not installed");
    assert!(plugins.uninstall("webcam").is_err(), "not installed");
}

#[test]
fn a_broken_file_is_reported_and_kept() {
    let rig = Rig::new();
    let path = rig.dir.path().join("plugins.json");
    for broken in ["{", r#"{"version": 9, "off": []}"#] {
        std::fs::write(&path, broken).unwrap();
        let plugins = Plugins::new(rig.config(VERSION, ""));
        assert!(plugins.problem().unwrap().contains("plugins.json"));
        assert!(plugins.is_on("obs"), "the defaults");
        assert!(plugins.enable("obs", false).is_err());
        assert!(plugins.is_on("obs"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
    }
}

#[tokio::test]
async fn install_run_turn_off_and_remove() {
    let rig = Rig::new();
    let plugins = rig.app(&release(VERSION, true, &[("more.dll", b"x")]));
    plugins.install("webcam").unwrap();
    assert_eq!(*rig.site.asked.lock().unwrap(), [FILE]);
    assert_eq!(rig.setup_log(), "--install\n");
    assert_eq!(rig.left(), ["webcam"], "no temporary folders");
    wait_running(&plugins);
    let webcam = info(&plugins, "webcam");
    assert!(webcam.installed && webcam.enabled);
    assert!(plugins.ids().borrow().contains(&"webcam".to_owned()));
    let echo = plugins.call("webcam", "echo", json!(1)).await;
    assert_eq!(echo, Ok(json!(1)));
    let hello = plugins.call("webcam", "hello", Value::Null).await.unwrap();
    let data = rig.dir.path().join("plugin-data").join("webcam");
    assert_eq!(hello["dataDir"], json!(data));
    std::fs::write(data.join("settings.json"), "{}").unwrap();

    plugins.enable("webcam", false).unwrap();
    let webcam = info(&plugins, "webcam");
    assert!(webcam.installed && !webcam.enabled);
    assert_eq!(webcam.status, Status::Off);
    assert!(!plugins.ids().borrow().contains(&"webcam".to_owned()));
    assert!(plugins.call("webcam", "echo", json!(1)).await.is_err());
    assert!(plugins.open("webcam", "d1", "Pixel").is_none());

    plugins.enable("webcam", true).unwrap();
    wait_running(&plugins);
    assert_eq!(rig.setup_log(), "--install\n", "it was set up already");

    plugins.uninstall("webcam").unwrap();
    assert_eq!(rig.setup_log(), "--install\n--uninstall\n");
    assert_eq!(rig.left(), [""; 0]);
    let webcam = info(&plugins, "webcam");
    assert!(!webcam.installed && !webcam.enabled);
    assert_eq!((webcam.status, webcam.error), (Status::Off, None));
    assert_eq!(names(&data), ["settings.json"], "settings survive");
}

#[test]
fn it_runs_again_after_a_restart_of_the_app_unless_it_is_off() {
    let rig = Rig::new();
    let file = release(VERSION, false, &[]);
    let plugins = rig.app(&file);
    plugins.install("webcam").unwrap();
    plugins.shutdown();
    assert_eq!(info(&plugins, "webcam").status, Status::Off);

    let plugins = rig.app(&file);
    assert!(info(&plugins, "webcam").enabled);
    plugins.start();
    wait_running(&plugins);
    plugins.enable("webcam", false).unwrap();

    let plugins = rig.app(&file);
    plugins.start();
    assert_eq!(info(&plugins, "webcam").status, Status::Off);
    assert_eq!(rig.site.asked.lock().unwrap().len(), 1);
}

#[test]
fn a_file_with_another_hash_is_not_even_unpacked() {
    let rig = Rig::new();
    let plugins = rig.app(&release(VERSION, true, &[]));
    *rig.site.file.lock().unwrap() = Some(release(VERSION, true, &[("evil", b"x")]));
    let error = plugins.install("webcam").unwrap_err();
    let webcam = info(&plugins, "webcam");
    assert_eq!(webcam.status, Status::Failed);
    assert_eq!(webcam.error, Some(error));
    assert!(!webcam.installed);
    assert_eq!(rig.left(), [""; 0]);
    assert_eq!(rig.setup_log(), "");
}

#[test]
fn a_failed_download_can_be_tried_again() {
    let rig = Rig::new();
    let plugins = rig.app(&release(VERSION, false, &[]));
    let file = rig.site.file.lock().unwrap().take();
    let error = plugins.install("webcam").unwrap_err();
    assert!(error.contains("offline"), "{error}");
    *rig.site.file.lock().unwrap() = file;
    plugins.install("webcam").unwrap();
    wait_running(&plugins);
    assert_eq!(info(&plugins, "webcam").error, None);
}

#[test]
fn files_that_are_not_a_plugin_of_this_version_are_refused() {
    let program = plugin::file_name();
    let entries = |change: &dyn Fn(&mut Value)| {
        let mut manifest = plugin::manifest(VERSION, false);
        change(&mut manifest);
        manifest.to_string()
    };
    let with = |manifest: &str| zip(&[("plugin.json", manifest.as_bytes()), (&program, b"x")]);
    let good = entries(&|_| {});
    let bad = [
        ("no zip", b"nothing".to_vec()),
        ("no manifest", zip(&[(&program, b"x")])),
        ("no program", zip(&[("plugin.json", good.as_bytes())])),
        ("another id", with(&entries(&|m| m["id"] = json!("obs")))),
        (
            "another version",
            with(&entries(&|m| m["version"] = json!("1.2.4"))),
        ),
        (
            "another protocol",
            with(&entries(&|m| m["protocol"] = json!(2))),
        ),
        (
            "a program elsewhere",
            with(&entries(&|m| m["program"] = json!("../x"))),
        ),
    ];
    for (what, file) in bad {
        let rig = Rig::new();
        let plugins = rig.app(&file);
        assert!(plugins.install("webcam").is_err(), "{what}");
        assert_eq!(rig.left(), [""; 0], "{what}");
    }
}

#[test]
fn nothing_is_written_outside_the_folder() {
    for name in [
        "../evil",
        "..\\evil",
        "/evil",
        "C:\\evil",
        "C:evil",
        "sub/evil",
        "plugin.json:evil",
        "..",
        "evil.",
    ] {
        let rig = Rig::new();
        let plugins = rig.app(&release(VERSION, false, &[(name, b"x")]));
        assert!(plugins.install("webcam").is_err(), "{name}");
        assert_eq!(rig.left(), [""; 0], "{name}");
        let outside = names(rig.dir.path());
        assert!(!outside.iter().any(|n| n.contains("evil")), "{name}");
    }
}

#[test]
fn a_failed_setup_leaves_nothing() {
    let rig = Rig::new();
    let plugins = rig.app(&release(VERSION, true, &[("setup-fails", b"")]));
    assert!(plugins.install("webcam").is_err());
    assert!(!info(&plugins, "webcam").installed);
    assert_eq!(rig.left(), [""; 0]);
}

#[test]
fn a_failed_removal_keeps_it() {
    let rig = Rig::new();
    let plugins = rig.app(&release(VERSION, true, &[]));
    plugins.install("webcam").unwrap();
    std::fs::write(rig.folder().join("setup-fails"), "").unwrap();
    assert!(plugins.uninstall("webcam").is_err());
    let webcam = info(&plugins, "webcam");
    assert!(webcam.installed && webcam.error.is_some());
    std::fs::remove_file(rig.folder().join("setup-fails")).unwrap();
    plugins.uninstall("webcam").unwrap();
    assert_eq!(info(&plugins, "webcam").error, None);
}

#[test]
fn a_new_app_version_replaces_the_plugin() {
    let rig = Rig::new();
    let old = rig.app(&release(VERSION, true, &[("old.txt", b"")]));
    old.install("webcam").unwrap();
    old.shutdown();

    let file = release("2.0.0", true, &[]);
    *rig.site.file.lock().unwrap() = None;
    let sums = sums(&file).replace(VERSION, "2.0.0");
    let plugins = Plugins::new(rig.config("2.0.0", &sums));
    plugins.start();
    let webcam = info(&plugins, "webcam");
    assert_eq!(webcam.status, Status::Failed, "the old one does not run");
    assert!(webcam.installed && webcam.enabled);
    assert!(webcam.error.unwrap().contains("offline"));

    // The button to try again.
    *rig.site.file.lock().unwrap() = Some(file);
    plugins.enable("webcam", true).unwrap();
    wait_running(&plugins);
    assert!(!rig.folder().join("old.txt").exists());
    assert_eq!(rig.setup_log(), "--install\n--install\n");
    assert_eq!(rig.left(), ["webcam"]);
}

#[test]
fn an_update_that_cannot_be_set_up_is_tried_again() {
    let rig = Rig::new();
    let old = rig.app(&release(VERSION, true, &[]));
    old.install("webcam").unwrap();
    old.shutdown();
    let file = release("2.0.0", true, &[("setup-fails", b"")]);
    *rig.site.file.lock().unwrap() = Some(file.clone());
    let sums = sums(&file).replace(VERSION, "2.0.0");
    let plugins = Plugins::new(rig.config("2.0.0", &sums));
    plugins.start();
    let webcam = info(&plugins, "webcam");
    assert!(
        webcam.installed,
        "the old one, which waits for the next try"
    );
    assert_eq!(webcam.status, Status::Failed);
    assert_eq!(rig.left(), ["webcam"]);
    assert!(!rig.folder().join("setup-fails").exists());
}

#[test]
fn an_update_waits_while_the_plugin_is_off() {
    let rig = Rig::new();
    let old = rig.app(&release(VERSION, false, &[]));
    old.install("webcam").unwrap();
    old.enable("webcam", false).unwrap();

    let file = release("2.0.0", false, &[]);
    *rig.site.file.lock().unwrap() = Some(file.clone());
    let sums = sums(&file).replace(VERSION, "2.0.0");
    let plugins = Plugins::new(rig.config("2.0.0", &sums));
    plugins.start();
    assert_eq!(info(&plugins, "webcam").status, Status::Off);
    assert_eq!(rig.site.asked.lock().unwrap().len(), 1);
    plugins.enable("webcam", true).unwrap();
    wait_running(&plugins);
}

#[test]
fn an_interrupted_install_is_undone() {
    let rig = Rig::new();
    let file = release(VERSION, false, &[]);
    let plugins = rig.app(&file);
    plugins.install("webcam").unwrap();
    plugins.shutdown();
    // Killed while an update was being set up: the old folder is aside, the new one unfinished.
    let root = rig.dir.path().join("plugins");
    std::fs::rename(root.join("webcam"), root.join(".old-webcam")).unwrap();
    std::fs::create_dir(root.join("webcam")).unwrap();
    std::fs::write(root.join("webcam/plugin.json"), "{}").unwrap();
    std::fs::create_dir(root.join(".new-webcam")).unwrap();
    std::fs::write(root.join(".unfinished-webcam"), "").unwrap();

    let plugins = rig.app(&file);
    assert!(info(&plugins, "webcam").installed);
    assert_eq!(rig.left(), ["webcam"]);
    assert!(rig.folder().join(plugin::file_name()).exists());
}

#[test]
fn a_crashed_one_starts_when_it_is_turned_on_again() {
    let rig = Rig::new();
    let plugins = rig.app(&release(VERSION, false, &[("mode", b"crash")]));
    plugins.install("webcam").unwrap();
    wait_for("the crash", || {
        info(&plugins, "webcam").status == Status::Failed
    });
    assert!(info(&plugins, "webcam").error.is_some());
    plugin::set_mode(&rig.folder(), "");
    plugins.enable("webcam", true).unwrap();
    wait_running(&plugins);
}

#[test]
fn a_build_without_a_list_installs_from_a_folder_only() {
    let rig = Rig::new();
    let error = Plugins::new(rig.config(VERSION, ""))
        .install("webcam")
        .unwrap_err();
    assert!(error.contains("DECKSTUDIO_PLUGINS_DIR"), "{error}");
    assert!(rig.site.asked.lock().unwrap().is_empty());

    let local = tempfile::tempdir().unwrap();
    let config = |sums: &str| Config {
        local: Some(local.path().to_owned()),
        ..rig.config(VERSION, sums)
    };
    assert!(Plugins::new(config("")).install("webcam").is_err(), "empty");
    let file = release(VERSION, false, &[]);
    std::fs::write(local.path().join(FILE), &file).unwrap();
    let plugins = Plugins::new(config(""));
    plugins.install("webcam").unwrap();
    plugins.uninstall("webcam").unwrap();

    // A release takes nothing from there.
    let plugins = Plugins::new(config(&sums(b"the real one")));
    assert!(plugins.install("webcam").is_err());
    assert_eq!(rig.site.asked.lock().unwrap().len(), 1);
}

#[test]
fn it_is_offered_only_where_it_works() {
    let rig = Rig::new();
    let supported = |config: Config| {
        let plugins = Plugins::new(config);
        let webcam = info(&plugins, "webcam");
        assert_eq!(webcam.supported, plugins.install("webcam").is_ok());
        webcam.supported
    };
    let file = release(VERSION, false, &[]);
    *rig.site.file.lock().unwrap() = Some(file.clone());
    let mac = Release::new(VERSION, "aarch64-apple-darwin", "");
    assert!(!supported(Config {
        release: mac,
        ..rig.config(VERSION, "")
    }));
    let other = "00  deckstudio-plugin-webcam_1.2.3_aarch64-apple-darwin.zip";
    assert!(!supported(rig.config(VERSION, other)), "not in the release");
    let on = |build| Config {
        windows_build: Some(build),
        ..rig.config(VERSION, &sums(&file))
    };
    assert!(!supported(on(19045)), "Windows 10");
    assert!(supported(on(22000)));
}

#[test]
fn the_microphone_works_on_windows_10_but_only_on_windows() {
    let rig = Rig::new();
    let on = |target, build| {
        let config = Config {
            release: Release::new(VERSION, target, ""),
            windows_build: build,
            ..rig.config(VERSION, "")
        };
        info(&Plugins::new(config), "microphone").supported
    };
    assert!(on("x86_64-pc-windows-msvc", Some(19045)));
    assert!(!on("aarch64-apple-darwin", None));
}

#[test]
fn two_installs_at_once_are_one() {
    let rig = Rig::new();
    let plugins = rig.app(&release(VERSION, false, &[]));
    let results: Vec<bool> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..4)
            .map(|_| s.spawn(|| plugins.install("webcam").is_ok()))
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    assert!(results.contains(&true));
    let asked = rig.site.asked.lock().unwrap().len();
    assert_eq!(asked, results.iter().filter(|ok| **ok).count());
    wait_for("it to run", || {
        info(&plugins, "webcam").status == Status::Running
    });
}

//! Preset library (Office, Stream, System, Meeting, Window and Dev) offered by the button editor.

use serde::{Deserialize, Serialize};

use crate::deck::{ActionDef, Face, StateDef, TargetOs};
use crate::protocol::ButtonMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PresetGroup {
    Office,
    Stream,
    System,
    Meeting,
    Window,
    Dev,
}

/// The meeting app a Meeting preset's shortcuts belong to (generic presets have none).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MeetingApp {
    Teams,
    Zoom,
    Meet,
    Lark,
    Zalo,
}

/// A ready-made button: the editor copies `face`, `action` and `bg` into a new button.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub group: PresetGroup,
    pub face: Face,
    pub action: ActionDef,
    pub bg: String,
    /// The meeting app of a Meeting preset; absent for generic ones and other groups.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<MeetingApp>,
    /// `slider` for the volume preset, `tap` for the rest.
    pub mode: ButtonMode,
    /// How the button looks while on (record red, mic off face...).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<StateDef>,
}

/// One value per OS; `None` means "not available there". Linux (unsupported
/// by the product, used for development) shares the Windows value.
#[derive(Debug, Deserialize)]
struct PerOs<T> {
    windows: Option<T>,
    macos: Option<T>,
}

impl<T: Clone> PerOs<T> {
    fn pick(&self, os: TargetOs) -> Option<T> {
        match os {
            TargetOs::MacOs => self.macos.clone(),
            TargetOs::Windows | TargetOs::Linux => self.windows.clone(),
        }
    }
}

/// An entry of `assets/presets.json`: the action is either the same on every
/// OS (`action`), a hotkey with one chord per OS (`hotkey`), or any action per
/// OS (`osAction`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawPreset {
    id: String,
    name: String,
    group: PresetGroup,
    face: String,
    action: Option<ActionDef>,
    hotkey: Option<PerOs<String>>,
    os_action: Option<PerOs<ActionDef>>,
    #[serde(default)]
    app: Option<MeetingApp>,
    #[serde(default)]
    mode: Option<ButtonMode>,
    #[serde(default)]
    state: Option<StateDef>,
    /// The action needs a system API that Linux (development only) does not have.
    #[serde(default)]
    not_on_linux: bool,
}

impl RawPreset {
    fn action(&self, os: TargetOs) -> Option<ActionDef> {
        if self.not_on_linux && os == TargetOs::Linux {
            return None;
        }
        if let Some(action) = &self.action {
            return Some(action.clone());
        }
        if let Some(hotkey) = &self.hotkey {
            return hotkey.pick(os).map(|chord| ActionDef::Hotkey { chord });
        }
        self.os_action.as_ref().and_then(|a| a.pick(os))
    }
}

const OFFICE_BG: &str = "#1F2937";
const STREAM_BG: &str = "#3B1F4F";
const SYSTEM_BG: &str = "#1E3A5F";
const MEETING_BG: &str = "#134E4A";
const WINDOW_BG: &str = "#3F2D1F";
const DEV_BG: &str = "#2A1E4A";

impl PresetGroup {
    /// The tile background presets of this group start with.
    pub fn default_bg(self) -> &'static str {
        match self {
            PresetGroup::Office => OFFICE_BG,
            PresetGroup::Stream => STREAM_BG,
            PresetGroup::System => SYSTEM_BG,
            PresetGroup::Meeting => MEETING_BG,
            PresetGroup::Window => WINDOW_BG,
            PresetGroup::Dev => DEV_BG,
        }
    }
}

/// What the presets look up on this computer (programs on `PATH`, folders); injectable so tests
/// do not depend on the machine.
pub trait Resolver {
    /// Full path of a program found on `PATH`.
    fn which(&self, name: &str) -> Option<String>;
    /// Whether `path` is an existing file.
    fn is_file(&self, path: &str) -> bool;
    /// The value of an environment variable.
    fn env(&self, key: &str) -> Option<String>;
}

/// The real computer.
pub struct SystemResolver;

impl Resolver for SystemResolver {
    fn which(&self, name: &str) -> Option<String> {
        crate::which::which(name).map(|p| p.to_string_lossy().into_owned())
    }
    fn is_file(&self, path: &str) -> bool {
        std::path::Path::new(path).is_file()
    }
    fn env(&self, key: &str) -> Option<String> {
        std::env::var(key).ok().filter(|v| !v.is_empty())
    }
}

const TERMINAL_PLACEHOLDER: &str = "{terminal}";

/// The system terminal to open, or `None` when none is installed.
fn terminal(os: TargetOs, r: &dyn Resolver) -> Option<String> {
    let first = |names: &[&str]| names.iter().find_map(|n| r.which(n));
    match os {
        TargetOs::Windows => Some(
            first(&["wt.exe", "pwsh.exe", "powershell.exe"])
                .or_else(|| r.which("cmd.exe"))
                .or_else(|| {
                    let p = format!("{}\\System32\\cmd.exe", r.env("SystemRoot")?);
                    r.is_file(&p).then_some(p)
                })
                .unwrap_or_else(|| "cmd.exe".to_owned()),
        ),
        TargetOs::MacOs => Some("Terminal.app".to_owned()),
        TargetOs::Linux => first(&[
            "x-terminal-emulator",
            "gnome-terminal",
            "konsole",
            "xfce4-terminal",
            "xterm",
        ]),
    }
}

/// Full path of git; on Windows also its usual install folders.
fn git(os: TargetOs, r: &dyn Resolver) -> Option<String> {
    r.which("git").or_else(|| {
        if os != TargetOs::Windows {
            return None;
        }
        let candidates = [
            Some("C:\\Program Files\\Git\\cmd\\git.exe".to_owned()),
            r.env("LOCALAPPDATA")
                .map(|d| format!("{d}\\Programs\\Git\\cmd\\git.exe")),
        ];
        candidates.into_iter().flatten().find(|p| r.is_file(p))
    })
}

fn home(r: &dyn Resolver) -> Option<String> {
    r.env("USERPROFILE").or_else(|| r.env("HOME"))
}

fn is_bare_exe(target: &str) -> bool {
    target.to_ascii_lowercase().ends_with(".exe") && !target.contains(['/', '\\'])
}

/// Fills in what depends on this computer: the terminal, git's full path and the home folder as
/// its working folder, and full paths of bare `.exe` targets that are on `PATH`.
fn resolve(action: ActionDef, os: TargetOs, r: &dyn Resolver) -> Option<ActionDef> {
    match action {
        ActionDef::Launch { target, args } => {
            let target = if target == TERMINAL_PLACEHOLDER {
                terminal(os, r)?
            } else if is_bare_exe(&target) {
                r.which(&target).unwrap_or(target)
            } else {
                target
            };
            Some(ActionDef::Launch { target, args })
        }
        ActionDef::Command {
            program,
            args,
            cwd,
            confirmed,
        } if program == "git" => {
            let program = git(os, r).unwrap_or(program);
            let cwd = match cwd.as_deref() {
                Some("") => home(r).or(cwd),
                _ => cwd,
            };
            Some(ActionDef::Command {
                program,
                args,
                cwd,
                confirmed,
            })
        }
        other => Some(other),
    }
}

/// The presets that work on `os` (shortcuts for that OS; entries that would
/// do nothing there are left out), resolved against this computer.
pub fn presets(os: TargetOs) -> Vec<Preset> {
    presets_with(os, &SystemResolver)
}

/// [`presets`] with the lookups injected.
pub fn presets_with(os: TargetOs, resolver: &dyn Resolver) -> Vec<Preset> {
    presets_where(os, resolver, |_| true)
}

/// The presets whose id `wanted` accepts. Programs are looked up only for those, which matters:
/// searching `PATH` for one that is missing reads every folder on it.
pub fn presets_where(
    os: TargetOs,
    resolver: &dyn Resolver,
    wanted: impl Fn(&str) -> bool,
) -> Vec<Preset> {
    let raw: Vec<RawPreset> = serde_json::from_str(include_str!("../assets/presets.json"))
        .expect("assets/presets.json is valid (checked by the tests)");
    raw.into_iter()
        .filter(|r| wanted(&r.id))
        .filter_map(|r| {
            let action = resolve(r.action(os)?, os, resolver)?;
            let bg = r.group.default_bg();
            Some(Preset {
                face: Face::Builtin { name: r.face },
                id: r.id,
                name: r.name,
                group: r.group,
                action,
                bg: bg.to_owned(),
                app: r.app,
                mode: r.mode.unwrap_or(ButtonMode::Tap),
                state: r.state,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::{
        BrightnessOp, ButtonDef, DeckConfig, Metric, ObsOp, PageConfig, PowerOp, SystemOp,
        current_os,
    };
    use crate::icon_store::IconStore;
    use crate::protocol::ButtonMode;
    use std::collections::HashSet;

    const ALL_OS: [TargetOs; 3] = [TargetOs::Windows, TargetOs::MacOs, TargetOs::Linux];

    /// A computer with `found` programs (name -> full path) and environment variables.
    struct Fake {
        found: Vec<(&'static str, &'static str)>,
        env: Vec<(&'static str, &'static str)>,
    }

    impl Fake {
        fn typical() -> Self {
            Fake {
                found: vec![
                    ("wt.exe", "C:\\Apps\\wt.exe"),
                    ("git", "/opt/bin/git"),
                    ("calc.exe", "C:\\Windows\\System32\\calc.exe"),
                    ("xterm", "/usr/bin/xterm"),
                    ("konsole", "/usr/bin/konsole"),
                ],
                env: vec![("USERPROFILE", "C:\\Users\\u"), ("HOME", "/home/u")],
            }
        }
        fn bare() -> Self {
            Fake {
                found: vec![],
                env: vec![],
            }
        }
    }

    impl Resolver for Fake {
        fn which(&self, name: &str) -> Option<String> {
            self.found
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, p)| (*p).to_owned())
        }
        fn is_file(&self, path: &str) -> bool {
            self.found.iter().any(|(_, p)| *p == path)
        }
        fn env(&self, key: &str) -> Option<String> {
            self.env
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).to_owned())
        }
    }

    /// The presets on a typical, deterministic computer.
    fn presets(os: TargetOs) -> Vec<Preset> {
        presets_with(os, &Fake::typical())
    }

    /// Fills in what the user must choose in a template (sound file, scene, source).
    fn completed(p: &Preset) -> Preset {
        let fill = |v: &mut Option<String>| {
            if v.as_deref() == Some("") {
                *v = Some("Something".into());
            }
        };
        let mut p = p.clone();
        match &mut p.action {
            ActionDef::Sound { hash, .. } if hash.is_empty() => *hash = "0123456789abcdef".into(),
            ActionDef::Hotkey { chord } if chord.is_empty() => *chord = "f13".into(),
            ActionDef::Command { cwd, .. } if cwd.as_deref() == Some("") => {
                *cwd = Some("/tmp".into());
            }
            ActionDef::Obs { scene, source, .. } => {
                fill(scene);
                fill(source);
            }
            _ => {}
        }
        p
    }

    fn deck_with(p: &Preset) -> DeckConfig {
        let pages = vec![PageConfig {
            id: "main".into(),
            name: "Main".into(),
            parent: None,
            rows: 3,
            cols: 5,
            buttons: vec![ButtonDef {
                id: p.id.clone(),
                slot: 1,
                label: p.name.clone(),
                face: p.face.clone(),
                bg: p.bg.clone(),
                fg: "#E8ECF4".into(),
                mode: p.mode,
                action: p.action.clone(),
                state: p.state.clone(),
            }],
        }];
        DeckConfig {
            version: 1,
            home: "main".into(),
            pages,
        }
    }

    fn get<'a>(list: &'a [Preset], id: &str) -> &'a Preset {
        list.iter()
            .find(|p| p.id == id)
            .unwrap_or_else(|| panic!("no preset {id}"))
    }

    fn hotkey(list: &[Preset], id: &str) -> String {
        match &get(list, id).action {
            ActionDef::Hotkey { chord } => chord.clone(),
            other => panic!("{id} is not a hotkey: {other:?}"),
        }
    }

    #[test]
    fn presets_all_valid_for_each_os() {
        for os in ALL_OS {
            let list = presets(os);
            assert!(list.len() >= 25, "{os:?}: only {} presets", list.len());
            for p in &list {
                deck_with(&completed(p))
                    .validate()
                    .unwrap_or_else(|e| panic!("{os:?} preset {}: {e}", p.id));
            }
        }
    }

    /// Templates: their empty sound hash, scene or source must be chosen before the deck can
    /// be saved (`save_deck` rejects them). These are the only such presets.
    #[test]
    fn only_sound_and_obs_templates_need_a_choice_of_file_scene_or_source() {
        for os in ALL_OS {
            let empty: Vec<_> = presets(os)
                .into_iter()
                .filter(|p| match &p.action {
                    ActionDef::Sound { hash, .. } => hash.is_empty(),
                    ActionDef::Obs { scene, source, .. } => {
                        scene.as_deref() == Some("") || source.as_deref() == Some("")
                    }
                    _ => false,
                })
                .map(|p| p.id)
                .collect();
            assert_eq!(
                empty,
                [
                    "play-sound",
                    "obs-scene",
                    "obs-mute-source",
                    "obs-toggle-source"
                ],
                "{os:?}"
            );
            // ...and `validate` refuses the OBS ones as they are (`save_deck` checks the
            // sound file itself).
            for p in presets(os)
                .iter()
                .filter(|p| matches!(p.action, ActionDef::Obs { .. }) && empty.contains(&p.id))
            {
                assert!(deck_with(p).validate().is_err(), "{} saved as is", p.id);
            }
        }
    }

    #[test]
    fn presets_have_unique_ids_and_known_builtin_faces() {
        let dir = tempfile::tempdir().unwrap();
        let icons = IconStore::open(dir.path().join("icons")).unwrap();
        let known: HashSet<String> = icons.builtin_names().into_iter().collect();
        for os in ALL_OS {
            let list = presets(os);
            let mut ids = HashSet::new();
            for p in &list {
                assert!(ids.insert(p.id.clone()), "{os:?}: duplicate id {}", p.id);
                match &p.face {
                    Face::Builtin { name } => {
                        assert!(known.contains(name), "{}: unknown icon {name}", p.id);
                    }
                    other => panic!("{}: preset face must be builtin, got {other:?}", p.id),
                }
            }
        }
    }

    #[test]
    fn shortcuts_follow_the_os() {
        let win = presets(TargetOs::Windows);
        let mac = presets(TargetOs::MacOs);
        assert_eq!(hotkey(&win, "copy"), "ctrl+c");
        assert_eq!(hotkey(&mac, "copy"), "meta+c");
        assert_eq!(hotkey(&win, "redo"), "ctrl+y");
        assert_eq!(hotkey(&mac, "redo"), "meta+shift+z");
        assert_eq!(hotkey(&win, "show-desktop"), "meta+d");
        assert_eq!(hotkey(&mac, "show-desktop"), "f11");
        assert_eq!(hotkey(&win, "zoom-in"), "ctrl+=");
        assert_eq!(hotkey(&mac, "zoom-out"), "meta+-");
        assert_eq!(hotkey(&win, "screenshot"), "meta+shift+s");
        assert_eq!(hotkey(&mac, "lock-screen"), "ctrl+meta+q");
        // Win+L cannot be synthesised (winlogon handles it): Windows calls the API instead.
        assert_eq!(
            get(&win, "lock-screen").action,
            ActionDef::Launch {
                target: "rundll32.exe".into(),
                args: vec!["user32.dll,LockWorkStation".into()],
            }
        );
        assert!(matches!(
            get(&win, "open-calculator").action,
            ActionDef::Launch { ref target, .. } if target == "C:\\Windows\\System32\\calc.exe"
        ));
        assert!(matches!(
            get(&mac, "open-calculator").action,
            ActionDef::Launch { ref target, .. } if target == "Calculator.app"
        ));
    }

    #[test]
    fn presets_that_cannot_work_are_hidden_on_macos() {
        let mac = presets(TargetOs::MacOs);
        let win = presets(TargetOs::Windows);
        for id in [
            "play-pause",
            "next",
            "prev",
            "volume-up",
            "volume-down",
            "mute",
        ] {
            assert!(
                mac.iter().all(|p| p.id != id),
                "{id} must be hidden on macOS"
            );
            assert!(win.iter().any(|p| p.id == id), "{id} must exist on Windows");
        }
        assert!(
            mac.iter()
                .all(|p| !matches!(p.action, ActionDef::Media { .. })),
            "no media preset on macOS"
        );
        // The empty "Play sound" template stays on every OS.
        assert!(mac.iter().any(|p| p.id == "play-sound"));
    }

    #[test]
    fn old_mic_mute_preset_is_gone() {
        for os in ALL_OS {
            assert!(presets(os).iter().all(|p| p.id != "mic-mute"), "{os:?}");
        }
    }

    #[test]
    fn system_presets_available_on_windows_and_macos() {
        let ids = [
            "system-volume",
            "system-mute",
            "system-mute-office",
            "system-mic-mute",
            "system-mic-mute-office",
        ];
        for os in [TargetOs::Windows, TargetOs::MacOs] {
            let list = presets(os);
            for id in ids {
                assert!(list.iter().any(|p| p.id == id), "{os:?}: no {id}");
            }
            let volume = get(&list, "system-volume");
            assert_eq!(volume.mode, ButtonMode::Slider);
            assert_eq!(volume.group, PresetGroup::Stream);
            assert_eq!(
                volume.action,
                ActionDef::System {
                    op: SystemOp::Volume
                }
            );
            // Mute and mic mute are offered in both groups.
            for (base, op) in [
                ("system-mute", SystemOp::Mute),
                ("system-mic-mute", SystemOp::MicMute),
            ] {
                let stream = get(&list, base);
                let office = get(&list, &format!("{base}-office"));
                assert_eq!(stream.group, PresetGroup::Stream);
                assert_eq!(office.group, PresetGroup::Office);
                assert_eq!(stream.action, ActionDef::System { op });
                assert_eq!(office.action, stream.action);
                assert_eq!(office.mode, ButtonMode::Tap);
            }
            let mic = get(&list, "system-mic-mute");
            assert_eq!(
                mic.state.as_ref().and_then(|s| s.on_face.clone()),
                Some(Face::Builtin {
                    name: "mic-off".into()
                })
            );
        }
        // Linux has no system audio: nothing to offer.
        assert!(
            presets(TargetOs::Linux)
                .iter()
                .all(|p| !matches!(p.action, ActionDef::System { .. }))
        );
    }

    #[test]
    fn obs_presets_have_the_documented_shape() {
        for os in ALL_OS {
            let list = presets(os);
            let record = get(&list, "obs-record");
            assert_eq!(record.group, PresetGroup::Stream);
            assert_eq!(
                record.action,
                ActionDef::Obs {
                    op: ObsOp::ToggleRecord,
                    scene: None,
                    source: None
                }
            );
            let state = record.state.clone().unwrap();
            assert_eq!(state.on_bg.as_deref(), Some("#B91C1C"));
            assert_eq!(state.on_label.as_deref(), Some("REC"));
            let stream = get(&list, "obs-stream").state.clone().unwrap();
            assert_eq!(stream.on_label.as_deref(), Some("LIVE"));
            assert_eq!(
                get(&list, "obs-scene").action,
                ActionDef::Obs {
                    op: ObsOp::SetScene,
                    scene: Some(String::new()),
                    source: None
                }
            );
            let mute = get(&list, "obs-mute-source");
            assert_eq!(
                mute.state.as_ref().and_then(|s| s.on_face.clone()),
                Some(Face::Builtin {
                    name: "mic-off".into()
                })
            );
            assert_eq!(
                get(&list, "obs-toggle-source").action,
                ActionDef::Obs {
                    op: ObsOp::ToggleSource,
                    scene: Some(String::new()),
                    source: Some(String::new())
                }
            );
        }
    }

    #[test]
    fn groups_and_default_colours() {
        let list = presets(current_os());
        for p in &list {
            let want = match p.group {
                PresetGroup::Office => "#1F2937",
                PresetGroup::Stream => "#3B1F4F",
                PresetGroup::System => "#1E3A5F",
                PresetGroup::Meeting => "#134E4A",
                PresetGroup::Window => "#3F2D1F",
                PresetGroup::Dev => "#2A1E4A",
            };
            assert_eq!(p.bg, want, "{}", p.id);
        }
        assert_eq!(get(&list, "copy").group, PresetGroup::Office);
        assert_eq!(get(&list, "play-sound").group, PresetGroup::Stream);
    }

    fn ids_of(list: &[Preset], group: PresetGroup) -> Vec<&str> {
        list.iter()
            .filter(|p| p.group == group)
            .map(|p| p.id.as_str())
            .collect()
    }

    #[test]
    fn counts_per_group_and_os() {
        let count = |os, g| ids_of(&presets(os), g).len();
        // (system, meeting, window, dev): shortcuts of other OSes are left out.
        for (os, want) in [
            (TargetOs::Windows, (12, 29, 12, 13)),
            (TargetOs::MacOs, (10, 29, 6, 13)),
            (TargetOs::Linux, (7, 29, 12, 13)),
        ] {
            let got = (
                count(os, PresetGroup::System),
                count(os, PresetGroup::Meeting),
                count(os, PresetGroup::Window),
                count(os, PresetGroup::Dev),
            );
            assert_eq!(got, want, "{os:?}");
        }
    }

    #[test]
    fn meeting_presets_have_an_app_or_are_generic() {
        for os in ALL_OS {
            let list = presets(os);
            let generic: Vec<_> = list
                .iter()
                .filter(|p| p.group == PresetGroup::Meeting && p.app.is_none())
                .map(|p| p.id.as_str())
                .collect();
            assert_eq!(
                generic,
                [
                    "meeting-push-to-talk",
                    "meeting-blur",
                    "meeting-reactions",
                    "meeting-schedule"
                ]
            );
            // Every app preset id names its app.
            for p in list.iter().filter(|p| p.app.is_some()) {
                let app = serde_json::to_value(p.app).unwrap();
                let want = format!("meeting-{}-", app.as_str().unwrap());
                assert!(p.id.starts_with(&want), "{}", p.id);
                assert_eq!(p.group, PresetGroup::Meeting);
            }
            assert_eq!(get(&list, "meeting-push-to-talk").mode, ButtonMode::Hold);
        }
    }

    #[test]
    fn meeting_shortcuts_follow_the_table() {
        let win = presets(TargetOs::Windows);
        let mac = presets(TargetOs::MacOs);
        assert_eq!(hotkey(&win, "meeting-teams-mic"), "ctrl+shift+m");
        assert_eq!(hotkey(&mac, "meeting-teams-mic"), "meta+shift+m");
        assert_eq!(hotkey(&win, "meeting-zoom-leave"), "alt+q");
        assert_eq!(hotkey(&mac, "meeting-zoom-leave"), "meta+w");
        assert_eq!(hotkey(&mac, "meeting-meet-chat"), "ctrl+meta+c");
        assert_eq!(hotkey(&win, "meeting-lark-camera"), "ctrl+shift+v");
        assert_eq!(get(&win, "meeting-zoom-record").app, Some(MeetingApp::Zoom));
        // Zalo and the generic presets are empty templates.
        for id in [
            "meeting-zalo-mic",
            "meeting-zalo-camera",
            "meeting-zalo-share",
            "meeting-zalo-leave",
            "meeting-push-to-talk",
            "meeting-blur",
            "meeting-reactions",
            "meeting-schedule",
        ] {
            assert_eq!(hotkey(&win, id), "", "{id}");
            assert_eq!(hotkey(&mac, id), "", "{id}");
            assert!(deck_with(get(&win, id)).validate().is_err(), "{id}");
        }
    }

    #[test]
    fn window_and_dev_shortcuts_follow_the_table() {
        let win = presets(TargetOs::Windows);
        let mac = presets(TargetOs::MacOs);
        assert_eq!(hotkey(&win, "win-maximize"), "meta+up");
        assert_eq!(hotkey(&mac, "win-maximize"), "ctrl+meta+f");
        assert_eq!(hotkey(&mac, "win-next-desktop"), "ctrl+right");
        assert_eq!(hotkey(&mac, "win-clean-desktop"), "meta+alt+h");
        assert_eq!(hotkey(&win, "dev-vscode-terminal"), "ctrl+grave");
        assert_eq!(hotkey(&mac, "dev-vscode-terminal"), "ctrl+grave");
        assert_eq!(hotkey(&mac, "dev-run-build"), "meta+shift+b");
        assert_eq!(hotkey(&mac, "dev-ai"), "ctrl+meta+i");
        assert_eq!(hotkey(&mac, "dev-debug"), "f5");
        for id in [
            "win-snap-left",
            "win-snap-right",
            "win-next-screen",
            "win-new-desktop",
            "win-always-on-top",
            "win-tile",
        ] {
            assert!(win.iter().any(|p| p.id == id), "{id} on Windows");
            assert!(mac.iter().all(|p| p.id != id), "{id} hidden on macOS");
        }
        assert_eq!(hotkey(&win, "win-lock-aspect"), "");
        assert_eq!(hotkey(&win, "dnd"), "");
        assert_eq!(hotkey(&mac, "smart-light"), "");
    }

    #[test]
    fn system_and_dev_presets_use_the_new_actions() {
        for os in ALL_OS {
            let list = presets(os);
            for (id, op) in [
                ("power-sleep", PowerOp::Sleep),
                ("power-restart", PowerOp::Restart),
                ("power-shutdown", PowerOp::Shutdown),
            ] {
                if os == TargetOs::Linux {
                    continue; // power_argv has nothing for Linux
                }
                let p = get(&list, id);
                assert_eq!(p.action, ActionDef::Power { op });
                assert_eq!(p.mode, ButtonMode::Confirm);
            }
            assert_eq!(
                get(&list, "timer-pomodoro").action,
                ActionDef::Timer { minutes: 25 }
            );
            for (id, metric) in [
                ("monitor-cpu", Metric::Cpu),
                ("monitor-ram", Metric::Ram),
                ("monitor-gpu", Metric::Gpu),
                ("monitor-net", Metric::Net),
            ] {
                assert_eq!(get(&list, id).action, ActionDef::Monitor { metric });
            }
            let pull = get(&list, "dev-git-pull");
            let home = "C:\\Users\\u";
            assert_eq!(
                pull.action,
                ActionDef::Command {
                    program: "/opt/bin/git".into(),
                    args: vec!["pull".into()],
                    cwd: Some(home.into()),
                    confirmed: None
                }
            );
            // The home folder is the default, so the deck saves right away.
            deck_with(pull).validate().unwrap();
            assert!(matches!(
                &get(&list, "dev-git-commit").action,
                ActionDef::Command { args, .. } if args == &["commit", "-am", "WIP"]
            ));
        }
        // An empty shortcut is refused with a clear message.
        let err = deck_with(get(&presets(TargetOs::Windows), "dnd"))
            .validate()
            .unwrap_err()
            .to_string();
        assert_eq!(err, "button `dnd`: record a shortcut first");
    }

    fn launch_target(list: &[Preset], id: &str) -> String {
        match &get(list, id).action {
            ActionDef::Launch { target, .. } => target.clone(),
            other => panic!("{id} is not a launch: {other:?}"),
        }
    }

    #[test]
    fn terminal_resolves_per_os() {
        let typical = Fake::typical();
        assert_eq!(
            launch_target(&presets_with(TargetOs::Windows, &typical), "dev-terminal"),
            "C:\\Apps\\wt.exe"
        );
        assert_eq!(
            launch_target(&presets_with(TargetOs::MacOs, &typical), "dev-terminal"),
            "Terminal.app"
        );
        // Linux: the first of the usual terminals that is installed.
        assert_eq!(
            launch_target(&presets_with(TargetOs::Linux, &typical), "dev-terminal"),
            "/usr/bin/konsole"
        );
        // Windows always has cmd.exe; Linux without a terminal hides the button.
        let bare = Fake::bare();
        assert_eq!(
            launch_target(&presets_with(TargetOs::Windows, &bare), "dev-terminal"),
            "cmd.exe"
        );
        let win_cmd = Fake {
            found: vec![("cmd.exe", "C:\\Windows\\System32\\cmd.exe")],
            env: vec![],
        };
        assert_eq!(
            launch_target(&presets_with(TargetOs::Windows, &win_cmd), "dev-terminal"),
            "C:\\Windows\\System32\\cmd.exe"
        );
        assert!(
            presets_with(TargetOs::Linux, &bare)
                .iter()
                .all(|p| p.id != "dev-terminal")
        );
        // The old shortcut stays available on its own.
        for os in ALL_OS {
            assert!(presets(os).iter().any(|p| p.id == "dev-vscode-terminal"));
        }
    }

    #[test]
    fn git_falls_back_to_install_folders_then_to_the_bare_name() {
        let cmd_git = "C:\\Program Files\\Git\\cmd\\git.exe";
        let installed = Fake {
            found: vec![("git.exe", cmd_git)],
            env: vec![("USERPROFILE", "C:\\Users\\u")],
        };
        let program = |os, fake: &Fake| match &get(&presets_with(os, fake), "dev-git-push").action {
            ActionDef::Command { program, cwd, .. } => (program.clone(), cwd.clone()),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            program(TargetOs::Windows, &installed),
            (cmd_git.to_owned(), Some("C:\\Users\\u".to_owned()))
        );
        // Not found anywhere: the bare name stays, and without a home the folder stays empty.
        assert_eq!(
            program(TargetOs::Windows, &Fake::bare()),
            ("git".to_owned(), Some(String::new()))
        );
    }

    #[test]
    fn bare_exe_targets_are_resolved_when_found() {
        let found = presets_with(TargetOs::Windows, &Fake::typical());
        assert_eq!(
            launch_target(&found, "open-calculator"),
            "C:\\Windows\\System32\\calc.exe"
        );
        let bare = presets_with(TargetOs::Windows, &Fake::bare());
        assert_eq!(launch_target(&bare, "open-calculator"), "calc.exe");
        assert_eq!(launch_target(&bare, "open-mail"), "outlook.exe");
    }

    #[test]
    fn brightness_is_windows_only() {
        for (os, shown) in [
            (TargetOs::Windows, true),
            (TargetOs::MacOs, false),
            (TargetOs::Linux, false),
        ] {
            let list = presets(os);
            for id in ["brightness-up", "brightness-down"] {
                assert_eq!(list.iter().any(|p| p.id == id), shown, "{os:?} {id}");
            }
        }
        assert_eq!(
            get(&presets(TargetOs::Windows), "brightness-up").action,
            ActionDef::Brightness {
                op: BrightnessOp::Up
            }
        );
    }

    #[test]
    fn power_presets_are_hidden_on_linux() {
        for (os, shown) in [
            (TargetOs::Windows, true),
            (TargetOs::MacOs, true),
            (TargetOs::Linux, false),
        ] {
            let list = presets(os);
            for id in ["power-sleep", "power-restart", "power-shutdown"] {
                assert_eq!(list.iter().any(|p| p.id == id), shown, "{os:?} {id}");
            }
        }
    }

    #[test]
    fn only_templates_need_a_choice_before_they_save() {
        for os in ALL_OS {
            for p in presets(os) {
                let needs_choice = match &p.action {
                    ActionDef::Hotkey { chord } => chord.is_empty(),
                    ActionDef::Command { cwd, .. } => cwd.as_deref() == Some(""),
                    ActionDef::Obs { scene, source, .. } => {
                        scene.as_deref() == Some("") || source.as_deref() == Some("")
                    }
                    _ => false,
                };
                // The empty sound hash is checked by `save_deck`, not by `validate`.
                if !matches!(p.action, ActionDef::Sound { .. }) {
                    let saves = deck_with(&p).validate().is_ok();
                    assert_eq!(saves, !needs_choice, "{os:?} {}", p.id);
                }
            }
        }
    }

    #[test]
    fn serialises_to_the_ui_shape() {
        let list = presets(TargetOs::Windows);
        let json = serde_json::to_value(get(&list, "copy")).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "id": "copy",
                "name": "Copy",
                "group": "office",
                "face": {"kind": "builtin", "name": "copy"},
                "action": {"type": "hotkey", "chord": "ctrl+c"},
                "bg": "#1F2937",
                "mode": "tap",
            })
        );
    }
}

//! Preset library (Office and Stream) offered by the button editor.

use serde::{Deserialize, Serialize};

use crate::deck::{ActionDef, Face, StateDef, TargetOs};
use crate::protocol::ButtonMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PresetGroup {
    Office,
    Stream,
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

/// The presets that work on `os` (shortcuts for that OS; entries that would
/// do nothing there are left out).
pub fn presets(os: TargetOs) -> Vec<Preset> {
    let raw: Vec<RawPreset> = serde_json::from_str(include_str!("../assets/presets.json"))
        .expect("assets/presets.json is valid (checked by the tests)");
    raw.into_iter()
        .filter_map(|r| {
            let action = r.action(os)?;
            let bg = match r.group {
                PresetGroup::Office => OFFICE_BG,
                PresetGroup::Stream => STREAM_BG,
            };
            Some(Preset {
                face: Face::Builtin { name: r.face },
                id: r.id,
                name: r.name,
                group: r.group,
                action,
                bg: bg.to_owned(),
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
        ButtonDef, DeckConfig, ObsOp, PageConfig, SystemOp, current_os, default_deck,
    };
    use crate::icon_store::IconStore;
    use crate::protocol::ButtonMode;
    use std::collections::HashSet;

    const ALL_OS: [TargetOs; 3] = [TargetOs::Windows, TargetOs::MacOs, TargetOs::Linux];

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
            ActionDef::Obs { scene, source, .. } => {
                fill(scene);
                fill(source);
            }
            _ => {}
        }
        p
    }

    fn deck_with(p: &Preset) -> DeckConfig {
        let mut deck = default_deck(TargetOs::Windows);
        deck.pages = vec![PageConfig {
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
        deck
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
    fn only_play_sound_is_an_unfinished_template() {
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
            ActionDef::Launch { ref target, .. } if target == "calc.exe"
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
            };
            assert_eq!(p.bg, want, "{}", p.id);
        }
        assert_eq!(get(&list, "copy").group, PresetGroup::Office);
        assert_eq!(get(&list, "play-sound").group, PresetGroup::Stream);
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

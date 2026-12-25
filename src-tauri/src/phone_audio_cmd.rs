//! Tauri commands of the "Phone audio" section: who hears this computer, and how.

use std::sync::Arc;

use deckstudio_core::launcher::{Launcher, SystemLauncher};
use deckstudio_core::server::{LISTEN_PATH, TAB_PATH};
use deckstudio_core::speaker::{ListenerInfo, ListenerKind, SpeakerHub};
use serde::Serialize;
use tauri::State;

use crate::Agent;
use crate::browsers::{self, Browser, BrowserView};
use crate::pairing_cmd::{lan_urls, qr_svg, running};

#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ListenerView {
    Phone {
        id: u64,
        device_id: String,
        name: String,
        /// Percent.
        volume: u8,
    },
    Browser {
        id: u64,
        ip: String,
    },
}

/// A connected phone that is not playing.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdlePhone {
    pub device_id: String,
    pub name: String,
}

/// Carries the secret of the listening link, so there is no `Debug`.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserLink {
    /// One link per LAN address, the likeliest first; none without a network.
    pub urls: Vec<String>,
    /// QR code of the first link.
    pub qr_svg: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneAudioView {
    /// Whether the sound of this computer can be captured at all.
    pub supported: bool,
    /// Why the capture (or the settings file) does not work right now.
    pub error: Option<String>,
    pub listeners: Vec<ListenerView>,
    /// Connected phones that do not listen yet.
    pub idle_phones: Vec<IdlePhone>,
    /// `None` while listening in a browser is off.
    pub browser: Option<BrowserLink>,
    /// Phones hear one browser tab instead of the whole computer.
    pub tab_shared: bool,
}

fn hub(agent: &Agent) -> Result<&Arc<SpeakerHub>, String> {
    running(agent)?
        .speaker()
        .ok_or_else(|| "The phone speaker is not available.".to_owned())
}

fn listener_view(
    l: ListenerInfo,
    name: impl Fn(&str) -> Option<String>,
    volume: impl Fn(&str) -> u8,
) -> ListenerView {
    match l.kind {
        ListenerKind::Phone { device_id } => ListenerView::Phone {
            id: l.id,
            name: name(&device_id).unwrap_or_else(|| "Phone".to_owned()),
            volume: volume(&device_id),
            device_id,
        },
        ListenerKind::Browser { ip } => ListenerView::Browser { id: l.id, ip },
    }
}

fn idle_phones(
    connected: Vec<String>,
    listeners: &[ListenerView],
    name: impl Fn(&str) -> Option<String>,
) -> Vec<IdlePhone> {
    let listens = |id: &str| {
        listeners
            .iter()
            .any(|l| matches!(l, ListenerView::Phone { device_id, .. } if device_id == id))
    };
    connected
        .into_iter()
        .filter(|id| !listens(id))
        .map(|device_id| IdlePhone {
            name: name(&device_id).unwrap_or_else(|| "Phone".to_owned()),
            device_id,
        })
        .collect()
}

fn browser_link(addrs: &[std::net::Ipv4Addr], port: u16, key: &str) -> Result<BrowserLink, String> {
    let urls = lan_urls(addrs, port, &format!("{LISTEN_PATH}#k={key}"));
    let qr_svg = urls.first().map(|url| qr_svg(url)).transpose()?;
    Ok(BrowserLink { urls, qr_svg })
}

#[tauri::command]
pub fn phone_audio(agent: State<'_, Agent>) -> Result<PhoneAudioView, String> {
    let state = running(&agent)?;
    let hub = hub(&agent)?;
    let devices = state.devices().list();
    let name = |id: &str| {
        let device = devices.iter().find(|d| d.device_id == id)?;
        Some(device.name.clone())
    };
    let browser = hub
        .browser_key()
        .map(|key| browser_link(&crate::lan_ipv4_addresses(), agent.port, &key))
        .transpose()?;
    let listeners: Vec<_> = hub
        .listeners()
        .into_iter()
        .map(|l| listener_view(l, name, |id| hub.volume(id)))
        .collect();
    Ok(PhoneAudioView {
        supported: hub.supported(),
        error: hub.last_error().or_else(|| agent.speaker_error.clone()),
        idle_phones: idle_phones(state.connected_devices(), &listeners, name),
        listeners,
        browser,
        tab_shared: hub.tab_shared(),
    })
}

/// Turns the speaker of a connected phone on; it shows up as a listener once it plays.
#[tauri::command]
pub fn play_on_phone(agent: State<'_, Agent>, device_id: String) -> Result<(), String> {
    if running(&agent)?.start_speaker(&device_id) {
        Ok(())
    } else {
        Err("This phone is not connected. Open DeckStudio on it.".to_owned())
    }
}

#[tauri::command]
pub fn set_speaker_volume(
    agent: State<'_, Agent>,
    device_id: String,
    pct: u8,
) -> Result<(), String> {
    if running(&agent)?.devices().get(&device_id).is_none() {
        return Err("This phone is no longer paired.".to_owned());
    }
    hub(&agent)?
        .set_volume(&device_id, pct.min(100))
        .map_err(|e| e.to_string())
}

/// False when it had already left.
#[tauri::command]
pub fn disconnect_listener(agent: State<'_, Agent>, id: u64) -> Result<bool, String> {
    Ok(hub(&agent)?.disconnect(id))
}

#[tauri::command]
pub fn set_browser_listening(agent: State<'_, Agent>, on: bool) -> Result<(), String> {
    hub(&agent)?
        .set_browser_enabled(on)
        .map_err(|e| e.to_string())
}

/// Links given out before stop working.
#[tauri::command]
pub fn new_browser_link(agent: State<'_, Agent>) -> Result<(), String> {
    hub(&agent)?.new_browser_key().map_err(|e| e.to_string())
}

fn tab_url(port: u16, key: &str) -> String {
    // An address of this computer itself: browsers only share a tab with such a page (or HTTPS).
    format!("http://127.0.0.1:{port}{TAB_PATH}#k={key}")
}

/// The browsers on this computer that the page for picking a tab can open in.
#[tauri::command]
pub fn tab_browsers() -> Vec<BrowserView> {
    browsers::installed()
}

/// Opens the page where the user picks a tab, in `browser` or else the default one.
#[tauri::command]
pub fn open_tab_page(agent: State<'_, Agent>, browser: Option<Browser>) -> Result<(), String> {
    let url = tab_url(agent.port, hub(&agent)?.tab_key());
    if let Some(browser) = browser {
        return browsers::open(&SystemLauncher, browser, &url);
    }
    // Not the launcher's own text: it repeats the address with its secret.
    SystemLauncher
        .open_url(&url)
        .map_err(|_| "Cannot open the browser.".to_owned())
}

#[tauri::command]
pub fn stop_tab(agent: State<'_, Agent>) -> Result<(), String> {
    hub(&agent)?.stop_tab();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn links_carry_the_secret_behind_the_hash() {
        let addrs = ["192.168.1.9".parse().unwrap(), "10.0.0.5".parse().unwrap()];
        let link = browser_link(&addrs, 9001, "KEY").unwrap();
        assert_eq!(
            link.urls,
            [
                "http://192.168.1.9:9001/listen#k=KEY",
                "http://10.0.0.5:9001/listen#k=KEY"
            ]
        );
        assert_eq!(link.qr_svg.unwrap(), qr_svg(&link.urls[0]).unwrap());
        let none = browser_link(&[], 9001, "KEY").unwrap();
        assert!(none.urls.is_empty() && none.qr_svg.is_none());
        assert_eq!(tab_url(9001, "KEY"), "http://127.0.0.1:9001/tab#k=KEY");
    }

    #[test]
    fn listeners_are_named_and_camel_case() {
        let view = |kind| {
            let name = |id: &str| (id == "d1").then(|| "Pixel".to_owned());
            serde_json::to_value(listener_view(ListenerInfo { id: 7, kind }, name, |_| 40)).unwrap()
        };
        let phone = |id: &str| ListenerKind::Phone {
            device_id: id.to_owned(),
        };
        assert_eq!(
            view(phone("d1")),
            json!({"kind":"phone","id":7,"deviceId":"d1","name":"Pixel","volume":40})
        );
        assert_eq!(view(phone("gone"))["name"], "Phone");
        let ip = "192.168.1.5".to_owned();
        assert_eq!(
            view(ListenerKind::Browser { ip }),
            json!({"kind":"browser","id":7,"ip":"192.168.1.5"})
        );
    }

    #[test]
    fn only_silent_phones_can_be_turned_on() {
        let playing = ListenerView::Phone {
            id: 1,
            device_id: "a".to_owned(),
            name: String::new(),
            volume: 100,
        };
        let name = |id: &str| (id == "b").then(|| "Pixel".to_owned());
        let idle = idle_phones(vec!["a".to_owned(), "b".to_owned()], &[playing], name);
        assert_eq!(
            serde_json::to_value(idle).unwrap(),
            json!([{"deviceId":"b","name":"Pixel"}])
        );
    }
}

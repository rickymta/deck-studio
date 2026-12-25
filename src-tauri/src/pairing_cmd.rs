//! Tauri commands for pairing phones and managing paired devices.

use std::net::{IpAddr, Ipv4Addr};
use std::time::Instant;

use deckstudio_core::netfilter::is_lan_peer;
use deckstudio_core::pairing::pairing_uri;
use deckstudio_core::server::{APP_PATH, AgentEvent};
use qrcode::QrCode;
use qrcode::render::svg;
use serde::Serialize;
use serde_json::{Value, json};
use tauri::State;

use crate::Agent;

const NO_LAN_ADDRESS: &str =
    "No LAN address found. Connect this computer to Wi-Fi or Ethernet and try again.";
const NOT_RUNNING: &str = "The DeckStudio agent is not running.";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingView {
    pub uri: String,
    pub qr_svg: String,
    pub host: String,
    pub port: u16,
    pub expires_in_ms: u64,
}

/// The `uri` and `qr_svg` carry the one-time pairing secret, so they stay out of `Debug`.
impl std::fmt::Debug for PairingView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairingView")
            .field("uri", &"<redacted>")
            .field("qr_svg", &"<redacted>")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("expires_in_ms", &self.expires_in_ms)
            .finish()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    pub device_id: String,
    pub name: String,
    pub paired_at: u64,
    pub last_seen: Option<u64>,
    pub connected: bool,
}

/// Picks the address to put in the QR code: a non-loopback LAN address,
/// preferring 192.168/16, then 10/8, then 172.16/12, then 100.64/10.
pub fn pick_pairing_host(addrs: &[Ipv4Addr]) -> Option<Ipv4Addr> {
    fn rank(ip: &Ipv4Addr) -> u8 {
        let [a, b, ..] = ip.octets();
        match (a, b) {
            (192, 168) => 0,
            (10, _) => 1,
            (172, 16..=31) => 2,
            (100, 64..=127) => 3,
            _ => 4, // link-local
        }
    }
    addrs
        .iter()
        .filter(|ip| !ip.is_loopback() && is_lan_peer(IpAddr::V4(**ip)))
        .min_by_key(|ip| rank(ip))
        .copied()
}

/// Renders `data` as an SVG QR code: black on white, with a quiet zone, at least 240 px.
pub fn qr_svg(data: &str) -> Result<String, String> {
    let code =
        QrCode::new(data.as_bytes()).map_err(|e| format!("Cannot build the QR code: {e}"))?;
    Ok(code
        .render::<svg::Color>()
        .min_dimensions(240, 240)
        .quiet_zone(true)
        .dark_color(svg::Color("#000000"))
        .light_color(svg::Color("#ffffff"))
        .build())
}

/// Where phones download the Android app from this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppDownload {
    /// One link per LAN address, the likeliest first.
    pub urls: Vec<String>,
    /// QR code of the first link.
    pub qr_svg: String,
}

/// `path` on this computer at every LAN address, the likeliest first.
pub fn lan_urls(addrs: &[Ipv4Addr], port: u16, path: &str) -> Vec<String> {
    let Some(best) = pick_pairing_host(addrs) else {
        return Vec::new();
    };
    // Link-local addresses belong to adapters without a network, so they are no alternative.
    let others = addrs.iter().filter(|ip| {
        **ip != best && !ip.is_loopback() && !ip.is_link_local() && is_lan_peer(IpAddr::V4(**ip))
    });
    std::iter::once(&best)
        .chain(others)
        .map(|ip| format!("http://{ip}:{port}{path}"))
        .collect()
}

/// The links for `addrs`, or `None` when there is no LAN address.
pub fn app_download_view(addrs: &[Ipv4Addr], port: u16) -> Result<Option<AppDownload>, String> {
    let urls = lan_urls(addrs, port, APP_PATH);
    if urls.is_empty() {
        return Ok(None);
    }
    Ok(Some(AppDownload {
        qr_svg: qr_svg(&urls[0])?,
        urls,
    }))
}

/// The payload of the `devices-changed` UI event.
///
/// `None` for events the device list does not care about (battery reports).
pub fn event_payload(event: &AgentEvent) -> Option<Value> {
    let (kind, id) = match event {
        AgentEvent::Paired(id) => ("paired", id),
        AgentEvent::Connected(id) => ("connected", id),
        AgentEvent::Disconnected(id) => ("disconnected", id),
        AgentEvent::Revoked(id) => ("revoked", id),
        AgentEvent::Battery { .. } => return None,
    };
    Some(json!({ "kind": kind, "deviceId": id }))
}

pub(crate) fn running(agent: &Agent) -> Result<&deckstudio_core::server::AgentState, String> {
    agent.state.as_ref().ok_or_else(|| {
        agent
            .error
            .clone()
            .unwrap_or_else(|| NOT_RUNNING.to_owned())
    })
}

/// `None` when this build carries no phone app or the computer has no LAN address.
#[tauri::command]
pub fn app_download(agent: State<'_, Agent>) -> Result<Option<AppDownload>, String> {
    if !running(&agent)?.has_apk() {
        return Ok(None);
    }
    app_download_view(&crate::lan_ipv4_addresses(), agent.port)
}

#[tauri::command]
pub fn start_pairing(agent: State<'_, Agent>) -> Result<PairingView, String> {
    let state = running(&agent)?;
    let addrs: Vec<Ipv4Addr> = crate::lan_ipv4_addresses();
    let host = pick_pairing_host(&addrs).ok_or_else(|| NO_LAN_ADDRESS.to_owned())?;
    let now = Instant::now();
    let secret = state.pairing().start(now);
    let host = host.to_string();
    let uri = pairing_uri(&host, agent.port, &secret, &state.devices().agent_id());
    let expires_in_ms = state.pairing().expires_at(now).map_or(0, |at| {
        u64::try_from(at.saturating_duration_since(now).as_millis()).unwrap_or(0)
    });
    Ok(PairingView {
        qr_svg: qr_svg(&uri)?,
        uri,
        host,
        port: agent.port,
        expires_in_ms,
    })
}

#[tauri::command]
pub fn cancel_pairing(agent: State<'_, Agent>) {
    if let Some(state) = agent.state.as_ref() {
        state.pairing().cancel();
    }
}

#[tauri::command]
pub fn list_devices(agent: State<'_, Agent>) -> Vec<DeviceView> {
    let Some(state) = agent.state.as_ref() else {
        return Vec::new();
    };
    let connected = state.connected_devices();
    state
        .devices()
        .list()
        .into_iter()
        .map(|d| DeviceView {
            connected: connected.contains(&d.device_id),
            device_id: d.device_id,
            name: d.name,
            paired_at: d.paired_at,
            last_seen: d.last_seen,
        })
        .collect()
}

#[tauri::command]
pub fn revoke_device(agent: State<'_, Agent>, device_id: String) -> Result<bool, String> {
    running(&agent)?
        .revoke_device(&device_id)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> Ipv4Addr {
        s.parse().unwrap()
    }

    #[test]
    fn pairing_view_debug_hides_the_secret() {
        let view = PairingView {
            uri: "deckstudio://pair?secret=SECRETVALUE".into(),
            qr_svg: "<svg>SECRETVALUE</svg>".into(),
            host: "192.168.1.9".into(),
            port: 8787,
            expires_in_ms: 1,
        };
        let text = format!("{view:?}");
        assert!(!text.contains("SECRETVALUE"), "{text}");
        assert!(text.contains("redacted") && text.contains("192.168.1.9"));
    }

    #[test]
    fn pick_prefers_192_168() {
        let addrs = [
            ip("10.0.0.5"),
            ip("172.20.1.1"),
            ip("192.168.1.9"),
            ip("100.64.0.2"),
        ];
        assert_eq!(pick_pairing_host(&addrs), Some(ip("192.168.1.9")));
        assert_eq!(pick_pairing_host(&addrs[..2]), Some(ip("10.0.0.5")));
        assert_eq!(
            pick_pairing_host(&[ip("100.64.0.2"), ip("172.20.1.1")]),
            Some(ip("172.20.1.1"))
        );
        assert_eq!(
            pick_pairing_host(&[ip("100.64.0.2")]),
            Some(ip("100.64.0.2"))
        );
    }

    #[test]
    fn pick_skips_loopback_and_public() {
        let addrs = [ip("127.0.0.1"), ip("8.8.8.8"), ip("203.0.113.7")];
        assert_eq!(pick_pairing_host(&addrs), None);
    }

    #[test]
    fn pick_none_when_empty() {
        assert_eq!(pick_pairing_host(&[]), None);
    }

    #[test]
    fn app_links_use_every_lan_address_and_the_port_in_use() {
        let addrs = [
            ip("127.0.0.1"),
            ip("169.254.21.224"),
            ip("10.0.0.5"),
            ip("8.8.8.8"),
            ip("192.168.1.9"),
        ];
        let view = app_download_view(&addrs, 9001).unwrap().unwrap();
        assert_eq!(
            view.urls,
            ["http://192.168.1.9:9001/app", "http://10.0.0.5:9001/app"]
        );
        assert_eq!(view.qr_svg, qr_svg("http://192.168.1.9:9001/app").unwrap());
        assert_eq!(app_download_view(&addrs[..1], 9001), Ok(None));
    }

    #[test]
    fn qr_svg_is_svg() {
        let svg = qr_svg("deckstudio://pair?host=192.168.1.9&port=8787").unwrap();
        assert!(svg.starts_with("<svg") || svg.starts_with("<?xml"), "{svg}");
        assert!(svg.contains("#ffffff") && svg.contains("#000000"));
    }

    #[test]
    fn event_payload_is_camel_case_object() {
        let v = event_payload(&AgentEvent::Paired("d1".into()));
        assert_eq!(v, Some(json!({"kind": "paired", "deviceId": "d1"})));
    }

    #[test]
    fn battery_event_has_no_devices_changed_payload() {
        let e = AgentEvent::Battery {
            device_id: "d1".into(),
            pct: 18,
            charging: false,
        };
        assert_eq!(event_payload(&e), None);
    }
}

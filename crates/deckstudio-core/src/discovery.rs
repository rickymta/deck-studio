//! mDNS advertisement: lets phones find the agent on the LAN even when its IP changes.
//!
//! The service is `_deckstudio._tcp.local.` with TXT `id=<agentId>` and `v=2`.

use mdns_sd::{ServiceDaemon, ServiceInfo};

/// DNS-SD service type the agent registers under.
pub const SERVICE_TYPE: &str = "_deckstudio._tcp.local.";

const FALLBACK_INSTANCE: &str = "DeckStudio";
const MAX_LABEL_BYTES: usize = 63;

#[derive(Debug, thiserror::Error)]
pub enum DiscoveryError {
    #[error("mDNS error: {0}")]
    Mdns(#[from] mdns_sd::Error),
}

/// TXT records: `id` is the agent id, `v` the protocol version.
pub fn txt_properties(agent_id: &str) -> Vec<(String, String)> {
    vec![
        ("id".to_string(), agent_id.to_string()),
        (
            "v".to_string(),
            crate::protocol::PROTOCOL_VERSION.to_string(),
        ),
    ]
}

/// A DNS-label-safe instance name: chars outside `[A-Za-z0-9-]` become `-`,
/// at most 63 bytes, and an empty result falls back to `DeckStudio`.
pub fn instance_name(agent_name: &str) -> String {
    let mut name: String = agent_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    // Every char is ASCII now, so byte truncation is on a char boundary.
    name.truncate(MAX_LABEL_BYTES);
    if name.is_empty() {
        FALLBACK_INSTANCE.to_string()
    } else {
        name
    }
}

/// Keeps the service registered while alive; unregisters and stops the daemon on drop.
pub struct Advertiser {
    daemon: ServiceDaemon,
    fullname: String,
}

impl Drop for Advertiser {
    fn drop(&mut self) {
        if let Err(e) = self.daemon.unregister(&self.fullname) {
            tracing::debug!("mDNS unregister failed: {e}");
        }
        if let Err(e) = self.daemon.shutdown() {
            tracing::debug!("mDNS shutdown failed: {e}");
        }
    }
}

/// Advertise this agent on the LAN. Keep the returned [`Advertiser`] alive.
pub fn advertise(
    agent_id: &str,
    agent_name: &str,
    port: u16,
) -> Result<Advertiser, DiscoveryError> {
    let instance = instance_name(agent_name);
    let host = format!("{instance}.local.");
    let props = txt_properties(agent_id);
    let info =
        ServiceInfo::new(SERVICE_TYPE, &instance, &host, "", port, &props[..])?.enable_addr_auto();
    let fullname = info.get_fullname().to_string();
    let daemon = ServiceDaemon::new()?;
    if let Err(e) = daemon.register(info) {
        let _ = daemon.shutdown();
        return Err(e.into());
    }
    Ok(Advertiser { daemon, fullname })
}

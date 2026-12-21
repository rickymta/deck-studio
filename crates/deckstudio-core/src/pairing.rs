//! One-time pairing session: a 120 s, single-use secret shown as a QR code.

use std::fmt::Write as _;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::crypto::{Key32, Nonce16, Secret, b64e, derive_token, random_bytes, verify_pair_proof};

/// How long a pairing secret stays valid.
pub const PAIRING_TTL: Duration = Duration::from_secs(120);

#[derive(thiserror::Error, Debug, PartialEq, Eq)]
pub enum PairError {
    #[error("no pairing session is active")]
    NotActive,
    #[error("pairing session expired")]
    Expired,
    #[error("invalid pairing proof")]
    BadProof,
}

/// Holds at most one pending pairing secret. Safe to share across threads.
#[derive(Default)]
pub struct PairingManager {
    state: Mutex<Option<(Secret, Instant)>>,
}

impl PairingManager {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<(Secret, Instant)>> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Starts a new session, discarding any previous secret.
    pub fn start(&self, now: Instant) -> Secret {
        let secret = random_bytes::<32>();
        *self.lock() = Some((secret, now));
        secret
    }

    pub fn cancel(&self) {
        *self.lock() = None;
    }

    /// Expiry of the pending secret; `None` if there is none or it has expired.
    pub fn expires_at(&self, now: Instant) -> Option<Instant> {
        let (_, created) = (*self.lock())?;
        let expiry = created + PAIRING_TTL;
        (now <= expiry).then_some(expiry)
    }

    /// Verifies `proof` and, on success, consumes the secret and returns the device token.
    /// A wrong proof leaves the secret in place; an expired secret is cleared.
    pub fn complete(
        &self,
        device_id: &str,
        nonce: &Nonce16,
        proof: &[u8],
        now: Instant,
    ) -> Result<Key32, PairError> {
        let mut guard = self.lock();
        let Some((secret, created)) = *guard else {
            return Err(PairError::NotActive);
        };
        if now > created + PAIRING_TTL {
            *guard = None;
            return Err(PairError::Expired);
        }
        if !verify_pair_proof(&secret, device_id, nonce, proof) {
            return Err(PairError::BadProof);
        }
        *guard = None;
        Ok(derive_token(&secret, device_id))
    }
}

/// Percent-encodes everything outside the RFC 3986 unreserved set.
fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Builds `deckstudio://pair?host=..&port=..&secret=..&fp=..`; IPv6 hosts are bracketed.
pub fn pairing_uri(host: &str, port: u16, secret: &Secret, agent_id: &str) -> String {
    let host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_owned()
    };
    format!(
        "deckstudio://pair?host={}&port={port}&secret={}&fp={}",
        percent_encode(&host),
        percent_encode(&b64e(secret)),
        percent_encode(agent_id),
    )
}

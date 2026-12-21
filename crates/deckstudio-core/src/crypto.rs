//! Session cryptography for protocol v2 (pure, stateless except `FrameCipher`).
//!
//! All byte strings on the wire are base64url without padding. The formulas
//! here must match the Kotlin side byte for byte; both check
//! `protocol/fixtures/crypto.vectors.json`.

use aes_gcm::aead::consts::U12;
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::Sha256;

pub const SECRET_LEN: usize = 32;
pub const NONCE_LEN: usize = 16;
pub const KEY_LEN: usize = 32;

pub type Secret = [u8; 32];
pub type Nonce16 = [u8; 16];
pub type Key32 = [u8; 32];

/// Additional authenticated data of every encrypted frame.
const FRAME_AAD: &[u8] = b"deckstudio/v2";

type HmacSha256 = Hmac<Sha256>;

#[derive(thiserror::Error, Debug, PartialEq, Eq)]
pub enum CryptoError {
    #[error("frame could not be decrypted")]
    Decrypt,
    #[error("frame could not be encrypted")]
    Encrypt,
    #[error("frame counter exhausted")]
    CounterExhausted,
}

fn mac_new(key: &[u8]) -> HmacSha256 {
    <HmacSha256 as hmac::KeyInit>::new_from_slice(key).expect("HMAC accepts any key length")
}

/// `HMAC-SHA256(secret, utf8(device_id) ‖ nonce)`.
pub fn pair_proof(secret: &Secret, device_id: &str, nonce: &Nonce16) -> [u8; 32] {
    let mut mac = mac_new(secret);
    mac.update(device_id.as_bytes());
    mac.update(nonce);
    mac.finalize().into_bytes().into()
}

/// Constant-time check of a pairing proof; wrong length is `false`.
pub fn verify_pair_proof(secret: &Secret, device_id: &str, nonce: &Nonce16, proof: &[u8]) -> bool {
    let mut mac = mac_new(secret);
    mac.update(device_id.as_bytes());
    mac.update(nonce);
    mac.verify_slice(proof).is_ok()
}

fn hkdf32(ikm: &[u8], salt: &[u8], info: &[u8]) -> Key32 {
    let hk = Hkdf::<Sha256>::new(Some(salt), ikm);
    let mut out = [0u8; 32];
    hk.expand(info, &mut out)
        .expect("32 bytes is a valid HKDF-SHA256 length");
    out
}

/// `HKDF-SHA256(ikm = secret, salt = empty, info = "deckstudio/v2/token/" + device_id)`.
pub fn derive_token(secret: &Secret, device_id: &str) -> Key32 {
    let info = format!("deckstudio/v2/token/{device_id}");
    hkdf32(secret, &[], info.as_bytes())
}

/// `HMAC-SHA256(token, nonce_c ‖ nonce_s)`.
pub fn auth_mac(token: &Key32, nonce_c: &Nonce16, nonce_s: &Nonce16) -> [u8; 32] {
    let mut mac = mac_new(token);
    mac.update(nonce_c);
    mac.update(nonce_s);
    mac.finalize().into_bytes().into()
}

/// Constant-time check of the auth MAC; wrong length is `false`.
pub fn verify_auth_mac(token: &Key32, nonce_c: &Nonce16, nonce_s: &Nonce16, mac: &[u8]) -> bool {
    let mut m = mac_new(token);
    m.update(nonce_c);
    m.update(nonce_s);
    m.verify_slice(mac).is_ok()
}

pub struct SessionKeys {
    pub c2s: Key32,
    pub s2c: Key32,
}

/// Directional keys: `HKDF(ikm = token, salt = nonce_c ‖ nonce_s, info = "deckstudio/v2/c2s" | "…/s2c")`.
pub fn session_keys(token: &Key32, nonce_c: &Nonce16, nonce_s: &Nonce16) -> SessionKeys {
    let mut salt = [0u8; 32];
    salt[..16].copy_from_slice(nonce_c);
    salt[16..].copy_from_slice(nonce_s);
    SessionKeys {
        c2s: hkdf32(token, &salt, b"deckstudio/v2/c2s"),
        s2c: hkdf32(token, &salt, b"deckstudio/v2/s2c"),
    }
}

/// One direction of the encrypted channel: AES-256-GCM with an implicit,
/// strictly increasing counter used as the nonce (`0x00000000 ‖ counter u64 BE`).
pub struct FrameCipher {
    cipher: Aes256Gcm,
    counter: u64,
}

impl FrameCipher {
    pub fn new(key: Key32) -> Self {
        Self {
            cipher: Aes256Gcm::new(&key.into()),
            counter: 0,
        }
    }

    fn nonce(&self) -> Nonce<U12> {
        let mut n = [0u8; 12];
        n[4..].copy_from_slice(&self.counter.to_be_bytes());
        n.into()
    }

    /// Encrypts one frame (`ciphertext ‖ tag`); advances the counter on success.
    pub fn seal(&mut self, plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let next = self
            .counter
            .checked_add(1)
            .ok_or(CryptoError::CounterExhausted)?;
        let out = self
            .cipher
            .encrypt(
                &self.nonce(),
                Payload {
                    msg: plaintext,
                    aad: FRAME_AAD,
                },
            )
            .map_err(|_| CryptoError::Encrypt)?;
        self.counter = next;
        Ok(out)
    }

    /// Decrypts the next expected frame; advances the counter only on success.
    pub fn open(&mut self, frame: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let next = self
            .counter
            .checked_add(1)
            .ok_or(CryptoError::CounterExhausted)?;
        let out = self
            .cipher
            .decrypt(
                &self.nonce(),
                Payload {
                    msg: frame,
                    aad: FRAME_AAD,
                },
            )
            .map_err(|_| CryptoError::Decrypt)?;
        self.counter = next;
        Ok(out)
    }

    pub fn counter(&self) -> u64 {
        self.counter
    }
}

/// `N` bytes from the OS random number generator.
pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    getrandom_fill(&mut out);
    out
}

fn getrandom_fill(buf: &mut [u8]) {
    use rand::TryRng;
    rand::rngs::SysRng
        .try_fill_bytes(buf)
        .expect("OS random number generator unavailable");
}

/// base64url, no padding (RFC 4648 §5).
pub fn b64e(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn b64d(s: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(s).ok()
}

pub fn b64d_array<const N: usize>(s: &str) -> Option<[u8; N]> {
    b64d(s)?.try_into().ok()
}

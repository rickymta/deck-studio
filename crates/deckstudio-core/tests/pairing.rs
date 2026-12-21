use std::time::{Duration, Instant};

use deckstudio_core::crypto::{b64e, derive_token, pair_proof, random_bytes};
use deckstudio_core::pairing::{PAIRING_TTL, PairError, PairingManager, pairing_uri};

#[test]
fn complete_with_valid_proof_returns_token_and_consumes() {
    let m = PairingManager::new();
    let t0 = Instant::now();
    let secret = m.start(t0);
    let nonce = random_bytes::<16>();
    let proof = pair_proof(&secret, "dev1", &nonce);
    assert!(m.complete("dev1", &nonce, &proof, t0).is_ok());
    assert_eq!(
        m.complete("dev1", &nonce, &proof, t0),
        Err(PairError::NotActive)
    );
    assert_eq!(m.expires_at(t0), None);
}

#[test]
fn second_pair_with_same_secret_fails() {
    let m = PairingManager::new();
    let t0 = Instant::now();
    let secret = m.start(t0);
    let nonce = random_bytes::<16>();
    let p1 = pair_proof(&secret, "dev1", &nonce);
    assert!(m.complete("dev1", &nonce, &p1, t0).is_ok());
    let p2 = pair_proof(&secret, "dev2", &nonce);
    assert_eq!(
        m.complete("dev2", &nonce, &p2, t0),
        Err(PairError::NotActive)
    );
}

#[test]
fn wrong_proof_does_not_consume() {
    let m = PairingManager::new();
    let t0 = Instant::now();
    let secret = m.start(t0);
    let nonce = random_bytes::<16>();
    assert_eq!(
        m.complete("dev1", &nonce, &[0u8; 32], t0),
        Err(PairError::BadProof)
    );
    let proof = pair_proof(&secret, "dev1", &nonce);
    assert!(m.complete("dev1", &nonce, &proof, t0).is_ok());
}

#[test]
fn expired_after_ttl() {
    let m = PairingManager::new();
    let t0 = Instant::now();
    let secret = m.start(t0);
    let nonce = random_bytes::<16>();
    let proof = pair_proof(&secret, "dev1", &nonce);
    assert_eq!(PAIRING_TTL, Duration::from_secs(120));
    assert_eq!(m.expires_at(t0), Some(t0 + PAIRING_TTL));
    let late = t0 + PAIRING_TTL + Duration::from_millis(1);
    assert_eq!(m.expires_at(late), None);
    assert_eq!(
        m.complete("dev1", &nonce, &proof, late),
        Err(PairError::Expired)
    );
    // reported once, NotActive afterwards
    assert_eq!(
        m.complete("dev1", &nonce, &proof, late),
        Err(PairError::NotActive)
    );
}

#[test]
fn exactly_at_ttl_is_still_valid() {
    let m = PairingManager::new();
    let t0 = Instant::now();
    let secret = m.start(t0);
    let nonce = random_bytes::<16>();
    let proof = pair_proof(&secret, "dev1", &nonce);
    assert!(m.complete("dev1", &nonce, &proof, t0 + PAIRING_TTL).is_ok());
}

#[test]
fn start_replaces_previous_secret() {
    let m = PairingManager::new();
    let t0 = Instant::now();
    let old = m.start(t0);
    let new = m.start(t0);
    assert_ne!(old, new);
    let nonce = random_bytes::<16>();
    let old_proof = pair_proof(&old, "dev1", &nonce);
    assert_eq!(
        m.complete("dev1", &nonce, &old_proof, t0),
        Err(PairError::BadProof)
    );
    let new_proof = pair_proof(&new, "dev1", &nonce);
    assert!(m.complete("dev1", &nonce, &new_proof, t0).is_ok());
}

#[test]
fn cancel_clears_secret() {
    let m = PairingManager::new();
    let t0 = Instant::now();
    let secret = m.start(t0);
    m.cancel();
    let nonce = random_bytes::<16>();
    let proof = pair_proof(&secret, "dev1", &nonce);
    assert_eq!(
        m.complete("dev1", &nonce, &proof, t0),
        Err(PairError::NotActive)
    );
}

#[test]
fn token_equals_derive_token() {
    let m = PairingManager::new();
    let t0 = Instant::now();
    let secret = m.start(t0);
    let nonce = random_bytes::<16>();
    let proof = pair_proof(&secret, "dev1", &nonce);
    let token = m.complete("dev1", &nonce, &proof, t0).unwrap();
    assert_eq!(token, derive_token(&secret, "dev1"));
}

#[test]
fn pairing_uri_format_ipv4_and_ipv6() {
    let secret = [7u8; 32];
    let b = b64e(&secret);
    assert_eq!(
        pairing_uri("192.168.1.5", 8787, &secret, "AGENTID"),
        format!("deckstudio://pair?host=192.168.1.5&port=8787&secret={b}&fp=AGENTID")
    );
    assert_eq!(
        pairing_uri("fd00::1", 8787, &secret, "AGENTID"),
        format!("deckstudio://pair?host=%5Bfd00%3A%3A1%5D&port=8787&secret={b}&fp=AGENTID")
    );
}

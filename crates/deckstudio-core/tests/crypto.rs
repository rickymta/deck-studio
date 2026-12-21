use deckstudio_core::crypto::*;
use hkdf::Hkdf;
use serde_json::{Value, json};
use sha2::Sha256;

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn range<const N: usize>(start: u8) -> [u8; N] {
    std::array::from_fn(|i| start + i as u8)
}

#[test]
fn hkdf_matches_rfc5869_case1() {
    let ikm = [0x0bu8; 22];
    let salt: Vec<u8> = (0x00..=0x0c).collect();
    let info: Vec<u8> = (0xf0..=0xf9).collect();
    let hk = Hkdf::<Sha256>::new(Some(&salt), &ikm);
    let mut okm = [0u8; 42];
    hk.expand(&info, &mut okm).unwrap();
    assert_eq!(
        okm.to_vec(),
        hex("3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865")
    );
}

#[test]
fn seal_open_roundtrip_and_counter_advances() {
    let key = [7u8; 32];
    let mut tx = FrameCipher::new(key);
    let mut rx = FrameCipher::new(key);
    let msgs: [&[u8]; 3] = [b"one", b"two", b""];
    for m in msgs {
        let frame = tx.seal(m).unwrap();
        assert_eq!(frame.len(), m.len() + 16);
        assert_eq!(rx.open(&frame).unwrap(), m);
    }
    assert_eq!(tx.counter(), 3);
    assert_eq!(rx.counter(), 3);
}

#[test]
fn open_rejects_replayed_frame() {
    let key = [7u8; 32];
    let mut tx = FrameCipher::new(key);
    let mut rx = FrameCipher::new(key);
    let f0 = tx.seal(b"a").unwrap();
    rx.open(&f0).unwrap();
    assert_eq!(rx.open(&f0), Err(CryptoError::Decrypt));
    assert_eq!(rx.counter(), 1);
}

#[test]
fn open_rejects_out_of_order_frame() {
    let key = [7u8; 32];
    let mut tx = FrameCipher::new(key);
    let mut rx = FrameCipher::new(key);
    let _f0 = tx.seal(b"a").unwrap();
    let f1 = tx.seal(b"b").unwrap();
    assert_eq!(rx.open(&f1), Err(CryptoError::Decrypt));
}

#[test]
fn open_rejects_tampered_frame() {
    let key = [7u8; 32];
    let mut tx = FrameCipher::new(key);
    let mut rx = FrameCipher::new(key);
    let mut f = tx.seal(b"hello").unwrap();
    f[0] ^= 1;
    assert_eq!(rx.open(&f), Err(CryptoError::Decrypt));
    assert_eq!(rx.open(&[1, 2, 3]), Err(CryptoError::Decrypt));
}

#[test]
fn c2s_and_s2c_keys_differ() {
    let k = session_keys(&[1; 32], &[2; 16], &[3; 16]);
    assert_ne!(k.c2s, k.s2c);
}

#[test]
fn verify_rejects_wrong_proof_and_wrong_length() {
    let secret = [1u8; 32];
    let nonce = [2u8; 16];
    let proof = pair_proof(&secret, "dev", &nonce);
    assert!(verify_pair_proof(&secret, "dev", &nonce, &proof));
    let mut bad = proof;
    bad[31] ^= 1;
    assert!(!verify_pair_proof(&secret, "dev", &nonce, &bad));
    assert!(!verify_pair_proof(&secret, "dev", &nonce, &proof[..31]));
    assert!(!verify_pair_proof(&secret, "dev", &nonce, &[]));
    assert!(!verify_pair_proof(&secret, "other", &nonce, &proof));

    let token = derive_token(&secret, "dev");
    let mac = auth_mac(&token, &[3; 16], &[4; 16]);
    assert!(verify_auth_mac(&token, &[3; 16], &[4; 16], &mac));
    assert!(!verify_auth_mac(&token, &[3; 16], &[4; 16], &mac[..31]));
    assert!(!verify_auth_mac(&token, &[4; 16], &[3; 16], &mac));
}

#[test]
fn b64_is_url_safe_without_padding() {
    assert_eq!(b64e(&[0xfb, 0xff]), "-_8");
    assert_eq!(b64d("-_8"), Some(vec![0xfb, 0xff]));
    assert_eq!(b64d("-_8="), None);
    assert_eq!(b64d_array::<2>("-_8"), Some([0xfb, 0xff]));
    assert_eq!(b64d_array::<3>("-_8"), None);
    assert_eq!(random_bytes::<16>().len(), 16);
}

const DEVICE_ID: &str = "android-test-device";

/// Computes the whole vector document from the fixed inputs.
fn compute_vectors() -> Value {
    let secret: Secret = range(0x01);
    let pair_nonce: Nonce16 = range(0xa0);
    let nonce_c: Nonce16 = range(0xb0);
    let nonce_s: Nonce16 = range(0xc0);
    let token = derive_token(&secret, DEVICE_ID);
    let keys = session_keys(&token, &nonce_c, &nonce_s);
    let mut c2s = FrameCipher::new(keys.c2s);
    let mut s2c = FrameCipher::new(keys.s2c);
    let frame = |dir: &str, c: &mut FrameCipher, counter: u64, plaintext: &str| {
        json!({
            "dir": dir,
            "counter": counter,
            "plaintext": plaintext,
            "frame": b64e(&c.seal(plaintext.as_bytes()).unwrap()),
        })
    };
    let frames = vec![
        frame("c2s", &mut c2s, 0, r#"{"type":"ping","t":1}"#),
        frame("c2s", &mut c2s, 1, r#"{"type":"press","buttonId":"copy"}"#),
        frame("s2c", &mut s2c, 0, r#"{"type":"pong","t":1}"#),
    ];
    json!({
        "inputs": {
            "secret": b64e(&secret),
            "deviceId": DEVICE_ID,
            "pairNonce": b64e(&pair_nonce),
            "nonceC": b64e(&nonce_c),
            "nonceS": b64e(&nonce_s),
        },
        "outputs": {
            "proof": b64e(&pair_proof(&secret, DEVICE_ID, &pair_nonce)),
            "token": b64e(&token),
            "mac": b64e(&auth_mac(&token, &nonce_c, &nonce_s)),
            "c2sKey": b64e(&keys.c2s),
            "s2cKey": b64e(&keys.s2c),
        },
        "frames": frames,
    })
}

#[test]
#[ignore = "run with --ignored --nocapture to regenerate protocol/fixtures/crypto.vectors.json"]
fn print_vectors() {
    println!(
        "{}",
        serde_json::to_string_pretty(&compute_vectors()).unwrap()
    );
}

#[test]
fn shared_vectors_match() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../protocol/fixtures/crypto.vectors.json"
    );
    let file: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(file, compute_vectors());

    // Also decrypt the stored frames independently, using only the file's keys.
    let key = |k: &str| b64d_array::<32>(file["outputs"][k].as_str().unwrap()).unwrap();
    let mut c2s = FrameCipher::new(key("c2sKey"));
    let mut s2c = FrameCipher::new(key("s2cKey"));
    for f in file["frames"].as_array().unwrap() {
        let cipher = if f["dir"] == "c2s" {
            &mut c2s
        } else {
            &mut s2c
        };
        assert_eq!(cipher.counter(), f["counter"].as_u64().unwrap());
        let plain = cipher
            .open(&b64d(f["frame"].as_str().unwrap()).unwrap())
            .unwrap();
        assert_eq!(plain, f["plaintext"].as_str().unwrap().as_bytes());
    }
}

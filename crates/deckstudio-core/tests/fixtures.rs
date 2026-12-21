use std::fs;
use std::path::Path;

use deckstudio_core::protocol::{ClientMessage, ServerMessage};
use serde_json::Value;

#[test]
fn every_fixture_round_trips() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../protocol/fixtures");
    let mut seen = 0;
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name == "crypto.vectors.json" {
            continue; // cross-language crypto vectors, checked in tests/crypto.rs
        }
        let original: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let again = if name.starts_with("client.") {
            serde_json::to_value(serde_json::from_value::<ClientMessage>(original.clone()).unwrap())
        } else if name.starts_with("server.") {
            serde_json::to_value(serde_json::from_value::<ServerMessage>(original.clone()).unwrap())
        } else {
            panic!("{name}: fixture must start with client. or server.")
        }
        .unwrap();
        assert_eq!(again, original, "{name}");
        seen += 1;
    }
    assert_eq!(seen, 12);
}

#[test]
fn error_codes_serialize_camel_case() {
    use deckstudio_core::protocol::ErrorCode;
    for (code, s) in [
        (ErrorCode::PairingFailed, "pairingFailed"),
        (ErrorCode::UnknownDevice, "unknownDevice"),
        (ErrorCode::AuthFailed, "authFailed"),
        (ErrorCode::UnsupportedProtocol, "unsupportedProtocol"),
        (ErrorCode::HelloRequired, "helloRequired"),
    ] {
        assert_eq!(serde_json::to_value(code).unwrap(), s);
    }
}

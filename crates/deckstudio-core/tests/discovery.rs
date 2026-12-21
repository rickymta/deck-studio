use std::time::{Duration, Instant};

use deckstudio_core::discovery::{SERVICE_TYPE, advertise, instance_name, txt_properties};
use mdns_sd::{ServiceDaemon, ServiceEvent};

#[test]
fn txt_has_id_and_version() {
    assert_eq!(SERVICE_TYPE, "_deckstudio._tcp.local.");
    assert_eq!(
        txt_properties("abc_DEF-123"),
        vec![
            ("id".to_string(), "abc_DEF-123".to_string()),
            ("v".to_string(), "2".to_string()),
        ]
    );
}

#[test]
fn instance_name_sanitizes_and_truncates() {
    assert_eq!(instance_name("Quan's Mac.local"), "Quan-s-Mac-local");
    assert_eq!(instance_name("Máy"), "M-y");
    assert_eq!(instance_name(""), "DeckStudio");
    assert_eq!(instance_name("   "), "---");
    let long = "a".repeat(100);
    assert_eq!(instance_name(&long).len(), 63);
    // Multibyte chars become single '-' each, so the result stays ASCII and <= 63 bytes.
    let multi = "é".repeat(100);
    let out = instance_name(&multi);
    assert!(out.len() <= 63 && out.is_ascii());
}

#[test]
#[ignore = "needs multicast"]
fn advertise_is_browsable_locally() {
    let id = "test-agent-id-0123456789";
    let _adv = advertise(id, "DeckStudio Test", 18787).expect("advertise");

    let browser = ServiceDaemon::new().expect("browser daemon");
    let rx = browser.browse(SERVICE_TYPE).expect("browse");
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut found = false;
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(ServiceEvent::ServiceResolved(info)) => {
                if info.get_property_val_str("id") == Some(id) {
                    assert_eq!(info.get_property_val_str("v"), Some("2"));
                    assert_eq!(info.get_port(), 18787);
                    found = true;
                    break;
                }
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let _ = browser.shutdown();
    assert!(found, "advertised service not discovered within 3 s");
}

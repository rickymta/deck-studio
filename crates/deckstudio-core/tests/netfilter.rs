use std::net::IpAddr;

use deckstudio_core::netfilter::is_lan_peer;

#[test]
fn lan_and_loopback_addresses_are_allowed() {
    for ip in [
        "127.0.0.1",
        "127.255.255.254",
        "10.0.0.1",
        "10.255.255.255",
        "172.16.0.1",
        "172.31.255.255",
        "172.31.0.1",
        "192.168.1.5",
        "169.254.10.20",
        "100.64.0.1",
        "100.64.1.1",
        "100.127.255.255",
        "::1",
        "fe80::1",
        "febf::1",
        "fc00::1",
        "fd00::1",
        "fdff::1",
        // IPv4 seen through a dual-stack socket
        "::ffff:192.168.1.5",
        "::ffff:127.0.0.1",
    ] {
        let ip: IpAddr = ip.parse().unwrap();
        assert!(is_lan_peer(ip), "{ip} should be allowed");
    }
}

#[test]
fn public_addresses_are_rejected() {
    for ip in [
        "8.8.8.8",
        "1.1.1.1",
        "172.15.255.255",
        "172.32.0.1",
        "192.169.0.1",
        "11.0.0.1",
        "100.63.255.255",
        "100.128.0.1",
        "169.253.0.1",
        "0.0.0.0",
        "2001:4860::1",
        "fec0::1",
        "fbff::1",
        "fe00::1",
        "::",
        "::ffff:8.8.8.8",
    ] {
        let ip: IpAddr = ip.parse().unwrap();
        assert!(!is_lan_peer(ip), "{ip} should be rejected");
    }
}

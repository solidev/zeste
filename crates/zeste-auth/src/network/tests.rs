use super::*;

fn ip(s: &str) -> IpAddr {
    s.parse().unwrap()
}

#[test]
fn private_addresses() {
    for private in [
        "10.1.2.3",
        "192.168.0.1",
        "127.0.0.1",
        "169.254.1.1",
        "::1",
        "fd12:3456::1",
        "fc00::1",
        "fe80::1",
        "::ffff:192.168.0.1",
    ] {
        assert!(is_private(ip(private)), "{private}");
    }
    for public in ["203.0.113.9", "2001:db8::1", "::ffff:203.0.113.9"] {
        assert!(!is_private(ip(public)), "{public}");
    }
}

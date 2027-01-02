use super::*;
use std::net::IpAddr;

fn request(peer: &str, forwarded: &[&str]) -> Request {
    Request {
        method: "POST".into(),
        path: "/token".into(),
        headers: forwarded
            .iter()
            .map(|v| ("x-forwarded-for".to_owned(), (*v).to_owned()))
            .collect(),
        peer: Some(format!("{peer}:4000").parse().unwrap()),
        ..Request::default()
    }
}

/// A server that listens on `[::]` has an IPv4 peer in IPv6.
#[test]
fn an_ipv4_peer_written_in_ipv6_is_the_same() {
    let proxies = ["10.0.0.0/8".parse().unwrap()];
    let r = request("[::ffff:10.0.0.1]", &["198.51.100.1"]);
    assert_eq!(r.client_address(&proxies), Some(ip("198.51.100.1")));
    assert_eq!(r.client_address(&[]), Some(ip("10.0.0.1")));
    let r = request("10.0.0.1", &["::ffff:198.51.100.1"]);
    assert_eq!(r.client_address(&proxies), Some(ip("198.51.100.1")));
    let r = request("[2001:db8::1]", &[]);
    assert_eq!(r.client_address(&proxies), Some(ip("2001:db8::1")));
}

fn ip(s: &str) -> IpAddr {
    s.parse().unwrap()
}

#[test]
fn the_forwarded_address_is_the_one_the_proxy_appended() {
    let proxies = [ip("10.0.0.1").into(), "10.0.0.2/32".parse().unwrap()];
    let client = |r: &Request| r.client_address(&proxies);
    // Not from a proxy: the header is ignored.
    let r = request("203.0.113.9", &["198.51.100.1"]);
    assert_eq!(client(&r), Some(ip("203.0.113.9")));
    // The client wrote the first entry; the proxy appended the last.
    let r = request("10.0.0.1", &["1.2.3.4, 198.51.100.1"]);
    assert_eq!(client(&r), Some(ip("198.51.100.1")));
    // Two proxies: the last one that is not a proxy.
    let r = request("10.0.0.1", &["1.2.3.4, 198.51.100.1, 10.0.0.2"]);
    assert_eq!(client(&r), Some(ip("198.51.100.1")));
    // Several headers are one list.
    let r = request("10.0.0.1", &["1.2.3.4", "198.51.100.1"]);
    assert_eq!(client(&r), Some(ip("198.51.100.1")));
    // No header, or garbage: the peer.
    let r = request("10.0.0.1", &[]);
    assert_eq!(client(&r), Some(ip("10.0.0.1")));
    let r = request("10.0.0.1", &["garbage"]);
    assert_eq!(client(&r), Some(ip("10.0.0.1")));
    // No proxy trusted: the peer, whatever the header.
    assert_eq!(r.client_address(&[]), Some(ip("10.0.0.1")));
}

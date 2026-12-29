//! Addresses: a private one (refused for a sign-in by address outside
//! development: a proxy's as often as a client's) and one inside a network
//! (`10.2.0.0/16`, [`Auth::sign_in_by_ip`](super::Auth::sign_in_by_ip)).

use std::net::IpAddr;

/// A private, loopback or link-local address: IPv4's `10/8`,
/// `172.16/12`, `192.168/16`, `127/8`, `169.254/16`; IPv6's `::1`,
/// `fc00::/7` (unique local), `fe80::/10`, and the IPv4 ones mapped.
pub(super) fn is_private(ip: IpAddr) -> bool {
    let v4 = |v4: std::net::Ipv4Addr| v4.is_private() || v4.is_loopback() || v4.is_link_local();
    match ip {
        IpAddr::V4(a) => v4(a),
        IpAddr::V6(a) => {
            a.is_loopback()
                || a.is_unique_local()
                || a.is_unicast_link_local()
                || a.to_ipv4_mapped().is_some_and(v4)
        }
    }
}

/// Is `ip` inside `network/bits`? An IPv4 address is never inside an IPv6
/// network, nor the reverse.
pub(super) fn in_network(ip: IpAddr, network: IpAddr, bits: u8) -> bool {
    match (ip, network) {
        (IpAddr::V4(a), IpAddr::V4(n)) => {
            let mask = if bits == 0 {
                0
            } else {
                u32::MAX << (32 - bits.min(32))
            };
            u32::from(a) & mask == u32::from(n) & mask
        }
        (IpAddr::V6(a), IpAddr::V6(n)) => {
            let mask = if bits == 0 {
                0
            } else {
                u128::MAX << (128 - bits.min(128))
            };
            u128::from(a) & mask == u128::from(n) & mask
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests;

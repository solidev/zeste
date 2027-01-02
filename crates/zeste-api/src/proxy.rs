//! [`Proxy`]: a proxy whose `X-Forwarded-For` the application trusts, by
//! its address (`10.0.0.5`) or its network (`10.0.0.0/8`, `fd00::/8`):
//! [`Application::trusted_proxies`](crate::Application::trusted_proxies),
//! and `ZESTE_TRUSTED_PROXIES` (comma-separated) beside it.

use std::fmt;
use std::net::IpAddr;
use std::str::FromStr;

/// A trusted proxy: one address, or every address of a network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proxy {
    /// One address.
    Address(IpAddr),
    /// A network: its first address and the length of its prefix
    /// (`10.0.0.0/8`).
    Network(IpAddr, u8),
}

impl Proxy {
    /// Is `ip` this proxy, or of its network? An IPv4 address is the same
    /// written in IPv6 (`::ffff:10.0.0.5`): what a server that listens on
    /// `[::]` has for an IPv4 peer.
    pub fn contains(&self, ip: &IpAddr) -> bool {
        self.holds(ip) || self.holds(&ip.to_canonical())
    }

    fn holds(&self, ip: &IpAddr) -> bool {
        match (*self, ip) {
            (Proxy::Address(a), ip) => a.to_canonical() == *ip,
            (Proxy::Network(IpAddr::V4(net), bits), IpAddr::V4(ip)) => {
                let mask = u32::MAX.checked_shl(32 - u32::from(bits)).unwrap_or(0);
                u32::from(net) & mask == u32::from(*ip) & mask
            }
            (Proxy::Network(IpAddr::V6(net), bits), IpAddr::V6(ip)) => {
                let mask = u128::MAX.checked_shl(128 - u32::from(bits)).unwrap_or(0);
                u128::from(net) & mask == u128::from(*ip) & mask
            }
            _ => false,
        }
    }

    /// The proxies of `ZESTE_TRUSTED_PROXIES` (addresses and networks,
    /// comma-separated); none when it is not set, the first one that does
    /// not parse otherwise.
    pub fn from_env() -> Result<Vec<Proxy>, String> {
        let name = zeste_db::settings::TRUSTED_PROXIES;
        let Ok(text) = std::env::var(name) else {
            return Ok(Vec::new());
        };
        text.split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(|part| part.parse().map_err(|why| format!("{name}: {why}")))
            .collect()
    }
}

impl From<IpAddr> for Proxy {
    fn from(ip: IpAddr) -> Proxy {
        Proxy::Address(ip)
    }
}

impl FromStr for Proxy {
    type Err = String;

    /// `10.0.0.5`, `10.0.0.0/8`, `fd00::/8`.
    fn from_str(text: &str) -> Result<Proxy, String> {
        let wrong =
            || format!("`{text}` is not an address (`10.0.0.5`) nor a network (`10.0.0.0/8`)");
        let Some((address, bits)) = text.split_once('/') else {
            return text.parse().map(Proxy::Address).map_err(|_| wrong());
        };
        let address: IpAddr = address.parse().map_err(|_| wrong())?;
        let bits: u8 = bits.parse().map_err(|_| wrong())?;
        let most = if address.is_ipv4() { 32 } else { 128 };
        match bits <= most {
            true => Ok(Proxy::Network(address, bits)),
            false => Err(format!("`{text}`: a prefix of {most} bits at most")),
        }
    }
}

impl fmt::Display for Proxy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Proxy::Address(ip) => write!(f, "{ip}"),
            Proxy::Network(ip, bits) => write!(f, "{ip}/{bits}"),
        }
    }
}

/// Is `ip` one of `proxies`?
pub(crate) fn trusts(proxies: &[Proxy], ip: &IpAddr) -> bool {
    proxies.iter().any(|proxy| proxy.contains(ip))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ipv4_address_written_in_ipv6() {
        let mapped: IpAddr = "::ffff:10.0.0.5".parse().unwrap();
        for proxy in [
            "10.0.0.5",
            "10.0.0.0/8",
            "::ffff:10.0.0.5",
            "::ffff:10.0.0.0/104",
        ] {
            assert!(proxy.parse::<Proxy>().unwrap().contains(&mapped), "{proxy}");
        }
        assert!(!"10.0.0.6".parse::<Proxy>().unwrap().contains(&mapped));
        assert!(!"11.0.0.0/8".parse::<Proxy>().unwrap().contains(&mapped));
    }

    #[test]
    fn addresses_and_networks() {
        let net: Proxy = "10.0.0.0/8".parse().unwrap();
        assert!(net.contains(&"10.20.30.40".parse().unwrap()));
        assert!(!net.contains(&"11.0.0.1".parse().unwrap()));
        let v6: Proxy = "fd00::/8".parse().unwrap();
        assert!(v6.contains(&"fd12::1".parse().unwrap()));
        assert!(!v6.contains(&"10.0.0.1".parse().unwrap()));
        let all: Proxy = "0.0.0.0/0".parse().unwrap();
        assert!(all.contains(&"8.8.8.8".parse().unwrap()));
        let one: Proxy = "10.0.0.5".parse().unwrap();
        assert!(one.contains(&"10.0.0.5".parse().unwrap()));
        assert!("10.0.0.0/33".parse::<Proxy>().is_err());
        assert!("proxy".parse::<Proxy>().is_err());
        assert_eq!(net.to_string(), "10.0.0.0/8");
    }
}

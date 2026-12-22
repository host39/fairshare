//! Where a request comes from, for limits per address.

use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::sync::Arc;

use axum::extract::ConnectInfo;
use axum::http::header::HeaderName;
use axum::http::{Extensions, HeaderMap};
use rsauth::{IpRange, client_ip};

const FORWARDED_FOR: HeaderName = HeaderName::from_static("x-forwarded-for");

/// Reads the client's address behind the proxies in `AUTH_TRUSTED_PROXIES`, as RSAuth does.
#[derive(Clone, Debug)]
pub struct ClientAddress(Arc<[IpRange]>);

impl ClientAddress {
    pub fn new(proxies: &[IpRange]) -> Self {
        Self(proxies.into())
    }

    /// The address to count requests against. An IPv6 client usually holds a whole /64, so its
    /// addresses count as one. A request without a peer address counts as one unknown client.
    pub fn key(&self, extensions: &Extensions, headers: &HeaderMap) -> IpAddr {
        let peer = extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ConnectInfo(peer)| peer.ip());
        let forwarded = headers
            .get_all(FORWARDED_FOR)
            .iter()
            .filter_map(|value| value.to_str().ok());
        match client_ip(peer, forwarded, &self.0) {
            Some(IpAddr::V6(address)) => Ipv6Addr::from_bits(address.to_bits() >> 64 << 64).into(),
            Some(address) => address,
            None => Ipv6Addr::UNSPECIFIED.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(peer: &str, forwarded: &'static str) -> String {
        let proxies = ["10.0.0.0/8".parse().expect("range")];
        let mut extensions = Extensions::new();
        extensions.insert(ConnectInfo(SocketAddr::new(peer.parse().expect("peer"), 1)));
        let mut headers = HeaderMap::new();
        headers.insert(FORWARDED_FOR, forwarded.parse().expect("header"));
        ClientAddress::new(&proxies)
            .key(&extensions, &headers)
            .to_string()
    }

    #[test]
    fn believes_forwarded_addresses_from_trusted_proxies_only() {
        assert_eq!(key("10.0.0.1", "198.51.100.7"), "198.51.100.7");
        assert_eq!(key("10.0.0.1", "192.0.2.1, 198.51.100.7"), "198.51.100.7");
        assert_eq!(key("203.0.113.9", "198.51.100.7"), "203.0.113.9");
    }

    #[test]
    fn counts_an_ipv6_network_as_one_client() {
        assert_eq!(key("2001:db8:1:2:3::4", ""), "2001:db8:1:2::");
        assert_eq!(key("::ffff:203.0.113.9", ""), "203.0.113.9");
    }
}

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Never a push service: this network, link-local (where most clouds serve instance metadata),
/// protocol assignments (Oracle Cloud's old metadata), benchmarking, multicast, reserved and
/// broadcast, and Alibaba Cloud's metadata, which sits in a private range.
const RESERVED_V4: [(Ipv4Addr, u32); 6] = [
    (Ipv4Addr::new(0, 0, 0, 0), 8),
    (Ipv4Addr::new(169, 254, 0, 0), 16),
    (Ipv4Addr::new(192, 0, 0, 0), 24),
    (Ipv4Addr::new(198, 18, 0, 0), 15),
    (Ipv4Addr::new(224, 0, 0, 0), 3),
    (Ipv4Addr::new(100, 100, 100, 200), 32),
];
/// Loopback, private networks and carrier-grade NAT.
const PRIVATE_V4: [(Ipv4Addr, u32); 5] = [
    (Ipv4Addr::new(127, 0, 0, 0), 8),
    (Ipv4Addr::new(10, 0, 0, 0), 8),
    (Ipv4Addr::new(172, 16, 0, 0), 12),
    (Ipv4Addr::new(192, 168, 0, 0), 16),
    (Ipv4Addr::new(100, 64, 0, 0), 10),
];
/// The same for IPv6: unspecified, link-local, multicast, local NAT64 and AWS metadata.
const RESERVED_V6: [(Ipv6Addr, u32); 5] = [
    (Ipv6Addr::UNSPECIFIED, 128),
    (Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 0), 10),
    (Ipv6Addr::new(0xff00, 0, 0, 0, 0, 0, 0, 0), 8),
    (Ipv6Addr::new(0x64, 0xff9b, 1, 0, 0, 0, 0, 0), 48),
    (Ipv6Addr::new(0xfd00, 0xec2, 0, 0, 0, 0, 0, 0x254), 128),
];
const PRIVATE_V6: [(Ipv6Addr, u32); 2] = [
    (Ipv6Addr::LOCALHOST, 128),
    (Ipv6Addr::new(0xfc00, 0, 0, 0, 0, 0, 0, 0), 7),
];

/// Whether messages may not go to `address`, because people choose where theirs go. Reserved
/// ranges and cloud metadata are always blocked, and loopback and private networks unless
/// `allow_private`, for a push server on the local network.
pub fn is_blocked(address: IpAddr, allow_private: bool) -> bool {
    match address {
        IpAddr::V4(address) => {
            let within = |ranges: &[(Ipv4Addr, u32)]| {
                ranges.iter().any(|(range, bits)| {
                    (address.to_bits() ^ range.to_bits()).leading_zeros() >= *bits
                })
            };
            within(&RESERVED_V4) || (!allow_private && within(&PRIVATE_V4))
        }
        IpAddr::V6(address) => {
            if let Some(inner) = embedded(address) {
                return is_blocked(inner.into(), allow_private);
            }
            let within = |ranges: &[(Ipv6Addr, u32)]| {
                ranges.iter().any(|(range, bits)| {
                    (address.to_bits() ^ range.to_bits()).leading_zeros() >= *bits
                })
            };
            within(&RESERVED_V6) || (!allow_private && within(&PRIVATE_V6))
        }
    }
}

/// The IPv4 address that a mapped, NAT64 (`64:ff9b::/96`) or 6to4 (`2002::/16`) one leads to.
fn embedded(address: Ipv6Addr) -> Option<Ipv4Addr> {
    let join = |high: u16, low: u16| Ipv4Addr::from_bits(u32::from(high) << 16 | u32::from(low));
    match address.segments() {
        [0, 0, 0, 0, 0, 0xffff, high, low] | [0x64, 0xff9b, 0, 0, 0, 0, high, low] => {
            Some(join(high, low))
        }
        [0x2002, high, low, ..] => Some(join(high, low)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_messages_off_internal_networks() -> Result<(), std::net::AddrParseError> {
        for (address, open, private) in [
            ("93.184.216.34", true, true),
            ("2606:4700::1111", true, true),
            ("192.168.1.5", false, true),
            ("127.0.0.1", false, true),
            ("100.64.0.1", false, true),
            ("::1", false, true),
            ("fd12::1", false, true),
            ("::ffff:10.0.0.1", false, true),
            ("169.254.169.254", false, false),
            ("::ffff:169.254.169.254", false, false),
            ("64:ff9b::a9fe:a9fe", false, false),
            ("2002:a9fe:a9fe::1", false, false),
            ("fd00:ec2::254", false, false),
            ("100.100.100.200", false, false),
            ("0.0.0.0", false, false),
            ("::", false, false),
            ("192.0.0.192", false, false),
            ("255.255.255.255", false, false),
            ("fe80::1", false, false),
        ] {
            let address: IpAddr = address.parse()?;
            assert_eq!(!is_blocked(address, false), open, "{address}");
            assert_eq!(!is_blocked(address, true), private, "{address}");
        }
        Ok(())
    }
}

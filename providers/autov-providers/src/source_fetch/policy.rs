//! Destination policy and test-only DNS/IP resolution.
//!
//! `DestinationPolicy::PublicOnly` is the production-shaped rule: every
//! resolved address must be a globally routable unicast address.
//! `DestinationPolicy::FixtureLoopback` is an explicit test-only rule that
//! allows loopback addresses for named local-fixture hosts so the security
//! semantics can be exercised against 127.0.0.1 test servers. It never allows
//! private, link-local, metadata, reserved or transition addresses.

use crate::source_fetch::url::Host;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpClass {
    Public,
    Loopback,
    Private,
    LinkLocal,
    Metadata,
    Cgnat,
    Documentation,
    Benchmarking,
    Multicast,
    Broadcast,
    Unspecified,
    Reserved,
    NonGlobalTransition,
}

impl IpClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Loopback => "loopback",
            Self::Private => "private",
            Self::LinkLocal => "link_local",
            Self::Metadata => "metadata",
            Self::Cgnat => "cgnat",
            Self::Documentation => "documentation",
            Self::Benchmarking => "benchmarking",
            Self::Multicast => "multicast",
            Self::Broadcast => "broadcast",
            Self::Unspecified => "unspecified",
            Self::Reserved => "reserved",
            Self::NonGlobalTransition => "non_global_transition",
        }
    }
}

/// Classify an address using the rejection categories from V0.9.2 §24.5.
pub fn classify_ip(ip: IpAddr) -> IpClass {
    match ip {
        IpAddr::V4(address) => classify_ipv4(address),
        IpAddr::V6(address) => classify_ipv6(address),
    }
}

fn classify_ipv4(address: Ipv4Addr) -> IpClass {
    let octets = address.octets();
    let [first, second, third, _] = octets;
    if octets == [255, 255, 255, 255] {
        return IpClass::Broadcast;
    }
    if octets == [169, 254, 169, 254] || octets == [169, 254, 170, 2] {
        return IpClass::Metadata;
    }
    match first {
        0 => IpClass::Unspecified,
        10 => IpClass::Private,
        100 if (64..=127).contains(&second) => IpClass::Cgnat,
        127 => IpClass::Loopback,
        169 if second == 254 => IpClass::LinkLocal,
        172 if (16..=31).contains(&second) => IpClass::Private,
        192 if second == 0 && third == 0 => IpClass::Reserved,
        192 if second == 0 && third == 2 => IpClass::Documentation,
        192 if second == 88 && third == 99 => IpClass::Reserved,
        192 if second == 168 => IpClass::Private,
        198 if second == 18 || second == 19 => IpClass::Benchmarking,
        198 if second == 51 && third == 100 => IpClass::Documentation,
        203 if second == 0 && third == 113 => IpClass::Documentation,
        224..=239 => IpClass::Multicast,
        240..=255 => IpClass::Reserved,
        _ => IpClass::Public,
    }
}

fn classify_ipv6(address: Ipv6Addr) -> IpClass {
    if let Some(mapped) = address.to_ipv4_mapped() {
        return classify_ipv4(mapped);
    }
    let segments = address.segments();
    let [s0, s1, s2, s3, _, _, _, _] = segments;
    if segments == [0, 0, 0, 0, 0, 0, 0, 0] {
        return IpClass::Unspecified;
    }
    if segments == [0, 0, 0, 0, 0, 0, 0, 1] {
        return IpClass::Loopback;
    }
    // 6to4 (2002::/16), Teredo (2001::/32) and NAT64 (64:ff9b::/96 and
    // 64:ff9b:1::/48) embed or translate IPv4. They are rejected rather than
    // decoded so an embedded private address cannot bypass the IPv4 checks.
    if s0 == 0x2002 || (s0 == 0x2001 && s1 == 0x0000) || (s0 == 0x0064 && s1 == 0xff9b) {
        return IpClass::NonGlobalTransition;
    }
    if s0 == 0x2001 && s1 == 0x0db8 {
        return IpClass::Documentation;
    }
    if s0 == 0x2001 && ((s1 & 0xfff0) == 0x0010 || (s1 & 0xfff0) == 0x0020) {
        // 2001:10::/28 ORCHID and 2001:20::/28 ORCHIDv2.
        return IpClass::Reserved;
    }
    if s0 == 0x2001 && s1 == 0x0002 && s2 == 0 {
        // 2001:2::/48 benchmarking.
        return IpClass::Benchmarking;
    }
    if s0 == 0x0100 && s1 == 0 && s2 == 0 && s3 == 0 {
        // 100::/64 discard-only.
        return IpClass::Reserved;
    }
    if (s0 & 0xfe00) == 0xfc00 {
        return IpClass::Private;
    }
    if (s0 & 0xffc0) == 0xfe80 {
        return IpClass::LinkLocal;
    }
    if (s0 & 0xffc0) == 0xfec0 {
        return IpClass::Private;
    }
    if (s0 & 0xff00) == 0xff00 {
        return IpClass::Multicast;
    }
    if (s0 & 0xe000) == 0x2000 {
        IpClass::Public
    } else {
        IpClass::Reserved
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DestinationPolicy {
    PublicOnly,
    #[cfg(test)]
    /// Fixture-only rule. Allows loopback only for the listed normalized DNS
    /// hosts. Not a production configuration.
    FixtureLoopback {
        allowed_hosts: Vec<String>,
    },
}

impl DestinationPolicy {
    #[cfg(test)]
    pub fn fixture_loopback(hosts: &[&str]) -> Self {
        Self::FixtureLoopback {
            allowed_hosts: hosts.iter().map(|host| host.to_ascii_lowercase()).collect(),
        }
    }

    #[cfg(test)]
    fn fixture_host_allowed(&self, host: &Host) -> bool {
        match (self, host.domain()) {
            (Self::FixtureLoopback { allowed_hosts }, Some(domain)) => {
                allowed_hosts.iter().any(|allowed| allowed == domain)
            }
            _ => false,
        }
    }

    /// Validate every resolved address; any rejected address rejects the host.
    /// The first allowed address is returned as the connection target so the
    /// caller never re-resolves before connecting.
    pub fn check_resolved(
        &self,
        _host: &Host,
        resolved: &[IpAddr],
    ) -> Result<ValidatedDestination, DestinationError> {
        if resolved.is_empty() {
            return Err(DestinationError::NoAddresses);
        }
        #[cfg(test)]
        let fixture_host = self.fixture_host_allowed(_host);
        #[cfg(not(test))]
        let fixture_host = false;
        for ip in resolved {
            let class = classify_ip(*ip);
            // Fixture mode allows only a native loopback address for its
            // registered hosts. An IPv4-mapped IPv6 loopback is not native and
            // stays rejected (its IPv4 class was revalidated to Loopback).
            let native_loopback = match ip {
                IpAddr::V4(address) => address.is_loopback(),
                IpAddr::V6(address) => *address == Ipv6Addr::LOCALHOST,
            };
            let allowed = match class {
                IpClass::Public => true,
                IpClass::Loopback if fixture_host && native_loopback => true,
                _ => false,
            };
            if !allowed {
                return Err(DestinationError::AddressRejected { ip: *ip, class });
            }
        }
        let selected = resolved[0];
        Ok(ValidatedDestination {
            ip: selected,
            class: classify_ip(selected),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedDestination {
    pub ip: IpAddr,
    pub class: IpClass,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DestinationError {
    NoAddresses,
    AddressRejected { ip: IpAddr, class: IpClass },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolveFailure {
    NoRecords,
    Temporary,
}

/// Resolver port. Production resolves through the OS resolver with the same
/// "all addresses validated, connection pinned to the chosen validated IP"
/// contract; tests inject a map.
pub trait HostResolver: Send + Sync {
    fn resolve(&self, host: &str, port: u16) -> Result<Vec<IpAddr>, ResolveFailure>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_classification_covers_private_reserved_and_transition_ranges() {
        let cases = [
            ("8.8.8.8", IpClass::Public),
            ("127.0.0.1", IpClass::Loopback),
            ("10.1.2.3", IpClass::Private),
            ("172.16.0.1", IpClass::Private),
            ("172.31.255.255", IpClass::Private),
            ("172.32.0.1", IpClass::Public),
            ("192.168.1.1", IpClass::Private),
            ("169.254.169.254", IpClass::Metadata),
            ("169.254.170.2", IpClass::Metadata),
            ("169.254.1.1", IpClass::LinkLocal),
            ("100.64.0.1", IpClass::Cgnat),
            ("192.0.2.1", IpClass::Documentation),
            ("198.51.100.1", IpClass::Documentation),
            ("203.0.113.1", IpClass::Documentation),
            ("198.18.0.1", IpClass::Benchmarking),
            ("198.19.255.255", IpClass::Benchmarking),
            ("224.0.0.1", IpClass::Multicast),
            ("255.255.255.255", IpClass::Broadcast),
            ("0.0.0.0", IpClass::Unspecified),
            ("240.0.0.1", IpClass::Reserved),
            ("::", IpClass::Unspecified),
            ("::1", IpClass::Loopback),
            ("fc00::1", IpClass::Private),
            ("fd00::1", IpClass::Private),
            ("fec0::1", IpClass::Private),
            ("fe80::1", IpClass::LinkLocal),
            ("ff02::1", IpClass::Multicast),
            ("2001:4860:4860::8888", IpClass::Public),
            ("2001:db8::1", IpClass::Documentation),
            ("2001:10::1", IpClass::Reserved),
            ("2001:20::1", IpClass::Reserved),
            ("2001:2::1", IpClass::Benchmarking),
            ("100::1", IpClass::Reserved),
            ("64:ff9b::7f00:1", IpClass::NonGlobalTransition),
            ("64:ff9b:1::7f00:1", IpClass::NonGlobalTransition),
            ("2002:7f00:1::", IpClass::NonGlobalTransition),
            ("2001::1", IpClass::NonGlobalTransition),
            ("::ffff:127.0.0.1", IpClass::Loopback),
        ];
        for (text, expected) in cases {
            let address = text.parse::<IpAddr>().expect("test address must parse");
            assert_eq!(classify_ip(address), expected, "{text}");
        }
    }
}

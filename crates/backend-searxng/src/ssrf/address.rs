use super::resolve::SsrfError;
use ipnet::IpNet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

pub(super) fn reject_ip(ip: IpAddr, allowed_cidrs: &[IpNet]) -> Result<(), SsrfError> {
    if is_in_allowlist(ip, allowed_cidrs) {
        return Ok(());
    }
    let normalized = match ip {
        IpAddr::V6(v6) => v6
            .to_ipv4_mapped()
            .map(IpAddr::V4)
            .unwrap_or(IpAddr::V6(v6)),
        _ => ip,
    };
    let bad = match normalized {
        IpAddr::V4(v) => is_v4_special(v),
        IpAddr::V6(v) => is_v6_special(v),
    };
    if bad {
        return Err(SsrfError::BlockedAddress(ip.to_string()));
    }
    Ok(())
}

/// Reject IPv4 special-purpose ranges: the stable `Ipv4Addr` checks plus, in
/// `is_extra_special_v4`, the reserved ranges the standard library leaves out.
pub(super) fn is_v4_special(v: Ipv4Addr) -> bool {
    v.is_private()
        || v.is_loopback()
        || v.is_link_local()
        || v.is_broadcast()
        || v.is_documentation()
        || v.is_unspecified()
        || v.is_multicast()
        || is_extra_special_v4(v)
}

fn is_extra_special_v4(v: Ipv4Addr) -> bool {
    let o = v.octets();
    // "this network" 0.0.0.0/8 (broader than the single 0.0.0.0 that
    // `is_unspecified` catches).
    if o[0] == 0 {
        return true;
    }
    // 100.64.0.0/10 — Carrier-Grade NAT (RFC 6598). Only 100.64-127.x; the
    // rest of 100/8 is normal globally-routable space.
    if o[0] == 100 && (o[1] & 0xC0) == 0x40 {
        return true;
    }
    // 192.0.0.0/24 — IETF Protocol Assignments (RFC 6890). Note: 192.0.2.0/24
    // is TEST-NET-1 and already handled by `is_documentation`.
    if o[0] == 192 && o[1] == 0 && o[2] == 0 {
        return true;
    }
    // 198.18.0.0/15 — Benchmarking (RFC 2544). Only 198.18.x.x + 198.19.x.x;
    // 198.51.100/24 (TEST-NET-2) is `is_documentation`.
    if o[0] == 198 && (o[1] & 0xFE) == 18 {
        return true;
    }
    // 240.0.0.0/4 — Class E reserved (RFC 1112). Catches 240-255 first octet.
    if (o[0] & 0xF0) == 0xF0 {
        return true;
    }
    false
}

/// Reject IPv6 special-purpose ranges. Stable `Ipv6Addr` methods cover the
/// common ones; documentation/2001::/32 etc. would require more explicit
/// CIDR checks — expected deployments are IPv4-only, so coverage is
/// intentionally conservative on v6.
pub(super) fn is_v6_special(v: Ipv6Addr) -> bool {
    v.is_loopback()
        || v.is_unspecified()
        || v.is_multicast()
        || v.is_unique_local()
        || v.is_unicast_link_local()
        || is_extra_special_v6(v)
}

fn is_extra_special_v6(v: Ipv6Addr) -> bool {
    let seg = v.segments();
    // 2001:db8::/32 — Documentation (RFC 3849).
    if seg[0] == 0x2001 && seg[1] == 0x0db8 {
        return true;
    }
    false
}

pub fn is_in_allowlist(addr: IpAddr, allowed_cidrs: &[IpNet]) -> bool {
    if allowed_cidrs.is_empty() {
        return false;
    }
    let normalized = match addr {
        IpAddr::V6(v6) => v6
            .to_ipv4_mapped()
            .map(IpAddr::V4)
            .unwrap_or(IpAddr::V6(v6)),
        _ => addr,
    };
    allowed_cidrs.iter().any(|net| match (net, normalized) {
        (IpNet::V4(n), IpAddr::V4(ip)) => n.contains(&ip),
        (IpNet::V6(n), IpAddr::V6(ip)) => n.contains(&ip),
        _ => false,
    })
}

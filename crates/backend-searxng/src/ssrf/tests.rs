use super::address::{is_v4_special, is_v6_special};
use super::resolve::{SsrfError, resolve_and_validate};
use ipnet::IpNet;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::time::Duration;

const DNS: Duration = Duration::from_secs(5);

fn parse_cidrs(raw: &str) -> Vec<IpNet> {
    raw.split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<IpNet>().ok())
        .collect()
}

#[test]
fn cidrs_parse() {
    let cidrs = parse_cidrs("10.43.0.0/16,fd00::/8");
    assert_eq!(cidrs.len(), 2);
}

#[tokio::test]
async fn http_scheme_only() {
    let r = resolve_and_validate("ftp://example.com/", &[], DNS).await;
    assert!(matches!(r, Err(SsrfError::BadScheme(_))));
}

#[tokio::test]
async fn blocks_localhost() {
    let r = resolve_and_validate("http://localhost/", &[], DNS).await;
    assert!(r.is_err());
}

#[tokio::test]
async fn blocks_private_literal() {
    let r = resolve_and_validate("http://10.0.0.1/", &[], DNS).await;
    assert!(matches!(r, Err(SsrfError::BlockedAddress(_))));
}

#[tokio::test]
async fn allows_with_cidr_exempt() {
    let cidrs = parse_cidrs("10.0.0.0/8");
    let r = resolve_and_validate("http://10.0.0.1/", &cidrs, DNS).await;
    assert!(r.is_ok());
}

#[test]
fn special_ranges_blocked_precisely() {
    // Inside reserved sub-ranges: rejected.
    for ip in [
        "0.1.2.3",         // 0.0.0.0/8
        "100.64.0.1",      // CGNAT
        "100.127.255.254", // CGNAT upper edge
        "127.0.0.1",       // loopback
        "169.254.0.1",     // link-local
        "192.0.0.1",       // IETF protocol
        "192.0.2.1",       // TEST-NET-1
        "192.168.1.1",     // RFC1918
        "198.18.0.1",      // benchmark
        "198.19.0.1",      // benchmark
        "198.51.100.1",    // TEST-NET-2
        "203.0.113.1",     // TEST-NET-3
        "224.0.0.1",       // multicast
        "240.0.0.1",       // class E
        "255.255.255.255", // broadcast
    ] {
        let v: Ipv4Addr = ip.parse().unwrap();
        assert!(is_v4_special(v), "expected {ip} to be blocked");
    }
}

#[test]
fn public_addresses_in_partially_reserved_octets_allowed() {
    // Public space that shares a first octet with a reserved range stays reachable.
    for ip in [
        "100.50.0.1",   // 100/8 outside CGNAT 100.64-127
        "100.128.0.1",  // ditto
        "169.50.100.1", // 169/8 outside link-local 169.254
        "169.255.0.1",  // ditto
        "198.0.0.1",    // 198/8 outside 198.18/15 and 198.51.100/24
        "198.20.0.1",   // ditto
        "198.52.0.1",   // ditto
        "203.0.0.1",    // 203/8 outside 203.0.113/24
        "203.1.0.1",    // ditto
    ] {
        let v: Ipv4Addr = ip.parse().unwrap();
        assert!(
            !is_v4_special(v),
            "{ip} is public space and should NOT be blocked"
        );
    }
}

#[test]
fn v6_documentation_blocked() {
    let v: Ipv6Addr = "2001:db8::1".parse().unwrap();
    assert!(is_v6_special(v));
}

#[test]
fn v6_global_unicast_allowed() {
    let v: Ipv6Addr = "2606:4700:4700::1111".parse().unwrap();
    assert!(!is_v6_special(v));
}

#[tokio::test]
async fn fetch_client_connects_only_to_checked_addresses() {
    use wiremock::{Mock, MockServer, ResponseTemplate, matchers::any};
    let upstream = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(200))
        .mount(&upstream)
        .await;
    let url = format!("http://localhost:{}/", upstream.address().port());
    let blocked = crate::setup::fetch_client(&[], DNS).unwrap();
    assert!(blocked.get(&url).send().await.is_err());
    let loopback = parse_cidrs("127.0.0.0/8,::1/128");
    let allowed = crate::setup::fetch_client(&loopback, DNS).unwrap();
    let response = allowed.get(&url).send().await.unwrap();
    assert!(response.status().is_success());
}

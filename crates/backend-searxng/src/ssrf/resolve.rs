use super::address::{is_in_allowlist, reject_ip};
use ipnet::IpNet;
use std::net::IpAddr;
use std::time::Duration;
use url::Url;

#[derive(Debug)]
pub enum SsrfError {
    BadScheme(String),
    MissingHost,
    BlockedHost(String),
    BlockedAddress(String),
    DnsFailure(String),
}

impl std::fmt::Display for SsrfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SsrfError::BadScheme(s) => write!(f, "scheme not allowed: {s:?}"),
            SsrfError::MissingHost => write!(f, "url missing host"),
            SsrfError::BlockedHost(h) => write!(f, "blocked hostname: {h:?}"),
            SsrfError::BlockedAddress(a) => write!(f, "blocked address: {a}"),
            SsrfError::DnsFailure(s) => write!(f, "dns resolution failed: {s}"),
        }
    }
}

impl std::error::Error for SsrfError {}

impl SsrfError {
    /// A fixed category for logs, which never carry the requested host or address.
    pub fn reason(&self) -> &'static str {
        match self {
            SsrfError::BadScheme(_) => "scheme",
            SsrfError::MissingHost => "missing host",
            SsrfError::BlockedHost(_) => "hostname",
            SsrfError::BlockedAddress(_) => "address",
            SsrfError::DnsFailure(_) => "dns",
        }
    }
}

const BLOCKED_HOSTS: &[&str] = &[
    "localhost",
    "ip6-localhost",
    "ip6-loopback",
    "kubernetes",
    "kubernetes.default",
    "metadata",
    "metadata.google.internal",
];

const BLOCKED_SUFFIXES: &[&str] = &[
    ".local",
    ".localhost",
    ".cluster.local",
    ".svc",
    ".internal",
    ".arpa",
];

pub async fn resolve_and_validate(
    url_str: &str,
    allowed_cidrs: &[IpNet],
    timeout: Duration,
) -> Result<(), SsrfError> {
    let u = Url::parse(url_str).map_err(|e| SsrfError::DnsFailure(e.to_string()))?;
    let scheme = u.scheme().to_string();
    if scheme != "http" && scheme != "https" {
        return Err(SsrfError::BadScheme(scheme));
    }
    let host = u.host_str().ok_or(SsrfError::MissingHost)?.to_string();
    let port = u
        .port()
        .unwrap_or_else(|| if scheme == "https" { 443 } else { 80 });

    // The connector never resolves an IP literal, so only this check covers one.
    if let Ok(addr) = host.parse::<IpAddr>() {
        return reject_ip(addr, allowed_cidrs);
    }
    validate_name(&host, port, allowed_cidrs, timeout)
        .await
        .map(drop)
}

/// Resolves on the blocking pool under `timeout`, so a silent DNS zone cannot hold a runtime
/// worker, and refuses the name unless every address it resolves to passes.
pub(super) async fn validate_name(
    host: &str,
    port: u16,
    allowed_cidrs: &[IpNet],
    timeout: Duration,
) -> Result<Vec<IpAddr>, SsrfError> {
    let lookup: Vec<IpAddr> = tokio::time::timeout(timeout, tokio::net::lookup_host((host, port)))
        .await
        .map_err(|_| SsrfError::DnsFailure(format!("timed out resolving {host:?}")))?
        .map_err(|e| SsrfError::DnsFailure(e.to_string()))?
        .map(|sa| sa.ip())
        .collect();

    if lookup.is_empty() {
        return Err(SsrfError::DnsFailure(format!("no addresses for {host:?}")));
    }

    let all_in_allowlist =
        !allowed_cidrs.is_empty() && lookup.iter().all(|ip| is_in_allowlist(*ip, allowed_cidrs));

    if !all_in_allowlist {
        reject_hostname(host)?;
    }

    for ip in &lookup {
        reject_ip(*ip, allowed_cidrs)?;
    }
    Ok(lookup)
}

fn reject_hostname(host: &str) -> Result<(), SsrfError> {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    if BLOCKED_HOSTS.contains(&h.as_str()) {
        return Err(SsrfError::BlockedHost(host.to_string()));
    }
    for suf in BLOCKED_SUFFIXES {
        if h.ends_with(suf) {
            return Err(SsrfError::BlockedHost(format!("suffix {suf:?}: {host:?}")));
        }
    }
    Ok(())
}

use super::resolve::validate_name;
use ipnet::IpNet;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

/// The fetch client's resolver. It checks the addresses it hands to the connector, so a name
/// that rebinds after the first check still cannot reach a blocked address.
pub struct Guard {
    allowed_cidrs: Arc<[IpNet]>,
    timeout: Duration,
}

impl Guard {
    pub fn new(allowed_cidrs: &[IpNet], timeout: Duration) -> Self {
        Self {
            allowed_cidrs: allowed_cidrs.into(),
            timeout,
        }
    }
}

impl Resolve for Guard {
    fn resolve(&self, name: Name) -> Resolving {
        let allowed = self.allowed_cidrs.clone();
        let timeout = self.timeout;
        Box::pin(async move {
            // Port 0 lets the client apply the URL's port or the scheme's default.
            let ips = validate_name(name.as_str(), 0, &allowed, timeout).await?;
            let addrs: Addrs = Box::new(ips.into_iter().map(|ip| SocketAddr::new(ip, 0)));
            Ok(addrs)
        })
    }
}

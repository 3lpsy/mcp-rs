use crate::server;
use crate::ssrf::Guard;
use ipnet::IpNet;
use mcp_backend_shared::Backend;
use mcp_config::ConfigError;
use reqwest::redirect::Policy;
use std::sync::Arc;
use std::time::Duration;

/// Why the SearXNG backend cannot start from its configuration.
#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Cidr(#[from] ipnet::AddrParseError),
    #[error(transparent)]
    Client(#[from] reqwest::Error),
}

pub fn backend(opts: &mcp_config::Searxng) -> Result<Backend, SetupError> {
    let fetch_timeout = Duration::from_secs(opts.fetch_timeout_seconds as u64);
    let search_timeout = Duration::from_secs(opts.search_timeout_seconds as u64);
    let allowed_cidrs = opts
        .allowed_private_cidrs
        .iter()
        .map(|n| n.parse())
        .collect::<Result<Vec<IpNet>, _>>()?;
    let config = server::Config {
        searxng_url: mcp_config::upstream(&opts.url)?,
        fetch_max_bytes: opts.fetch_max_bytes,
        fetch_max_redirects: opts.fetch_max_redirects,
        fetch_timeout,
        known_categories: opts.categories.iter().cloned().collect(),
        // Built once so searches reuse pooled connections and the root store loads once.
        search_client: mcp_transport_client::http_client_builder()
            .timeout(search_timeout)
            .build()?,
        fetch_client: fetch_client(&allowed_cidrs, fetch_timeout)?,
        allowed_cidrs,
    };
    Ok(Backend::new(
        "searxng",
        server::definitions(),
        server::SearxngServer::new(Arc::new(config)),
    ))
}

/// Redirects are followed by hand so each hop is checked. A proxy would resolve the target
/// itself, out of the guard's sight.
pub(crate) fn fetch_client(
    allowed_cidrs: &[IpNet],
    timeout: Duration,
) -> reqwest::Result<reqwest::Client> {
    mcp_transport_client::http_client_builder()
        .timeout(timeout)
        .redirect(Policy::none())
        .no_proxy()
        .dns_resolver(Guard::new(allowed_cidrs, timeout))
        .build()
}

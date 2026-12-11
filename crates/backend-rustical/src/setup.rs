use crate::{
    dav::Dav,
    link::RusticalLinker,
    server::{self, Config},
};
use mcp_backend_shared::Backend;
use mcp_config::ConfigError;
use std::{sync::Arc, time::Duration};
use url::Url;

/// Why the Rustical backend cannot start; `Invalid` names the broken rule, never the value.
#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    #[error("{0}")]
    Invalid(&'static str),
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Url(#[from] url::ParseError),
    #[error(transparent)]
    TimeZone(#[from] jiff::Error),
    #[error(transparent)]
    Client(#[from] reqwest::Error),
}

/// App tokens travel on every call, so plain HTTP is accepted only for a loopback test server.
pub fn backend(opts: &mcp_config::Rustical) -> Result<Backend, SetupError> {
    let base = Url::parse(&mcp_config::upstream(&opts.url)?)?;
    let loopback = matches!(base.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    if !((base.scheme() == "https" || loopback) && base.path() == "/") {
        return Err(SetupError::Invalid(
            "rustical.url must be an HTTPS origin with no path",
        ));
    }
    jiff::tz::TimeZone::get(&opts.default_timezone)?;
    let client = mcp_transport_client::http_client_builder()
        .timeout(Duration::from_secs(opts.timeout_seconds as u64))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("mcp-rs")
        .build()?;
    let config = Arc::new(Config {
        dav: Dav::new(base, client, opts.max_response_bytes),
        default_timezone: opts.default_timezone.clone(),
        max_results: opts.max_results,
        max_range_days: opts.max_range_days,
    });
    Ok(Backend::new(
        "rustical",
        server::definitions(),
        server::RusticalServer::new(config.clone()),
    )
    .with_linker(Arc::new(RusticalLinker(config))))
}

use crate::server;
use mcp_backend_shared::{Backend, McpError};
use mcp_config::ConfigError;
use std::sync::Arc;
use std::time::Duration;

/// Why the Prometheus backend cannot start; `Invalid` names the broken rule, never the value.
#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("{0}")]
    QueryTimeout(String),
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Client(#[from] McpError),
}

pub fn backend(opts: &mcp_config::Prometheus) -> Result<Backend, SetupError> {
    let base_url = mcp_config::upstream(&opts.url)?;
    if opts.username.is_some() != opts.password_file.is_some()
        || (opts.token_file.is_some() && opts.username.is_some())
    {
        return Err(SetupError::Invalid(
            "choose one complete Prometheus credential",
        ));
    }
    let password = opts
        .password_file
        .as_ref()
        .map(|p| mcp_config::secret(Some(p)))
        .transpose()?;
    let token = opts
        .token_file
        .as_ref()
        .map(|p| mcp_config::secret(Some(p)))
        .transpose()?;
    let query_timeout_sec =
        crate::validate::duration_seconds(&opts.query_timeout).map_err(SetupError::QueryTimeout)?;
    let client = crate::client::build_client(
        opts.username.as_deref(),
        password.as_deref(),
        token.as_deref(),
        opts.organization.as_deref(),
        opts.ca_file.as_deref(),
        Duration::from_secs(opts.timeout_seconds as u64),
    )?;
    let config = server::Config {
        base_url,
        client,
        query_timeout: opts.query_timeout.clone(),
        query_timeout_sec,
        max_series: opts.max_series,
        max_response_bytes: opts.max_response_bytes,
        allow_config: opts.allow_config,
    };
    Ok(Backend::new(
        "prometheus",
        server::definitions(),
        server::PrometheusServer::new(Arc::new(config)),
    ))
}

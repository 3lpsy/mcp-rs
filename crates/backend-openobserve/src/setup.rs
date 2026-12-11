use crate::server;
use mcp_backend_shared::{Backend, McpError};
use mcp_config::ConfigError;
use std::sync::Arc;

/// Why the OpenObserve backend cannot start; `Invalid` names the broken rule, never the value.
#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    #[error("{0}")]
    Invalid(&'static str),
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Boot(#[from] McpError),
}

pub fn backend(opts: &mcp_config::OpenObserve) -> Result<Backend, SetupError> {
    let config = crate::config::Config::new(opts)?;
    Ok(Backend::new(
        "openobserve",
        server::definitions(),
        server::OpenObserveServer::new(Arc::new(config)),
    ))
}

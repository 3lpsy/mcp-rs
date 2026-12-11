use crate::server;
use mcp_backend_shared::{Backend, McpError};
use mcp_config::ConfigError;
use std::sync::Arc;
use std::time::Duration;

/// Why the LiteLLM backend cannot start from its configuration.
#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Client(#[from] McpError),
}

pub fn backend(opts: &mcp_config::LiteLlm) -> Result<Backend, SetupError> {
    let base_url = mcp_config::upstream(&opts.url)?;
    let master_key = mcp_config::secret(opts.master_key_file.as_deref())?;
    let client = server::build_client(
        &base_url,
        &master_key,
        Duration::from_secs(opts.timeout_seconds as u64),
    )?;
    let config = server::Config {
        base_url,
        client,
        max_logs: opts.max_logs,
    };
    Ok(Backend::new(
        "litellm",
        server::definitions(),
        server::LiteLlmServer::new(Arc::new(config)),
    ))
}

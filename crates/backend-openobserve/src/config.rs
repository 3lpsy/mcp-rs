use std::time::Duration;

use crate::setup::SetupError;
use base64::Engine;
use mcp_backend_shared::errors::McpError;
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue};
use url::Url;

pub struct Config {
    pub upstream: crate::client::Upstream,
    pub organization: String,
    pub max_rows: usize,
    pub timeout_seconds: u64,
}

impl Config {
    pub fn new(opts: &mcp_config::OpenObserve) -> Result<Self, SetupError> {
        let base = validate_base(&opts.url)?;
        let organization = opts.organization.clone();
        crate::validate::segment(&organization)
            .map_err(|_| McpError::Boot("invalid openobserve.organization".into()))?;
        let user = &opts.username;
        let password = mcp_config::secret(opts.password_file.as_deref())?;
        if user.len() > 512
            || user.contains(':')
            || user.chars().any(char::is_control)
            || password.is_empty()
            || password.chars().count() > 128
            || password.chars().any(char::is_control)
        {
            return Err(McpError::Boot("invalid OpenObserve Basic credentials".into()).into());
        }
        let timeout_seconds = opts.timeout_seconds as u64;
        let max_rows = opts.max_rows;
        let max_bytes = opts.max_response_bytes;
        if timeout_seconds == 0 || max_rows == 0 || max_bytes == 0 {
            return Err(SetupError::Invalid("query budgets must be positive"));
        }
        let encoded =
            base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}"));
        let mut authorization = HeaderValue::from_str(&format!("Basic {encoded}"))
            .map_err(|_| McpError::Boot("invalid OpenObserve Authorization header".into()))?;
        authorization.set_sensitive(true);
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, authorization);
        let mut builder = mcp_transport_client::http_client_builder()
            .default_headers(headers)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(timeout_seconds))
            .user_agent("mcp-openobserve");
        if let Some(path) = &opts.ca_file {
            let pem = std::fs::read(path)
                .map_err(|_| McpError::Boot("could not read openobserve.ca_file".into()))?;
            let cert = reqwest::Certificate::from_pem(&pem)
                .map_err(|_| McpError::Boot("invalid openobserve.ca_file".into()))?;
            builder = builder.add_root_certificate(cert);
        }
        let client = builder
            .build()
            .map_err(|_| McpError::Boot("could not build OpenObserve client".into()))?;
        Ok(Self {
            organization,
            max_rows,
            timeout_seconds,
            upstream: crate::client::Upstream::new(
                base,
                client,
                max_bytes,
                vec![password, encoded],
            ),
        })
    }
}

fn validate_base(raw: &str) -> Result<Url, McpError> {
    let base = Url::parse(raw).map_err(|_| McpError::Boot("invalid openobserve.url".into()))?;
    if base.scheme() != "https"
        || base.host_str().is_none()
        || !base.username().is_empty()
        || base.password().is_some()
        || base.query().is_some()
        || base.fragment().is_some()
    {
        return Err(McpError::Boot(
            "openobserve.url must be HTTPS without credentials, query or fragment".into(),
        ));
    }
    Ok(base)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_origin_requires_verified_https_and_no_embedded_credentials() {
        for raw in [
            "http://host",
            "https://u:p@host",
            "https://host?token=x",
            "https://host#x",
        ] {
            assert!(validate_base(raw).is_err());
        }
        assert!(validate_base("https://observe.example/prefix/").is_ok());
    }
}

use std::time::Duration;

use reqwest::Client;
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderName, HeaderValue, USER_AGENT};

use mcp_backend_shared::errors::McpError;

#[allow(clippy::too_many_arguments)]
pub fn build_client(
    basic_user: Option<&str>,
    basic_pass: Option<&str>,
    bearer_token: Option<&str>,
    orgid: Option<&str>,
    tls_ca_cert: Option<&std::path::Path>,
    timeout: Duration,
) -> Result<Client, McpError> {
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static("mcp-prometheus/1.0"));
    if let Some(o) = orgid {
        let v = HeaderValue::from_str(o).map_err(|e| McpError::Boot(format!("bad ORGID: {e}")))?;
        headers.insert(HeaderName::from_static("x-scope-orgid"), v);
    }
    if let Some(t) = bearer_token {
        let v = HeaderValue::from_str(&format!("Bearer {t}"))
            .map_err(|e| McpError::Boot(format!("bad token: {e}")))?;
        headers.insert(AUTHORIZATION, v);
    } else if let (Some(u), Some(p)) = (basic_user, basic_pass) {
        let token = format!("{u}:{p}");
        use base64::Engine;
        let encoded = base64::engine::general_purpose::STANDARD.encode(token);
        let v = HeaderValue::from_str(&format!("Basic {encoded}"))
            .map_err(|e| McpError::Boot(format!("bad basic auth: {e}")))?;
        headers.insert(AUTHORIZATION, v);
    }

    let mut builder = mcp_transport_client::http_client_builder()
        .default_headers(headers)
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none());

    if let Some(ca) = tls_ca_cert {
        let bytes = std::fs::read(ca)
            .map_err(|e| McpError::Boot(format!("cannot read Prometheus CA: {e}")))?;
        let cert = reqwest::Certificate::from_pem(&bytes)
            .map_err(|e| McpError::Boot(format!("prometheus.ca_file parse: {e}")))?;
        builder = builder.add_root_certificate(cert);
    }

    builder
        .build()
        .map_err(|e| McpError::Boot(format!("reqwest client: {e}")))
}

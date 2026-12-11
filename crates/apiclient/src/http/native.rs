use std::time::Duration;

use reqwest::header::{ACCEPT, CONTENT_TYPE};

use super::url::{base, url};
use crate::{ApiClientError, ApiRequest, ApiResponse, Method, Transport};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// HTTP through `reqwest` for native callers and host integration tests.
pub struct HttpTransport {
    http: reqwest::Client,
    base: String,
}

impl HttpTransport {
    /// `base_url` is the server's origin, such as `http://127.0.0.1:8000`.
    pub fn new(base_url: &str) -> Result<Self, ApiClientError> {
        let http = mcp_transport_client::http_client_builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(transport)?;
        Ok(Self {
            http,
            base: base(base_url),
        })
    }
}

impl Transport for HttpTransport {
    async fn send(&self, request: ApiRequest) -> Result<ApiResponse, ApiClientError> {
        let method = match request.method {
            Method::Get => reqwest::Method::GET,
            Method::Post => reqwest::Method::POST,
        };
        let mut builder = self
            .http
            .request(method, url(&self.base, &request))
            .header(ACCEPT, "application/json");
        if let Some(content_type) = request.content_type {
            builder = builder.header(CONTENT_TYPE, content_type);
        }
        if let Some(body) = request.body {
            builder = builder.body(body);
        }
        let response = builder.send().await.map_err(transport)?;
        let status = response.status().as_u16();
        let body = response.text().await.map_err(transport)?;
        Ok(ApiResponse { status, body })
    }
}

// Drop the URL from reqwest errors so callers logging the cause never leak query parameters.
fn transport(error: reqwest::Error) -> ApiClientError {
    ApiClientError::Transport(error.without_url().to_string())
}

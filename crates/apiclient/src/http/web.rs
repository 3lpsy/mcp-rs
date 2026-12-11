use futures::{FutureExt, future::select};
use gloo_net::http::{Method as HttpMethod, RequestBuilder};
use gloo_timers::future::TimeoutFuture;
use web_sys::{RequestCredentials, RequestRedirect};

use super::url::{base, url};
use crate::{ApiClientError, ApiRequest, ApiResponse, Method, Transport};

/// Every browser request fails if no response arrives within 20 seconds.
const TIMEOUT_MS: u32 = 20_000;

/// HTTP through the browser's `fetch`, keeping same-origin credentials and refusing redirects.
pub struct HttpTransport {
    base: String,
}

impl HttpTransport {
    /// `base_url` is the server's origin. Returns `Result` to match the native constructor.
    pub fn new(base_url: &str) -> Result<Self, ApiClientError> {
        Ok(Self {
            base: base(base_url),
        })
    }

    /// Calls the page's own origin. Infallible because the browser resolves relative paths.
    pub fn same_origin() -> Self {
        Self {
            base: String::new(),
        }
    }
}

impl Transport for HttpTransport {
    async fn send(&self, request: ApiRequest) -> Result<ApiResponse, ApiClientError> {
        let method = match request.method {
            Method::Get => HttpMethod::GET,
            Method::Post => HttpMethod::POST,
        };
        let mut builder = RequestBuilder::new(&url(&self.base, &request))
            .method(method)
            .credentials(RequestCredentials::SameOrigin)
            .redirect(RequestRedirect::Error)
            .header("Accept", "application/json");
        if let Some(content_type) = request.content_type {
            builder = builder.header("Content-Type", content_type);
        }
        let built = match request.body {
            Some(body) => builder.body(body),
            None => builder.build(),
        }
        .map_err(|error| ApiClientError::Transport(error.to_string()))?;

        let task = Box::pin(async move {
            let response = built
                .send()
                .await
                .map_err(|error| ApiClientError::Transport(error.to_string()))?;
            let status = response.status();
            let body = response
                .text()
                .await
                .map_err(|error| ApiClientError::Transport(error.to_string()))?;
            Ok(ApiResponse { status, body })
        });
        let deadline = Box::pin(TimeoutFuture::new(TIMEOUT_MS).fuse());
        match select(task, deadline).await {
            futures::future::Either::Left((result, _)) => result,
            futures::future::Either::Right(_) => Err(ApiClientError::Transport(
                "no answer within 20 s".to_owned(),
            )),
        }
    }
}

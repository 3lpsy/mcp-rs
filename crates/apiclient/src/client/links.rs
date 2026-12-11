use std::future::Future;

use mcp_wire::{LinkData, LinkStarted};
use url::form_urlencoded;

use crate::failure::Sent;
use crate::{ApiClient, ApiClientError, ApiRequest, Method, Transport, is_valid_id};

/// Up to 10 minutes of 2-second polls waiting for upstream account approval.
#[cfg(target_arch = "wasm32")]
const MAX_LINK_POLLS: usize = 300;
#[cfg(target_arch = "wasm32")]
const LINK_POLL_INTERVAL_MS: u32 = 2_000;

impl<T: Transport> ApiClient<T> {
    /// Starts linking an upstream account; the returned HTTPS URL is where the user approves it.
    pub async fn start_link(
        &self,
        backend: &str,
        csrf: &str,
    ) -> Result<LinkStarted, ApiClientError> {
        if backend.is_empty() || !backend.bytes().all(|b| b.is_ascii_lowercase()) {
            return Err(ApiClientError::Request("invalid backend name"));
        }
        let body = form_urlencoded::Serializer::new(String::new())
            .append_pair("csrf", csrf)
            .finish();
        let request =
            ApiRequest::new(Method::Post, format!("/manage/links/{backend}")).with_form_body(body);
        let sent = Sent::of(&request);
        let started = self.send_envelope::<LinkStarted>(request).await?.data;
        // Only an HTTPS approval page and valid link ID may reach the DOM.
        if started.login_url.starts_with("https://") && is_valid_id(&started.link_id) {
            Ok(started)
        } else {
            Err(self.failed(
                &sent,
                ApiClientError::Decode("the approval page is not an HTTPS link".to_owned()),
                None,
            ))
        }
    }

    /// Reads the current status of a pending upstream link.
    pub async fn link_status(&self, id: &str) -> Result<LinkData, ApiClientError> {
        if !is_valid_id(id) {
            return Err(ApiClientError::Request("invalid link identifier"));
        }
        let request =
            ApiRequest::new(Method::Get, "/api/manage/link").with_query(format!("id={id}"));
        self.send_envelope::<LinkData>(request)
            .await
            .map(|envelope| envelope.data)
    }

    /// Polls `link_status` up to `max_polls` times using `wait` between attempts.
    pub async fn await_link_with<F, Fut>(
        &self,
        id: &str,
        max_polls: usize,
        mut wait: F,
    ) -> Result<LinkData, ApiClientError>
    where
        F: FnMut() -> Fut,
        Fut: Future<Output = ()>,
    {
        if !is_valid_id(id) {
            return Err(ApiClientError::Request("invalid link identifier"));
        }
        for _ in 0..max_polls {
            wait().await;
            let data = self.link_status(id).await?;
            if data.account.is_some() {
                return Ok(data);
            }
        }
        Err(ApiClientError::Expired)
    }

    /// Waits up to ten minutes in the browser for the user to approve a link upstream.
    pub async fn await_link(&self, id: &str) -> Result<LinkData, ApiClientError> {
        #[cfg(target_arch = "wasm32")]
        {
            self.await_link_with(id, MAX_LINK_POLLS, || {
                gloo_timers::future::TimeoutFuture::new(LINK_POLL_INTERVAL_MS)
            })
            .await
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.await_link_with(id, 1, || async {}).await
        }
    }
}

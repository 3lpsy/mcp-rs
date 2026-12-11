use std::rc::Rc;

use dioxus::prelude::*;
use mcp_apiclient::ApiClient;

use crate::transport::WebTransport;

pub type WebApiClient = ApiClient<WebTransport>;

/// Shared API client context. `Copy` because the handle is held inside a Dioxus `Signal`.
#[derive(Clone, Copy, PartialEq)]
pub struct ApiContext {
    client: Signal<Rc<WebApiClient>>,
}

impl ApiContext {
    pub(crate) fn new() -> Self {
        let client = Rc::new(ApiClient::new(WebTransport::same_origin()));
        Self {
            client: Signal::new(client),
        }
    }

    /// Returns the shared typed API client for reads, form actions and account linking.
    pub fn client(&self) -> Rc<WebApiClient> {
        self.client.read().clone()
    }
}

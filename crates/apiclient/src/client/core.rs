use mcp_wire_meta::Response as Envelope;
use serde::de::DeserializeOwned;

use crate::failure::Sent;
use crate::{ApiClientError, ApiRequest, HttpTransport, Transport};

/// Typed client of one MCP management server.
pub struct ApiClient<T = HttpTransport> {
    pub(crate) transport: T,
}

impl<T: Transport> ApiClient<T> {
    pub fn new(transport: T) -> Self {
        Self { transport }
    }

    pub(crate) async fn send_envelope<R: DeserializeOwned>(
        &self,
        request: ApiRequest,
    ) -> Result<Envelope<R>, ApiClientError> {
        let sent = Sent::of(&request);
        let response = match self.transport.send(request).await {
            Ok(response) => response,
            Err(error) => return Err(self.failed(&sent, error, None)),
        };
        if !(200..=299).contains(&response.status) {
            let error = ApiClientError::from_response(response.status, &response.body);
            return Err(self.failed(&sent, error, Some(&response.body)));
        }
        match serde_json::from_str::<Envelope<R>>(&response.body) {
            Ok(envelope) => Ok(envelope),
            Err(error) => Err(self.failed(
                &sent,
                ApiClientError::Decode(error.to_string()),
                Some(&response.body),
            )),
        }
    }

    /// Reports a failure once through the transport, then returns it.
    pub(crate) fn failed(
        &self,
        sent: &Sent,
        error: ApiClientError,
        body: Option<&str>,
    ) -> ApiClientError {
        self.transport.report(&sent.failure(&error, body));
        error
    }
}

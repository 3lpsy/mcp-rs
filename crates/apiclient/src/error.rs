use mcp_wire_meta::{ApiError, ErrorResponse};

/// Failure returned by [`crate::ApiClient`]. Monitoring receives the underlying detail;
/// [`Self::user_message`] maps every variant to fixed operator-facing text.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ApiClientError {
    /// The server answered with a structured API error envelope.
    #[error("{}", error.message)]
    Api { status: u16, error: ApiError },
    /// A non-2xx HTTP status without a structured error envelope.
    #[error("unexpected answer with status {0}")]
    Status(u16),
    /// No answer arrived (network error, rejected redirect, or deadline elapsed).
    #[error("request failed: {0}")]
    Transport(String),
    /// A 2xx answer whose body was not a valid envelope or failed post-decode checks.
    #[error("answer unusable: {0}")]
    Decode(String),
    /// Refused locally before sending: the caller passed an invalid identifier or parameter.
    #[error("{0}")]
    Request(&'static str),
    /// A polled upstream link approval expired before completing.
    #[error("upstream link approval expired")]
    Expired,
}

impl ApiClientError {
    /// Reads a non-2xx response: structured `ErrorResponse` when present, bare status otherwise.
    pub(crate) fn from_response(status: u16, body: &str) -> Self {
        match serde_json::from_str::<ErrorResponse>(body) {
            Ok(parsed) => Self::Api {
                status,
                error: parsed.error,
            },
            Err(_) => Self::Status(status),
        }
    }

    /// The HTTP status code when the server answered.
    pub fn status(&self) -> Option<u16> {
        match self {
            Self::Api { status, .. } | Self::Status(status) => Some(*status),
            _ => None,
        }
    }

    /// Fixed user-facing message that never leaks untrusted server or transport text.
    pub fn user_message(&self) -> &'static str {
        match self {
            Self::Request(_) => "Check the submitted values and try again.",
            Self::Expired => {
                "The record changed or the request expired. Reload this page to check its state."
            }
            _ => match self.status() {
                Some(401) => "Your session expired. Sign in again.",
                Some(403) => "You do not have access to this action.",
                Some(400 | 422) => "Check the submitted values and try again.",
                Some(409 | 410) => {
                    "The record changed or the request expired. Reload this page to check its state."
                }
                _ => {
                    "The server did not confirm this request. Reload to check its state before trying again."
                }
            },
        }
    }
}

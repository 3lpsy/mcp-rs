use mcp_apiclient::{ApiClientError, ApiFailure, ApiRequest, ApiResponse, Transport};
use mcp_webui_logging::{ClientError, ErrorKind, report_error};

/// Bound raw server error bodies before handing them to browser monitoring.
const MAX_BODY: usize = 2048;

/// Same-origin browser transport with monitoring error reporting.
pub struct WebTransport {
    http: Http,
}

impl WebTransport {
    pub fn same_origin() -> Self {
        Self {
            http: Http::same_origin(),
        }
    }
}

impl Transport for WebTransport {
    async fn send(&self, request: ApiRequest) -> Result<ApiResponse, ApiClientError> {
        self.http.send(request).await
    }

    fn report(&self, failure: &ApiFailure<'_>) {
        let url = failure.url();
        let message = failure.summary();
        let body = failure.body.map(|raw| truncate(raw, MAX_BODY));
        report_error(&ClientError {
            kind: error_kind(failure.kind()),
            target: module_path!(),
            message: &message,
            http_method: Some(failure.method.as_str()),
            http_status: failure.error.status(),
            url: Some(&url),
            server_error: body,
            file: None,
            line: None,
            column: None,
        });
    }
}

pub(crate) fn error_kind(kind: &str) -> ErrorKind {
    match kind {
        "server" => ErrorKind::Server,
        "transport" => ErrorKind::Transport,
        _ => ErrorKind::Local,
    }
}

pub(crate) fn truncate(text: &str, limit: usize) -> &str {
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(target_arch = "wasm32")]
use mcp_apiclient::HttpTransport as Http;

/// Host builds exist for pure-logic tests; browser requests have no origin there.
#[cfg(not(target_arch = "wasm32"))]
struct Http;

#[cfg(not(target_arch = "wasm32"))]
impl Http {
    fn same_origin() -> Self {
        Self
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Transport for Http {
    async fn send(&self, _request: ApiRequest) -> Result<ApiResponse, ApiClientError> {
        Err(ApiClientError::Transport(
            "the web client runs in a browser only".to_owned(),
        ))
    }
}

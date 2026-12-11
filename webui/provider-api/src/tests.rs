use mcp_apiclient::{ApiClientError, ApiRequest, Method, Transport};
use mcp_webui_logging::ErrorKind;

use crate::WebTransport;
use crate::transport::{error_kind, truncate};

#[test]
fn failure_kinds_and_utf8_truncation_stay_valid() {
    assert_eq!(error_kind("server"), ErrorKind::Server);
    assert_eq!(error_kind("transport"), ErrorKind::Transport);
    assert_eq!(error_kind("local"), ErrorKind::Local);

    let text = "abc€def";
    assert_eq!(truncate(text, 4), "abc");
    assert_eq!(truncate(text, 6), "abc€");
}

#[tokio::test]
async fn host_web_transport_refuses_requests() {
    let transport = WebTransport::same_origin();
    let error = transport
        .send(ApiRequest::new(Method::Get, "/api/manage/keys"))
        .await
        .unwrap_err();
    assert!(matches!(error, ApiClientError::Transport(_)));
}

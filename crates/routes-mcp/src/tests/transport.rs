use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use rmcp::{ServerHandler, model::ProtocolVersion};
use serde_json::json;
use std::borrow::Cow;
use tower::ServiceExt;

struct Simple;
impl ServerHandler for Simple {
    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(&[ProtocolVersion::V_2026_07_28])
    }
}

fn app() -> Router {
    crate::RpcRoutes::new("https://localhost".parse().unwrap(), Default::default())
        .endpoint(|| Simple)
}

fn post(method: &str, version: &str, body: Body) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri("/")
        .header("host", "localhost")
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .header("mcp-protocol-version", version)
        .header("mcp-method", method)
        .body(body)
        .unwrap()
}

pub(crate) fn meta() -> serde_json::Value {
    json!({"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}})
}

#[tokio::test]
async fn stateless_discovery_negotiates_only_the_supported_version() {
    let body = json!({"jsonrpc":"2.0","id":8,"method":"server/discover","params":{"_meta":meta()}});
    let mut req = post("server/discover", "2026-07-28", body.to_string().into());
    let response = app().oneshot(req).await.unwrap();
    assert_eq!(response.status(), 200);
    assert!(!response.headers().contains_key("mcp-session-id"));
    let value: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap();
    assert_eq!(value["id"], 8);
    assert_eq!(value["result"]["supportedVersions"], json!(["2026-07-28"]));
    for (method, version) in [
        ("initialize", "2025-11-25"),
        ("tools/list", "2025-11-25"),
        ("notifications/initialized", "2026-07-28"),
    ] {
        req = post(method, version, body.to_string().into());
        assert!(app().oneshot(req).await.unwrap().status().is_client_error());
    }
    req = post("server/discover", "2026-07-28", body.to_string().into());
    req.headers_mut()
        .insert("mcp-session-id", "old".parse().unwrap());
    assert!(app().oneshot(req).await.unwrap().status().is_client_error());
    req = post("tools/list", "2026-07-28", body.to_string().into());
    assert!(app().oneshot(req).await.unwrap().status().is_client_error());
}

#[tokio::test]
async fn streamed_request_body_is_bounded_before_decoding() {
    let limit = 16 * 1024 * 1024;
    let bytes = bytes::Bytes::from(vec![b' '; limit / 2 + 1]);
    let frames = [Ok::<_, std::convert::Infallible>(bytes.clone()), Ok(bytes)];
    let req = post(
        "server/discover",
        "2026-07-28",
        Body::from_stream(futures::stream::iter(frames)),
    );
    assert_eq!(app().oneshot(req).await.unwrap().status(), 413);
}

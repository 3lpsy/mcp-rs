use super::client::get_api;
use super::status::get_flags;
use crate::server::Config;
use serde_json::json;
use std::sync::Arc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn config(upstream: &MockServer, allow_config: bool) -> Arc<Config> {
    Arc::new(Config {
        base_url: upstream.uri(),
        client: mcp_transport_client::http_client(),
        query_timeout: "30s".into(),
        query_timeout_sec: 30.0,
        max_series: 10000,
        max_response_bytes: 65536,
        allow_config,
    })
}

#[tokio::test]
async fn oversized_response_errors_instead_of_buffering() {
    let upstream = MockServer::start().await;
    let series = vec![json!({"job": "x".repeat(1024)}); 128];
    Mock::given(method("GET"))
        .and(path("/api/v1/series"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"status":"success","data":series})),
        )
        .mount(&upstream)
        .await;
    let Err(error) = get_api(&config(&upstream, false), "/api/v1/series", &[]).await else {
        panic!("oversized response accepted");
    };
    assert_eq!(error.error_type, "upstream_too_large");
}

#[tokio::test]
async fn flags_need_allow_config() {
    let upstream = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/status/flags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({"status":"success","data":{"web.external-url":"https://metrics.example"}}),
        ))
        .mount(&upstream)
        .await;
    let text = |r: rmcp::model::CallToolResult| r.content[0].as_text().unwrap().text.clone();
    let refused = text(get_flags(&config(&upstream, false)).await.unwrap());
    assert!(refused.contains("allow_config"), "{refused}");
    let allowed = text(get_flags(&config(&upstream, true)).await.unwrap());
    assert!(allowed.contains("web.external-url"), "{allowed}");
}

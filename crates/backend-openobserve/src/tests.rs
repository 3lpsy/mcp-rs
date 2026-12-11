use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue};
use rmcp::model::CallToolResult;
use serde_json::{Value, json};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_partial_json, header, method, path, query_param},
};

use crate::{client::Upstream, config::Config, metadata, tools, types::SearchArgs};

fn config(mock: &MockServer, max_bytes: usize) -> Config {
    let mut headers = HeaderMap::new();
    headers.insert(
        AUTHORIZATION,
        HeaderValue::from_static("Basic dXNlcjp1cHN0cmVhbS1wYXNz"),
    );
    let client = mcp_transport_client::http_client_builder()
        .no_proxy()
        .default_headers(headers)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    Config {
        organization: "default".into(),
        max_rows: 1000,
        timeout_seconds: 60,
        upstream: Upstream::new(
            mock.uri().parse().unwrap(),
            client,
            max_bytes,
            vec!["upstream-pass".into(), "dXNlcjp1cHN0cmVhbS1wYXNz".into()],
        ),
    }
}

fn result_json(result: CallToolResult) -> Value {
    serde_json::from_str(&result.content[0].as_text().unwrap().text).unwrap()
}

fn search(sql: &str) -> SearchArgs {
    serde_json::from_value(
        json!({"sql": sql, "start_time": 0, "end_time": 1_800_000_000_000_000i64,
        "limit": 123, "organization": "another-org"}),
    )
    .unwrap()
}

#[tokio::test]
async fn advanced_reads_keep_all_orgs_streams_history_and_partial_results() {
    let mock = MockServer::start().await;
    let sql = "WITH sessions AS (SELECT session_id FROM _rumdata) SELECT count(*) FROM sessions JOIN pods ON true";
    Mock::given(method("POST"))
        .and(path("/api/another-org/_search"))
        .and(header("Authorization", "Basic dXNlcjp1cHN0cmVhbS1wYXNz"))
        .and(query_param("type", "logs"))
        .and(body_partial_json(
            json!({"query": {"sql": sql, "start_time": 0, "size": 123}}),
        ))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"hits": [{"count": 12}], "is_partial": true, "total": 200})),
        )
        .expect(1)
        .mount(&mock)
        .await;
    let result = result_json(
        tools::search(&config(&mock, 4096), search(sql))
            .await
            .unwrap(),
    );
    assert_eq!(result["hits"][0]["count"], 12);
    assert_eq!(result["is_partial"], true);
    assert_eq!(result["total"], 200);
}

#[tokio::test]
async fn mutation_queries_are_refused_before_any_upstream_request() {
    let mock = MockServer::start().await;
    for sql in [
        "DELETE FROM pods",
        "COPY pods TO '/tmp/data'",
        "SELECT * INTO p FROM pods",
        "WITH d AS (DELETE FROM pods RETURNING *) SELECT * FROM d",
        "SELECT 1; DROP TABLE pods",
    ] {
        assert!(
            tools::search(&config(&mock, 4096), search(sql))
                .await
                .is_err()
        );
    }
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn configuration_reads_redact_credentials_and_preserve_operational_fields() {
    let mock = MockServer::start().await;
    Mock::given(method("GET")).and(path("/api/default/alerts/destinations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([{
            "name": "paging", "url": "https://user:url-password@alerts.example/notify?api-key=url-secret&channel=ops", "headers": {"X-Custom-Auth": "hidden"},
            "nested": {"token": "hidden", "password": "hidden", "tokenizer":"unicode", "password_policy":{"min_length":12}}, "description": "Do not echo upstream-pass"}])))
        .expect(1).mount(&mock).await;
    let args = serde_json::from_value(json!({"resource": "destinations"})).unwrap();
    let result = result_json(metadata::read(&config(&mock, 4096), args).await.unwrap());
    assert_eq!(result[0]["name"], "paging");
    assert_eq!(result[0]["headers"], "[redacted]");
    assert_eq!(result[0]["nested"]["token"], "[redacted]");
    assert_eq!(result[0]["nested"]["tokenizer"], "unicode");
    assert_eq!(result[0]["nested"]["password_policy"]["min_length"], 12);
    assert!(!result.to_string().contains("url-password"));
    assert!(!result.to_string().contains("url-secret"));
    assert!(result[0]["url"].as_str().unwrap().contains("channel=ops"));
    assert!(!result.to_string().contains("hidden"));
    assert!(!result.to_string().contains("upstream-pass"));
}

#[tokio::test]
async fn plain_text_key_value_reads_remain_available_without_json_coercion() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/default/kv/feature"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/plain; charset=utf-8")
                .set_body_string("enabled"),
        )
        .expect(1)
        .mount(&mock)
        .await;
    let args =
        serde_json::from_value(json!({"resource":"key_value","identifier":"feature"})).unwrap();
    assert_eq!(
        result_json(metadata::read(&config(&mock, 4096), args).await.unwrap()),
        "enabled"
    );
}

#[tokio::test]
async fn named_setting_credentials_are_redacted_without_hiding_policy_settings() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/default/settings/v2"))
        .and(query_param("user_id", "another-user@example.org"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {"setting_key":"provider.api_key","setting_value":"write-credential"},
            {"key":"password","value":"another-credential"},
            {"setting_key":"password_policy","setting_value":{"min_length":12}},
            {"setting_key":"tokenizer","setting_value":"unicode"}
        ])))
        .expect(1)
        .mount(&mock)
        .await;
    let args = serde_json::from_value(
        json!({"resource":"system_settings","user_id":"another-user@example.org"}),
    )
    .unwrap();
    let result = result_json(metadata::read(&config(&mock, 4096), args).await.unwrap());
    assert_eq!(result[0]["setting_value"], "[redacted]");
    assert_eq!(result[1]["value"], "[redacted]");
    assert_eq!(result[2]["setting_value"]["min_length"], 12);
    assert_eq!(result[3]["setting_value"], "unicode");
}

#[tokio::test]
async fn metadata_names_cannot_be_used_as_routes_or_mutating_operations() {
    let mock = MockServer::start().await;
    for resource in [
        "delete_stream",
        "trigger_alert",
        "mcp",
        "passcode",
        "rumtoken",
        "ingestion_tokens",
        "organization_settings",
        "arbitrary_http",
    ] {
        assert!(serde_json::from_value::<metadata::Args>(json!({"resource":resource})).is_err());
    }
    for id in ["..", "../rumtoken", "%2e%2e", "x/../../users", "x\\users"] {
        let args =
            serde_json::from_value(json!({"resource":"dashboard", "identifier":id})).unwrap();
        assert!(metadata::read(&config(&mock, 4096), args).await.is_err());
    }
    let args =
        serde_json::from_value(json!({"resource":"alerts", "organization":"../default"})).unwrap();
    assert!(metadata::read(&config(&mock, 4096), args).await.is_err());
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn upstream_errors_do_not_echo_credentials_or_response_bodies() {
    for (status, body) in [
        (
            401,
            json!({"error":"Basic dXNlcjp1cHN0cmVhbS1wYXNz upstream-pass"}),
        ),
        (200, json!({"status":"error", "error":"upstream-pass"})),
    ] {
        let mock = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(status).set_body_json(body))
            .mount(&mock)
            .await;
        let error = tools::search(&config(&mock, 4096), search("SELECT * FROM pods"))
            .await
            .unwrap_err();
        assert!(!error.message.contains("upstream-pass"));
        assert!(!error.message.contains("dXNlc"));
    }
}

#[tokio::test]
async fn redirects_cannot_forward_upstream_credentials_to_another_origin() {
    let destination = MockServer::start().await;
    let origin = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(307).insert_header("location", destination.uri()))
        .mount(&origin)
        .await;
    assert!(
        tools::search(&config(&origin, 4096), search("SELECT * FROM pods"))
            .await
            .is_err()
    );
    assert!(destination.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn response_limits_fail_explicitly_without_silently_truncating_data() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"hits": ["x".repeat(1024)]})))
        .mount(&mock)
        .await;
    let error = tools::search(&config(&mock, 128), search("SELECT * FROM pods"))
        .await
        .unwrap_err();
    assert!(error.message.contains("max_response_bytes"));
}

#[tokio::test]
async fn read_metadata_uses_reviewed_v2_routes_and_pagination() {
    for (resource, id, expected) in [
        ("alerts", None, "/api/v2/default/alerts"),
        (
            "incident",
            Some("i1"),
            "/api/v2/default/alerts/incidents/i1",
        ),
        ("system_settings", None, "/api/default/settings/v2"),
        (
            "folder",
            Some("f1"),
            "/api/v2/default/folders/dashboards/f1",
        ),
    ] {
        let mock = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(expected))
            .and(query_param("limit", "100"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data":[]})))
            .expect(1)
            .mount(&mock)
            .await;
        let args = serde_json::from_value(json!({"resource":resource,"identifier":id})).unwrap();
        metadata::read(&config(&mock, 4096), args).await.unwrap();
    }
}

#[test]
fn catalog_contains_only_read_tools() {
    let tools = crate::server::definitions();
    assert_eq!(tools.len(), 10);
    for tool in tools {
        assert_eq!(
            tool.annotations.as_ref().and_then(|a| a.read_only_hint),
            Some(true)
        );
        assert_ne!(tool.name.as_ref(), "tools_call");
    }
}

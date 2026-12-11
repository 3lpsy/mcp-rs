use crate::common::*;

#[tokio::test]
async fn lists_tools_and_calls_get_current_time() {
    let api_key = "time-key";
    let srv = start(
        "time",
        api_key,
        serde_json::json!({"default_timezone":"UTC"}),
    )
    .await
    .expect("spawn");
    let client = discover(&srv).await.expect("init");
    let tools = tools_list(&srv, &client).await.expect("list");
    let names: Vec<String> = tools
        .pointer("/result/tools")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|t| t.get("name").and_then(|n| n.as_str()).map(String::from))
                .collect()
        })
        .unwrap_or_default();
    assert!(names.iter().any(|n| n == "get_current_time"));
    assert!(names.iter().any(|n| n == "convert_time"));

    let r = call_tool(
        &srv,
        &client,
        "get_current_time",
        serde_json::json!({"timezone": "UTC"}),
    )
    .await
    .expect("call");
    assert!(
        r.pointer("/result/content").is_some(),
        "missing content: {r}"
    );
}

#[tokio::test]
async fn rejects_missing_bearer() {
    let api_key = "time-key";
    let srv = start(
        "time",
        api_key,
        serde_json::json!({"default_timezone":"UTC"}),
    )
    .await
    .expect("spawn");
    let client = mcp_transport_client::http_client();
    let resp = client
        .post(format!("http://127.0.0.1:{}/mcp-time/", srv.port))
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .body(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#)
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status().as_u16(), 401);
}

#[tokio::test]
async fn api_key_query_remains_usable_for_scripted_clients() -> anyhow::Result<()> {
    let server = start("time", "fixture-key", serde_json::json!({})).await?;
    let client = mcp_transport_client::http_client_builder()
        .no_proxy()
        .build()?;
    let request = || {
        client.post(format!("http://127.0.0.1:{}/mcp?api_key=fixture-key",server.port))
        .header("accept","application/json, text/event-stream").header("mcp-protocol-version","2026-07-28")
        .header("mcp-method","tools/list").json(&serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}}}))
    };
    let result: serde_json::Value = request().send().await?.error_for_status()?.json().await?;
    assert!(result["result"]["tools"].is_array());
    assert_eq!(
        request().bearer_auth("fixture-key").send().await?.status(),
        401
    );
    Ok(())
}

use super::Server;
use anyhow::{Result, ensure};
use serde_json::{Value, json};

async fn request(
    server: &Server,
    key: &str,
    client: &reqwest::Client,
    method: &str,
    mut params: Value,
) -> Result<Value> {
    const VERSION: &str = "2026-07-28";
    params["_meta"] = json!({"io.modelcontextprotocol/protocolVersion":VERSION,"io.modelcontextprotocol/clientCapabilities":{}});
    let mut request = client
        .post(&server.route)
        .bearer_auth(key)
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", VERSION)
        .header("Mcp-Method", method);
    if let Some(name) = params["name"].as_str() {
        request = request.header("Mcp-Name", name);
    }
    let response = request
        .json(&json!({"jsonrpc":"2.0","id":7,"method":method,"params":params}))
        .send()
        .await?;
    let status = response.status();
    let value: Value = response.json().await?;
    ensure!(
        value["id"] == 7 && (status.is_success() || value["error"].is_object()),
        "unexpected MCP response {status}"
    );
    Ok(value)
}

pub async fn discover(s: &Server) -> Result<reqwest::Client> {
    discover_with(s, &s.key).await
}
pub async fn discover_with(s: &Server, key: &str) -> Result<reqwest::Client> {
    let client = mcp_transport_client::http_client_builder()
        .no_proxy()
        .build()?;
    let response = request(s, key, &client, "server/discover", json!({})).await?;
    ensure!(
        response["result"]["supportedVersions"] == json!(["2026-07-28"]),
        "discovery failed: {response}"
    );
    Ok(client)
}
pub async fn tools_list(s: &Server, c: &reqwest::Client) -> Result<Value> {
    request(s, &s.key, c, "tools/list", json!({})).await
}
pub async fn call_tool(s: &Server, c: &reqwest::Client, name: &str, args: Value) -> Result<Value> {
    call_tool_with(s, &s.key, c, name, args).await
}
pub async fn call_tool_with(
    s: &Server,
    key: &str,
    c: &reqwest::Client,
    name: &str,
    args: Value,
) -> Result<Value> {
    request(
        s,
        key,
        c,
        "tools/call",
        json!({"name":name,"arguments":args}),
    )
    .await
}
pub fn extract_text(value: &Value) -> String {
    value
        .pointer("/result/content/0/text")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

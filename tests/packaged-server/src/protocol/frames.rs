use anyhow::{Context, ensure};
use serde_json::{Value, json};

pub(super) const VERSION: &str = "2026-07-28";

pub(super) fn frame(method: &str, mut params: Value, id: u64) -> Value {
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion":VERSION,
        "io.modelcontextprotocol/clientCapabilities":{},
        "io.modelcontextprotocol/clientInfo":{"name":"runtime-check","version":"1"}
    });
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
}
pub(super) fn ensure_tools(result: &Value, backend: &str) -> anyhow::Result<()> {
    let expected = match backend {
        "filesystem" => "read_file",
        "k8s" => "pods_list",
        "litellm" => "list_my_keys",
        "memory" => "read_graph",
        "openobserve" => "list_streams",
        "prometheus" => "execute_query",
        "searxng" => "search",
        "time" => "get_current_time",
        _ => anyhow::bail!("unknown fixture backend"),
    };
    let tools = result
        .get("tools")
        .and_then(Value::as_array)
        .filter(|tools| !tools.is_empty())
        .context("server advertised no tools")?;
    ensure!(
        tools
            .iter()
            .any(|tool| tool.get("name").and_then(Value::as_str) == Some(expected)),
        "server tools do not match the selected backend"
    );
    Ok(())
}
pub(super) fn decode(bytes: &[u8], id: u64) -> anyhow::Result<Value> {
    let text = std::str::from_utf8(bytes).context("fixture response encoding")?;
    let text = if text.trim_start().starts_with('{') {
        text
    } else {
        text.lines()
            .find_map(|line| line.strip_prefix("data:"))
            .context("MCP response has no data event")?
            .trim()
    };
    let value: Value = serde_json::from_str(text).context("invalid MCP response JSON")?;
    ensure!(
        value.get("jsonrpc").and_then(Value::as_str) == Some("2.0")
            && value.get("id").and_then(Value::as_u64) == Some(id)
            && value.get("error").is_none(),
        "MCP response protocol, identity or error differs"
    );
    value
        .get("result")
        .cloned()
        .context("MCP response result missing")
}

use crate::server::Config;
use mcp_backend_shared::errors::tool_invalid;
use mcp_trace_context::{Operation, Unit};
use mcp_transport_client::{Exchange, Peer, exchange};
use rmcp::ErrorData;
use serde_json::Value;
use std::sync::Arc;

pub(super) async fn get_json(
    cfg: &Arc<Config>,
    path: &str,
    params: &[(String, String)],
) -> Result<Value, ErrorData> {
    let mut url = format!("{}{}", cfg.base_url, path);
    let qs = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(params.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .finish();
    if !qs.is_empty() {
        url.push('?');
        url.push_str(&qs);
    }
    let answered = exchange(
        Unit::new(Operation::LitellmRequest).with_backend("litellm"),
        cfg.client.get(&url),
        Peer::HostAndPath,
        |resp| read_json(resp, path),
    )
    .await;
    match answered {
        Ok(value) => Ok(value),
        Err(Exchange::Read(error)) => Err(error),
        Err(Exchange::Unsent(e)) if e.is_timeout() => Err(tool_invalid(format!(
            "LiteLLM timed out — the proxy may be slow or the route to it is down ({e})"
        ))),
        Err(Exchange::Unsent(e)) => Err(tool_invalid(format!(
            "LiteLLM unreachable ({e}) — check litellm.url and network reachability"
        ))),
    }
}

/// The answer's status, then its JSON body, inside the outbound unit.
async fn read_json(resp: reqwest::Response, path: &str) -> Result<Value, ErrorData> {
    let status = resp.status();
    if status.as_u16() == 401 {
        return Err(tool_invalid(
            "LiteLLM returned 401 — master key rejected. The MCP's master key is invalid or rotated.",
        ));
    }
    if status.as_u16() == 403 {
        return Err(tool_invalid(
            "LiteLLM returned 403 — master key lacks permission for this route (unexpected)",
        ));
    }
    if status.as_u16() == 404 {
        return Err(tool_invalid(format!(
            "LiteLLM returned 404 for {path} — endpoint not available on this proxy version"
        )));
    }
    if !status.is_success() {
        return Err(tool_invalid(format!(
            "LiteLLM returned HTTP {}",
            status.as_u16()
        )));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| tool_invalid(format!("LiteLLM returned non-JSON response: {e}")))
}

pub(super) async fn paginate_spend(
    cfg: &Arc<Config>,
    key_hash: &str,
    start: &str,
    end: &str,
    cap: usize,
) -> Result<(Vec<Value>, usize, bool), ErrorData> {
    let mut rows: Vec<Value> = Vec::new();
    let mut page = 1usize;
    let page_size = 100usize;
    let mut upstream_total = 0usize;
    loop {
        let params = vec![
            ("api_key".into(), key_hash.into()),
            ("start_date".into(), start.into()),
            ("end_date".into(), end.into()),
            ("page".into(), page.to_string()),
            ("page_size".into(), page_size.to_string()),
        ];
        let data = get_json(cfg, "/spend/logs/v2", &params).await?;
        let obj = data
            .as_object()
            .ok_or_else(|| tool_invalid("LiteLLM /spend/logs/v2 returned unexpected shape"))?;
        let batch = obj
            .get("data")
            .and_then(|v| v.as_array())
            .ok_or_else(|| tool_invalid("LiteLLM /spend/logs/v2 returned unexpected shape"))?
            .clone();
        if let Some(t) = obj.get("total").and_then(|v| v.as_u64()) {
            upstream_total = t as usize;
        }
        rows.extend(batch.iter().cloned());
        if batch.is_empty() {
            break;
        }
        if rows.len() >= cap {
            break;
        }
        if upstream_total > 0 && rows.len() >= upstream_total {
            break;
        }
        if let Some(tp) = obj.get("total_pages").and_then(|v| v.as_u64())
            && page as u64 >= tp
        {
            break;
        }
        page += 1;
    }
    if upstream_total == 0 {
        upstream_total = rows.len();
    }
    let truncated = upstream_total > cap && rows.len() >= cap;
    rows.truncate(cap);
    Ok((rows, upstream_total, truncated))
}

use super::client::{PromError, err_validation, get_api, json_err, read_capped};
use super::limits::capped_limit;
use crate::server::Config;
use mcp_backend_shared::json_result;
use mcp_trace_context::{Operation, Unit};
use mcp_transport_client::{Exchange, Peer, exchange};
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetTsdbStatsArgs {
    #[serde(default)]
    pub limit: Option<usize>,
}

pub async fn get_build_info(cfg: &Arc<Config>) -> Result<CallToolResult, ErrorData> {
    let res = get_api(cfg, "/api/v1/status/buildinfo", &[]).await;
    let ok = match res {
        Ok(r) => r,
        Err(e) => return json_err(&e),
    };
    let obj = match ok.data {
        Value::Object(o) => o,
        _ => return json_err(&err_validation("unexpected /status/buildinfo shape")),
    };
    let pick = |k: &str| obj.get(k).cloned().unwrap_or(json!(""));
    json_result(&json!({
        "version": pick("version"),
        "revision": pick("revision"),
        "branch": pick("branch"),
        "buildUser": pick("buildUser"),
        "buildDate": pick("buildDate"),
        "goVersion": pick("goVersion"),
    }))
}

pub async fn get_runtime_info(cfg: &Arc<Config>) -> Result<CallToolResult, ErrorData> {
    let res = get_api(cfg, "/api/v1/status/runtimeinfo", &[]).await;
    let ok = match res {
        Ok(r) => r,
        Err(e) => return json_err(&e),
    };
    json_result(&ok.data)
}

pub async fn get_flags(cfg: &Arc<Config>) -> Result<CallToolResult, ErrorData> {
    if let Err(e) = ensure_config_allowed(cfg, "get_flags") {
        return json_err(&e);
    }
    let res = get_api(cfg, "/api/v1/status/flags", &[]).await;
    let ok = match res {
        Ok(r) => r,
        Err(e) => return json_err(&e),
    };
    let obj = match ok.data {
        Value::Object(o) => o,
        _ => return json_err(&err_validation("unexpected /status/flags shape")),
    };
    json_result(&json!({ "flags": obj }))
}

pub async fn get_config(cfg: &Arc<Config>) -> Result<CallToolResult, ErrorData> {
    if let Err(e) = ensure_config_allowed(cfg, "get_config") {
        return json_err(&e);
    }
    let res = get_api(cfg, "/api/v1/status/config", &[]).await;
    let ok = match res {
        Ok(r) => r,
        Err(e) => return json_err(&e),
    };
    let obj = match ok.data {
        Value::Object(o) => o,
        _ => return json_err(&err_validation("unexpected /status/config shape")),
    };
    let yaml = obj
        .get("yaml")
        .and_then(|v| v.as_str())
        .ok_or(())
        .map_err(|_| ErrorData::internal_error("config missing yaml field", None))?;
    json_result(&json!({ "yaml": yaml }))
}

/// Flags and config reveal upstream paths, URLs and remote endpoints, so both need `allow_config`.
fn ensure_config_allowed(cfg: &Config, tool: &str) -> Result<(), PromError> {
    if cfg.allow_config {
        return Ok(());
    }
    Err(err_validation(format!(
        "{tool} is disabled on this MCP server (set allow_config=true to enable)."
    )))
}

pub async fn get_tsdb_stats(
    cfg: &Arc<Config>,
    args: GetTsdbStatsArgs,
) -> Result<CallToolResult, ErrorData> {
    let mut params: Vec<(String, String)> = Vec::new();
    if let Some(l) = args.limit {
        params.push(("limit".into(), capped_limit(cfg, Some(l)).to_string()));
    }
    let res = get_api(cfg, "/api/v1/status/tsdb", &params).await;
    let ok = match res {
        Ok(r) => r,
        Err(e) => return json_err(&e),
    };
    json_result(&ok.data)
}

pub async fn check_ready(cfg: &Arc<Config>) -> Result<CallToolResult, ErrorData> {
    let url = format!("{}/-/ready", cfg.base_url);
    let max = cfg.max_response_bytes;
    let answered = exchange(
        Unit::new(Operation::PrometheusRequest).with_backend("prometheus"),
        cfg.client.get(&url),
        Peer::HostAndPath,
        |r| async move {
            let status = r.status().as_u16();
            let message = read_capped(r, max)
                .await
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default();
            Ok::<_, PromError>((status, message))
        },
    )
    .await;
    match answered {
        Ok((status, message)) => {
            let message = message.trim().chars().take(512).collect::<String>();
            json_result(&json!({
                "ready": status == 200,
                "status": status,
                "message": message,
            }))
        }
        Err(Exchange::Read(e)) => json_err(&e),
        Err(Exchange::Unsent(e)) => json_err(&super::client::unsent(&e)),
    }
}

use super::client::{PromError, err_validation, get_api, json_err};
use super::limits::{
    MAX_MATCH_TARGET_CHARS, MAX_METRIC_CHARS, capped_metadata_limit, check_str_len, truncate_list,
};
use crate::server::Config;
use mcp_backend_shared::json_result;
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetMetricMetadataArgs {
    #[serde(default)]
    pub metric: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetTargetsArgs {
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub include_discovered: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetTargetsMetadataArgs {
    #[serde(default)]
    pub match_target: Option<String>,
    #[serde(default)]
    pub metric: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

const TARGET_SLIM_FIELDS: &[&str] = &[
    "labels",
    "scrapePool",
    "scrapeUrl",
    "health",
    "lastError",
    "lastScrape",
    "lastScrapeDuration",
    "scrapeInterval",
    "scrapeTimeout",
];

pub async fn get_metric_metadata(
    cfg: &Arc<Config>,
    args: GetMetricMetadataArgs,
) -> Result<CallToolResult, ErrorData> {
    if let Some(m) = args.metric.as_deref()
        && let Err(e) = check_str_len(m, "metric", MAX_METRIC_CHARS)
    {
        return json_err(&e);
    }
    let mut params: Vec<(String, String)> = vec![(
        "limit".into(),
        capped_metadata_limit(cfg, args.limit).to_string(),
    )];
    if let Some(m) = args.metric {
        params.push(("metric".into(), m));
    }
    let res = get_api(cfg, "/api/v1/metadata", &params).await;
    let ok = match res {
        Ok(r) => r,
        Err(e) => return json_err(&e),
    };
    let map = match ok.data {
        Value::Object(o) => o,
        _ => {
            return json_err(&PromError {
                error: "unexpected /metadata shape".into(),
                error_type: "upstream_json",
                status: None,
                warnings: ok.warnings,
            });
        }
    };
    json_result(&json!({ "metadata": map }))
}

pub async fn get_targets(
    cfg: &Arc<Config>,
    args: GetTargetsArgs,
) -> Result<CallToolResult, ErrorData> {
    let mut params: Vec<(String, String)> = Vec::new();
    if let Some(s) = args.state.as_deref() {
        if !matches!(s, "active" | "dropped" | "any") {
            return json_err(&err_validation(format!("invalid state: {s:?}")));
        }
        params.push(("state".into(), s.into()));
    }
    let res = get_api(cfg, "/api/v1/targets", &params).await;
    let ok = match res {
        Ok(r) => r,
        Err(e) => return json_err(&e),
    };
    let obj = match ok.data {
        Value::Object(o) => o,
        _ => {
            return json_err(&PromError {
                error: "unexpected /targets shape".into(),
                error_type: "upstream_json",
                status: None,
                warnings: ok.warnings,
            });
        }
    };
    let active = match obj.get("activeTargets") {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    let dropped = match obj.get("droppedTargets") {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    let (active, dropped) = if args.include_discovered {
        (active, dropped)
    } else {
        (
            active.into_iter().map(slim_target).collect(),
            dropped.into_iter().map(slim_target).collect(),
        )
    };
    json_result(&json!({ "active": active, "dropped": dropped }))
}

fn slim_target(v: Value) -> Value {
    if let Value::Object(map) = v {
        let mut keep = serde_json::Map::new();
        for (k, val) in map {
            if TARGET_SLIM_FIELDS.contains(&k.as_str()) {
                keep.insert(k, val);
            }
        }
        Value::Object(keep)
    } else {
        v
    }
}

pub async fn get_targets_metadata(
    cfg: &Arc<Config>,
    args: GetTargetsMetadataArgs,
) -> Result<CallToolResult, ErrorData> {
    if let Some(m) = args.match_target.as_deref()
        && let Err(e) = check_str_len(m, "match_target", MAX_MATCH_TARGET_CHARS)
    {
        return json_err(&e);
    }
    if let Some(m) = args.metric.as_deref()
        && let Err(e) = check_str_len(m, "metric", MAX_METRIC_CHARS)
    {
        return json_err(&e);
    }
    let cap = capped_metadata_limit(cfg, args.limit);
    let mut params: Vec<(String, String)> = vec![("limit".into(), cap.to_string())];
    if let Some(m) = args.match_target {
        params.push(("match_target".into(), m));
    }
    if let Some(m) = args.metric {
        params.push(("metric".into(), m));
    }
    let res = get_api(cfg, "/api/v1/targets/metadata", &params).await;
    let ok = match res {
        Ok(r) => r,
        Err(e) => return json_err(&e),
    };
    let mut arr = match ok.data {
        Value::Array(a) => a,
        _ => {
            return json_err(&PromError {
                error: "unexpected /targets/metadata shape".into(),
                error_type: "upstream_json",
                status: None,
                warnings: ok.warnings,
            });
        }
    };
    let total = arr.len();
    let truncated = truncate_list(&mut arr, cap);
    json_result(&json!({
        "metadata": arr,
        "series_count": total,
        "truncated": truncated,
    }))
}

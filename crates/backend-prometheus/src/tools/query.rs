use super::client::{PromError, err_validation, get_api, json_err};
use super::limits::{
    MAX_QUERY_CHARS, capped_limit, capped_query_timeout, check_str_len, truncate_list,
};
use crate::server::Config;
use crate::validate;
use mcp_backend_shared::json_result;
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ExecuteQueryArgs {
    pub query: String,
    #[serde(default)]
    pub time: Option<String>,
    #[serde(default)]
    pub timeout: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ExecuteRangeQueryArgs {
    pub query: String,
    pub start: String,
    pub end: String,
    pub step: String,
    #[serde(default)]
    pub timeout: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QueryExemplarsArgs {
    pub query: String,
    pub start: String,
    pub end: String,
    #[serde(default)]
    pub limit: Option<usize>,
}

pub async fn execute_query(
    cfg: &Arc<Config>,
    args: ExecuteQueryArgs,
) -> Result<CallToolResult, ErrorData> {
    if args.query.is_empty() {
        return json_err(&err_validation("query must be non-empty"));
    }
    if let Err(e) = check_str_len(&args.query, "query", MAX_QUERY_CHARS) {
        return json_err(&e);
    }
    let mut params: Vec<(String, String)> = vec![("query".into(), args.query.clone())];
    if let Some(t) = &args.time {
        if let Err(e) = validate::validate_time(t) {
            return json_err(&err_validation(e));
        }
        params.push(("time".into(), t.clone()));
    }
    if let Some(t) = &args.timeout
        && let Err(e) = validate::validate_step(t)
    {
        return json_err(&err_validation(format!("timeout: {e}")));
    }
    params.push((
        "timeout".into(),
        capped_query_timeout(cfg, args.timeout.as_deref()),
    ));
    params.push(("limit".into(), capped_limit(cfg, args.limit).to_string()));

    let res = get_api(cfg, "/api/v1/query", &params).await;
    let ok = match res {
        Ok(r) => r,
        Err(e) => return json_err(&e),
    };
    let mut data = ok.data;
    let Some(obj) = data.as_object_mut() else {
        return json_err(&PromError {
            error: "unexpected /query shape".into(),
            error_type: "upstream_json",
            status: None,
            warnings: ok.warnings,
        });
    };
    let mut result_arr = match obj.remove("result") {
        Some(Value::Array(a)) => a,
        _ => Vec::new(),
    };
    let is_series = result_arr.iter().all(|x| x.is_object());
    let series_count = if is_series { result_arr.len() } else { 1 };
    let truncated = if is_series {
        truncate_list(&mut result_arr, capped_limit(cfg, args.limit))
    } else {
        false
    };

    json_result(&json!({
        "resultType": obj.get("resultType").cloned().unwrap_or(json!("vector")),
        "result": result_arr,
        "stats": obj.get("stats").cloned(),
        "warnings": ok.warnings,
        "series_count": series_count,
        "truncated": truncated,
    }))
}

pub async fn execute_range_query(
    cfg: &Arc<Config>,
    args: ExecuteRangeQueryArgs,
) -> Result<CallToolResult, ErrorData> {
    if args.query.is_empty() {
        return json_err(&err_validation("query must be non-empty"));
    }
    if let Err(e) = check_str_len(&args.query, "query", MAX_QUERY_CHARS) {
        return json_err(&e);
    }
    if let Err(e) = validate::validate_time(&args.start) {
        return json_err(&err_validation(e));
    }
    if let Err(e) = validate::validate_time(&args.end) {
        return json_err(&err_validation(e));
    }
    if let Err(e) = validate::validate_step(&args.step) {
        return json_err(&err_validation(e));
    }
    if let Some(t) = &args.timeout
        && let Err(e) = validate::validate_step(t)
    {
        return json_err(&err_validation(format!("timeout: {e}")));
    }
    let params: Vec<(String, String)> = vec![
        ("query".into(), args.query.clone()),
        ("start".into(), args.start.clone()),
        ("end".into(), args.end.clone()),
        ("step".into(), args.step.clone()),
        (
            "timeout".into(),
            capped_query_timeout(cfg, args.timeout.as_deref()),
        ),
        ("limit".into(), capped_limit(cfg, args.limit).to_string()),
    ];

    let res = get_api(cfg, "/api/v1/query_range", &params).await;
    let ok = match res {
        Ok(r) => r,
        Err(e) => return json_err(&e),
    };
    let mut data = ok.data;
    let Some(obj) = data.as_object_mut() else {
        return json_err(&PromError {
            error: "unexpected /query_range shape".into(),
            error_type: "upstream_json",
            status: None,
            warnings: ok.warnings,
        });
    };
    let mut result_arr = match obj.remove("result") {
        Some(Value::Array(a)) => a,
        _ => Vec::new(),
    };
    let is_series = result_arr.iter().all(|x| x.is_object());
    let series_count = if is_series { result_arr.len() } else { 1 };
    let truncated = if is_series {
        truncate_list(&mut result_arr, capped_limit(cfg, args.limit))
    } else {
        false
    };

    json_result(&json!({
        "resultType": obj.get("resultType").cloned().unwrap_or(json!("matrix")),
        "result": result_arr,
        "stats": obj.get("stats").cloned(),
        "warnings": ok.warnings,
        "series_count": series_count,
        "truncated": truncated,
    }))
}

pub async fn query_exemplars(
    cfg: &Arc<Config>,
    args: QueryExemplarsArgs,
) -> Result<CallToolResult, ErrorData> {
    if args.query.is_empty() {
        return json_err(&err_validation("query must be non-empty"));
    }
    if let Err(e) = check_str_len(&args.query, "query", MAX_QUERY_CHARS) {
        return json_err(&e);
    }
    if let Err(e) = validate::validate_time(&args.start) {
        return json_err(&err_validation(e));
    }
    if let Err(e) = validate::validate_time(&args.end) {
        return json_err(&err_validation(e));
    }
    let params: Vec<(String, String)> = vec![
        ("query".into(), args.query),
        ("start".into(), args.start),
        ("end".into(), args.end),
    ];
    let res = get_api(cfg, "/api/v1/query_exemplars", &params).await;
    let ok = match res {
        Ok(r) => r,
        Err(e) => return json_err(&e),
    };
    let mut arr = match ok.data {
        Value::Array(a) => a,
        _ => return json_err(&err_validation("unexpected /query_exemplars shape")),
    };
    let total = arr.len();
    let truncated = truncate_list(&mut arr, capped_limit(cfg, args.limit));
    json_result(&json!({
        "exemplars": arr,
        "series_count": total,
        "truncated": truncated,
    }))
}

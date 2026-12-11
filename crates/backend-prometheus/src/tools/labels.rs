use super::client::{PromError, err_validation, get_api, json_err};
use super::limits::{capped_limit, check_match_selectors, truncate_list};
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
pub struct FindSeriesArgs {
    #[serde(rename = "match")]
    pub r#match: Vec<String>,
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub end: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListLabelNamesArgs {
    #[serde(default, rename = "match")]
    pub r#match: Option<Vec<String>>,
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub end: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListLabelValuesArgs {
    pub label: String,
    #[serde(default, rename = "match")]
    pub r#match: Option<Vec<String>>,
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub end: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

pub async fn find_series(
    cfg: &Arc<Config>,
    args: FindSeriesArgs,
) -> Result<CallToolResult, ErrorData> {
    if args.r#match.is_empty() {
        return json_err(&err_validation("match must be non-empty"));
    }
    if let Err(e) = check_match_selectors(&args.r#match) {
        return json_err(&e);
    }
    if let Some(s) = &args.start
        && let Err(e) = validate::validate_time(s)
    {
        return json_err(&err_validation(e));
    }
    if let Some(s) = &args.end
        && let Err(e) = validate::validate_time(s)
    {
        return json_err(&err_validation(e));
    }
    let mut params: Vec<(String, String)> = args
        .r#match
        .iter()
        .map(|m| ("match[]".to_string(), m.clone()))
        .collect();
    if let Some(s) = args.start {
        params.push(("start".into(), s));
    }
    if let Some(s) = args.end {
        params.push(("end".into(), s));
    }
    params.push(("limit".into(), capped_limit(cfg, args.limit).to_string()));

    let res = get_api(cfg, "/api/v1/series", &params).await;
    let ok = match res {
        Ok(r) => r,
        Err(e) => return json_err(&e),
    };
    let mut arr = match ok.data {
        Value::Array(a) => a,
        _ => {
            return json_err(&PromError {
                error: "unexpected /series shape".into(),
                error_type: "upstream_json",
                status: None,
                warnings: ok.warnings,
            });
        }
    };
    let total = arr.len();
    let truncated = truncate_list(&mut arr, capped_limit(cfg, args.limit));
    json_result(&json!({
        "series": arr,
        "series_count": total,
        "truncated": truncated,
        "warnings": ok.warnings,
    }))
}

pub async fn list_label_names(
    cfg: &Arc<Config>,
    args: ListLabelNamesArgs,
) -> Result<CallToolResult, ErrorData> {
    if let Some(m) = args.r#match.as_ref()
        && let Err(e) = check_match_selectors(m)
    {
        return json_err(&e);
    }
    if let Some(s) = &args.start
        && let Err(e) = validate::validate_time(s)
    {
        return json_err(&err_validation(e));
    }
    if let Some(s) = &args.end
        && let Err(e) = validate::validate_time(s)
    {
        return json_err(&err_validation(e));
    }
    let mut params: Vec<(String, String)> = Vec::new();
    if let Some(m) = args.r#match.as_ref() {
        for x in m {
            params.push(("match[]".into(), x.clone()));
        }
    }
    if let Some(s) = args.start {
        params.push(("start".into(), s));
    }
    if let Some(s) = args.end {
        params.push(("end".into(), s));
    }
    params.push(("limit".into(), capped_limit(cfg, args.limit).to_string()));

    let res = get_api(cfg, "/api/v1/labels", &params).await;
    let ok = match res {
        Ok(r) => r,
        Err(e) => return json_err(&e),
    };
    let arr = match ok.data {
        Value::Array(a) => a,
        _ => {
            return json_err(&PromError {
                error: "unexpected /labels shape".into(),
                error_type: "upstream_json",
                status: None,
                warnings: ok.warnings,
            });
        }
    };
    json_result(&json!({ "labels": arr, "warnings": ok.warnings }))
}

pub async fn list_label_values(
    cfg: &Arc<Config>,
    args: ListLabelValuesArgs,
) -> Result<CallToolResult, ErrorData> {
    // The character check below accepts an empty label, which would request
    // `/api/v1/label//values`.
    if args.label.is_empty() {
        return json_err(&err_validation("label must be non-empty"));
    }
    if !args
        .label
        .chars()
        .enumerate()
        .all(|(i, c)| matches!(c, 'a'..='z' | 'A'..='Z' | '_') || (i > 0 && c.is_ascii_digit()))
    {
        return json_err(&err_validation(format!(
            "invalid label name: {:?}",
            args.label
        )));
    }
    if let Some(m) = args.r#match.as_ref()
        && let Err(e) = check_match_selectors(m)
    {
        return json_err(&e);
    }
    if let Some(s) = &args.start
        && let Err(e) = validate::validate_time(s)
    {
        return json_err(&err_validation(e));
    }
    if let Some(s) = &args.end
        && let Err(e) = validate::validate_time(s)
    {
        return json_err(&err_validation(e));
    }
    let mut params: Vec<(String, String)> = Vec::new();
    if let Some(m) = args.r#match.as_ref() {
        for x in m {
            params.push(("match[]".into(), x.clone()));
        }
    }
    if let Some(s) = args.start {
        params.push(("start".into(), s));
    }
    if let Some(s) = args.end {
        params.push(("end".into(), s));
    }
    params.push(("limit".into(), capped_limit(cfg, args.limit).to_string()));

    let path = format!("/api/v1/label/{}/values", args.label);
    let res = get_api(cfg, &path, &params).await;
    let ok = match res {
        Ok(r) => r,
        Err(e) => return json_err(&e),
    };
    let arr = match ok.data {
        Value::Array(a) => a,
        _ => {
            return json_err(&PromError {
                error: "unexpected /label/values shape".into(),
                error_type: "upstream_json",
                status: None,
                warnings: ok.warnings,
            });
        }
    };
    json_result(&json!({ "labels": arr, "warnings": ok.warnings }))
}

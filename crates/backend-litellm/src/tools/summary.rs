use super::client::paginate_spend;
use super::keys::resolve_hash;
use super::rows::{aggregate_daily, round6, row_date, row_model, row_spend, row_tokens};
use super::spend::{validate_date, validate_month};
use crate::server::Config;
use jiff::civil::Date;
use mcp_backend_shared::errors::tool_invalid;
use mcp_backend_shared::json_result;
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetDailySummaryArgs {
    pub start_date: String,
    pub end_date: String,
    #[serde(default)]
    pub key_hash: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetMonthlySummaryArgs {
    pub month: String,
    #[serde(default)]
    pub key_hash: Option<String>,
}

pub async fn get_daily_summary(
    cfg: &Arc<Config>,
    allowlist: Arc<HashSet<String>>,
    args: GetDailySummaryArgs,
) -> Result<CallToolResult, ErrorData> {
    let kh = resolve_hash(&allowlist, args.key_hash.as_deref())?;
    let s = validate_date(&args.start_date, "start_date")?;
    let e = validate_date(&args.end_date, "end_date")?;
    if e < s {
        return Err(tool_invalid(format!(
            "end_date {} precedes start_date {}",
            args.end_date, args.start_date
        )));
    }
    let (rows, upstream_total, truncated) =
        paginate_spend(cfg, &kh, &args.start_date, &args.end_date, cfg.max_logs).await?;
    let (days, skipped) = aggregate_daily(&rows);
    let total_spend = round6(days.iter().map(|d| d.spend).sum());
    let total_tokens: i64 = days.iter().map(|d| d.total_tokens).sum();
    let total_requests: i64 = days.iter().map(|d| d.request_count).sum();
    json_result(&json!({
        "key_hash": kh,
        "start_date": args.start_date,
        "end_date": args.end_date,
        "days": days,
        "total_spend": total_spend,
        "total_tokens": total_tokens,
        "total_requests": total_requests,
        "log_count": upstream_total,
        "skipped_rows": skipped,
        "truncated": truncated,
    }))
}

pub async fn get_monthly_summary(
    cfg: &Arc<Config>,
    allowlist: Arc<HashSet<String>>,
    args: GetMonthlySummaryArgs,
) -> Result<CallToolResult, ErrorData> {
    let (year, mon) = validate_month(&args.month)?;
    let kh = resolve_hash(&allowlist, args.key_hash.as_deref())?;
    let start = Date::new(year, mon, 1).map_err(|e| tool_invalid(e.to_string()))?;
    let last_day = start.last_of_month().day();
    let end = Date::new(year, mon, last_day).map_err(|e| tool_invalid(e.to_string()))?;
    let (rows, upstream_total, truncated) =
        paginate_spend(cfg, &kh, &start.to_string(), &end.to_string(), cfg.max_logs).await?;

    let mut total_spend = 0.0;
    let mut total_tokens: i64 = 0;
    let mut prompt_tokens: i64 = 0;
    let mut completion_tokens: i64 = 0;
    let mut total_requests: i64 = 0;
    let mut skipped = 0usize;
    let mut by_model: serde_json::Map<String, Value> = serde_json::Map::new();
    let mut by_day: serde_json::Map<String, Value> = serde_json::Map::new();

    for r in &rows {
        let s = row_spend(r);
        total_spend += s;
        total_tokens += row_tokens(r, "total_tokens");
        prompt_tokens += row_tokens(r, "prompt_tokens");
        completion_tokens += row_tokens(r, "completion_tokens");
        total_requests += 1;
        let model = row_model(r);
        let cur = by_model.get(&model).and_then(|v| v.as_f64()).unwrap_or(0.0);
        by_model.insert(model, json!(round6(cur + s)));
        match row_date(r) {
            Some(d) => {
                let cur = by_day.get(&d).and_then(|v| v.as_f64()).unwrap_or(0.0);
                by_day.insert(d, json!(round6(cur + s)));
            }
            None => skipped += 1,
        }
    }

    json_result(&json!({
        "key_hash": kh,
        "month": args.month,
        "start_date": start.to_string(),
        "end_date": end.to_string(),
        "total_spend": round6(total_spend),
        "total_tokens": total_tokens,
        "prompt_tokens": prompt_tokens,
        "completion_tokens": completion_tokens,
        "total_requests": total_requests,
        "by_model": by_model,
        "by_day": by_day,
        "log_count": upstream_total,
        "skipped_rows": skipped,
        "truncated": truncated,
    }))
}

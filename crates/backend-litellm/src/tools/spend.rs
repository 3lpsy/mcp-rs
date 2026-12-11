use super::client::paginate_spend;
use super::keys::resolve_hash;
use super::rows::row_session_id;
use crate::server::Config;
use jiff::civil::Date;
use mcp_backend_shared::errors::tool_invalid;
use mcp_backend_shared::json_result;
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;
use std::sync::Arc;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetSpendLogsArgs {
    pub start_date: String,
    pub end_date: String,
    #[serde(default)]
    pub key_hash: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

pub(super) fn validate_date(s: &str, label: &str) -> Result<Date, ErrorData> {
    s.parse::<Date>()
        .map_err(|_| tool_invalid(format!("{label} must be YYYY-MM-DD, got {s:?}")))
}

pub(super) fn validate_month(s: &str) -> Result<(i16, i8), ErrorData> {
    if s.len() != 7 || s.as_bytes()[4] != b'-' {
        return Err(tool_invalid(format!(
            "month must be YYYY-MM (e.g. '2026-04'), got {s:?}"
        )));
    }
    let year: i16 = s[..4]
        .parse()
        .map_err(|_| tool_invalid(format!("month must be YYYY-MM, got {s:?}")))?;
    let mon: i8 = s[5..7]
        .parse()
        .map_err(|_| tool_invalid(format!("month must be YYYY-MM, got {s:?}")))?;
    if !(1..=12).contains(&mon) {
        return Err(tool_invalid(format!(
            "month must be YYYY-MM (e.g. '2026-04'), got {s:?}"
        )));
    }
    Ok((year, mon))
}

pub async fn get_spend_logs(
    cfg: &Arc<Config>,
    allowlist: Arc<HashSet<String>>,
    args: GetSpendLogsArgs,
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
    let cap = match args.limit {
        Some(l) => l.min(cfg.max_logs),
        None => cfg.max_logs,
    };
    let (mut rows, upstream_total, truncated) =
        paginate_spend(cfg, &kh, &args.start_date, &args.end_date, cap).await?;
    if let Some(sid) = args.session_id.as_deref() {
        rows.retain(|r| row_session_id(r).as_deref() == Some(sid));
    }
    json_result(&json!({
        "key_hash": kh,
        "start_date": args.start_date,
        "end_date": args.end_date,
        "count": upstream_total,
        "truncated": truncated,
        "logs": rows,
    }))
}

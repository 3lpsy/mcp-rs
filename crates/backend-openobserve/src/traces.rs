use mcp_backend_shared::errors::tool_invalid;
use rmcp::{ErrorData, model::CallToolResult};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::{config::Config, tools::organization, validate};

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Resource {
    Latest,
    Sessions,
    SessionDetails,
    Users,
    Details,
    Dag,
    TimeRange,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Args {
    pub organization: Option<String>,
    pub stream: String,
    pub resource: Resource,
    /// Trace ID for details/dag/time_range, or session ID for session_details.
    pub identifier: Option<String>,
    pub start_time: i64,
    pub end_time: i64,
    #[serde(default)]
    pub offset: u32,
    #[serde(default = "crate::types::default_limit")]
    pub limit: usize,
    pub keyword: Option<String>,
    /// Keyset cursor from next_after; provide both cursor fields together.
    pub after_start_time: Option<String>,
    pub after_span_id: Option<String>,
}

pub async fn read(config: &Config, args: Args) -> Result<CallToolResult, ErrorData> {
    let org = organization(config, args.organization.as_deref())?;
    validate::segment(&args.stream)?;
    validate::window(args.start_time, args.end_time)?;
    validate::rows(args.limit, config.max_rows)?;
    let mut path = vec!["api", org, &args.stream, "traces"];
    let mut query = vec![
        ("start_time".into(), args.start_time.to_string()),
        ("end_time".into(), args.end_time.to_string()),
        ("from".into(), args.offset.to_string()),
        ("size".into(), args.limit.to_string()),
        ("timeout".into(), config.timeout_seconds.to_string()),
    ];
    if let Some(keyword) = &args.keyword {
        validate::text(keyword, "keyword", 4096)?;
        query.push(("keyword".into(), keyword.clone()));
    }
    match (&args.after_start_time, &args.after_span_id) {
        (Some(timestamp), Some(span)) => {
            if timestamp.parse::<u64>().is_err() {
                return Err(tool_invalid(
                    "after_start_time must contain decimal nanoseconds",
                ));
            }
            validate::segment(span)?;
            query.extend([
                ("after_start_time".into(), timestamp.clone()),
                ("after_span_id".into(), span.clone()),
            ]);
        }
        (None, None) => {}
        _ => {
            return Err(tool_invalid(
                "trace cursor fields must be supplied together",
            ));
        }
    }
    let required_id = || -> Result<&str, ErrorData> {
        let id = args
            .identifier
            .as_deref()
            .ok_or_else(|| tool_invalid("identifier is required for this trace resource"))?;
        validate::segment(id)?;
        Ok(id)
    };
    match args.resource {
        Resource::Latest => path.push("latest"),
        Resource::Sessions => path.push("session"),
        Resource::SessionDetails => {
            path.extend(["session", "details"]);
            query.push(("session_id".into(), required_id()?.into()));
        }
        Resource::Users => path.push("user"),
        Resource::Details => path.extend([required_id()?, "details"]),
        Resource::Dag => path.extend([required_id()?, "dag"]),
        Resource::TimeRange => {
            path.push("time_range");
            query.push(("trace_id".into(), required_id()?.into()));
        }
    }
    config.upstream.read(&path, &query, None, false).await
}

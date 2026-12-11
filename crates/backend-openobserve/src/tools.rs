use rmcp::{ErrorData, model::CallToolResult};
use serde_json::json;

use crate::{config::Config, types::*, validate};

pub fn organization<'a>(
    config: &'a Config,
    requested: Option<&'a str>,
) -> Result<&'a str, ErrorData> {
    let org = requested.unwrap_or(&config.organization);
    validate::segment(org)?;
    Ok(org)
}

fn stream_type(value: &str) -> Result<(), ErrorData> {
    validate::segment(value)
}

pub async fn streams(config: &Config, args: StreamsArgs) -> Result<CallToolResult, ErrorData> {
    let org = organization(config, args.organization.as_deref())?;
    stream_type(&args.stream_type)?;
    validate::rows(args.limit, config.max_rows)?;
    let mut query = vec![
        ("type".into(), args.stream_type),
        ("offset".into(), args.offset.to_string()),
        ("limit".into(), args.limit.to_string()),
        ("fetchSchema".into(), "false".into()),
    ];
    if let Some(keyword) = args.keyword {
        validate::text(&keyword, "keyword", 4096)?;
        query.push(("keyword".into(), keyword));
    }
    config
        .upstream
        .read(&["api", org, "streams"], &query, None, true)
        .await
}

pub async fn schema(config: &Config, args: SchemaArgs) -> Result<CallToolResult, ErrorData> {
    let org = organization(config, args.organization.as_deref())?;
    validate::segment(&args.stream)?;
    stream_type(&args.stream_type)?;
    validate::rows(args.limit, config.max_rows)?;
    let mut query = vec![
        ("type".into(), args.stream_type),
        ("offset".into(), args.offset.to_string()),
        ("limit".into(), args.limit.to_string()),
    ];
    if let Some(keyword) = args.keyword {
        validate::text(&keyword, "keyword", 4096)?;
        query.push(("keyword".into(), keyword));
    }
    config
        .upstream
        .read(
            &["api", org, "streams", &args.stream, "schema"],
            &query,
            None,
            true,
        )
        .await
}

pub async fn search(config: &Config, args: SearchArgs) -> Result<CallToolResult, ErrorData> {
    let org = organization(config, args.organization.as_deref())?;
    stream_type(&args.stream_type)?;
    validate::window(args.start_time, args.end_time)?;
    validate::rows(args.limit, config.max_rows)?;
    crate::sql::ensure_read_query(&args.sql)?;
    let body = json!({"query": {"sql": args.sql, "start_time": args.start_time, "end_time": args.end_time,
        "from": args.offset, "size": args.limit, "track_total_hits": args.track_total_hits},
        "timeout": config.timeout_seconds});
    config
        .upstream
        .read(
            &["api", org, "_search"],
            &[("type".into(), args.stream_type)],
            Some(&body),
            false,
        )
        .await
}

pub async fn values(config: &Config, args: ValuesArgs) -> Result<CallToolResult, ErrorData> {
    let org = organization(config, args.organization.as_deref())?;
    validate::segment(&args.stream)?;
    validate::text(&args.field, "field", 512)?;
    stream_type(&args.stream_type)?;
    validate::window(args.start_time, args.end_time)?;
    validate::rows(args.limit, config.max_rows)?;
    let query = vec![
        ("type".into(), args.stream_type),
        ("fields".into(), args.field),
        ("start_time".into(), args.start_time.to_string()),
        ("end_time".into(), args.end_time.to_string()),
        ("size".into(), args.limit.to_string()),
        ("from".into(), args.offset.to_string()),
    ];
    config
        .upstream
        .read(&["api", org, &args.stream, "_values"], &query, None, false)
        .await
}

pub async fn around(config: &Config, args: AroundArgs) -> Result<CallToolResult, ErrorData> {
    let org = organization(config, args.organization.as_deref())?;
    validate::segment(&args.stream)?;
    stream_type(&args.stream_type)?;
    validate::rows(args.limit, config.max_rows)?;
    if args.timestamp < 0 {
        return Err(mcp_backend_shared::errors::tool_invalid(
            "timestamp must be nonnegative microseconds",
        ));
    }
    let query = vec![
        ("type".into(), args.stream_type),
        ("key".into(), args.timestamp.to_string()),
        ("size".into(), args.limit.to_string()),
    ];
    config
        .upstream
        .read(&["api", org, &args.stream, "_around"], &query, None, false)
        .await
}

pub async fn metrics_query(
    config: &Config,
    args: MetricsQueryArgs,
) -> Result<CallToolResult, ErrorData> {
    let org = organization(config, args.organization.as_deref())?;
    validate::text(&args.query, "query", 128 * 1024)?;
    let mut query = vec![
        ("query".into(), args.query),
        ("timeout".into(), format!("{}s", config.timeout_seconds)),
    ];
    if let Some(time) = args.time {
        metric_time(time)?;
        query.push(("time".into(), time.to_string()));
    }
    config
        .upstream
        .read(
            &["api", org, "prometheus", "api", "v1", "query"],
            &query,
            None,
            false,
        )
        .await
}

pub async fn metrics_range(
    config: &Config,
    args: MetricsRangeArgs,
) -> Result<CallToolResult, ErrorData> {
    let org = organization(config, args.organization.as_deref())?;
    validate::text(&args.query, "query", 128 * 1024)?;
    metric_time(args.start)?;
    metric_time(args.end)?;
    if args.end <= args.start || !args.step.is_finite() || args.step <= 0.0 {
        return Err(mcp_backend_shared::errors::tool_invalid(
            "range requires start < end and a positive finite step",
        ));
    }
    let query = vec![
        ("query".into(), args.query),
        ("start".into(), args.start.to_string()),
        ("end".into(), args.end.to_string()),
        ("step".into(), args.step.to_string()),
        ("timeout".into(), format!("{}s", config.timeout_seconds)),
    ];
    config
        .upstream
        .read(
            &["api", org, "prometheus", "api", "v1", "query_range"],
            &query,
            None,
            false,
        )
        .await
}

fn metric_time(value: f64) -> Result<(), ErrorData> {
    if !value.is_finite() || value < 0.0 {
        return Err(mcp_backend_shared::errors::tool_invalid(
            "metric timestamps must be finite nonnegative seconds",
        ));
    }
    Ok(())
}

pub async fn metrics_metadata(
    config: &Config,
    args: MetricsMetadataArgs,
) -> Result<CallToolResult, ErrorData> {
    let org = organization(config, args.organization.as_deref())?;
    validate::rows(args.limit, config.max_rows)?;
    let mut query = vec![("limit".into(), args.limit.to_string())];
    if args.selectors.len() > config.max_rows {
        return Err(mcp_backend_shared::errors::tool_invalid(
            "too many selectors",
        ));
    }
    for selector in args.selectors {
        validate::text(&selector, "selector", 8192)?;
        query.push(("match[]".into(), selector));
    }
    for (key, value) in [("start", args.start), ("end", args.end)] {
        if let Some(value) = value {
            metric_time(value)?;
            query.push((key.into(), value.to_string()));
        }
    }
    if let Some(value) = args.query {
        validate::text(&value, "query", 128 * 1024)?;
        query.push(("query".into(), value));
    }
    if let Some(value) = args.metric {
        validate::text(&value, "metric", 512)?;
        query.push(("metric".into(), value));
    }
    let mut path = vec!["api", org, "prometheus", "api", "v1"];
    match args.resource {
        MetricResource::Labels => path.push("labels"),
        MetricResource::LabelValues => {
            let label = args
                .label
                .as_deref()
                .ok_or_else(|| mcp_backend_shared::errors::tool_invalid("label is required"))?;
            validate::segment(label)?;
            path.extend(["label", label, "values"]);
        }
        MetricResource::Series => path.push("series"),
        MetricResource::Metadata => path.push("metadata"),
        MetricResource::FormatQuery => path.push("format_query"),
        MetricResource::Exemplars => path.push("query_exemplars"),
    }
    config.upstream.read(&path, &query, None, false).await
}

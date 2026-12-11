use super::{
    routes::route,
    types::{Args, Resource},
};
use crate::{config::Config, tools::organization, validate};
use mcp_backend_shared::errors::tool_invalid;
use rmcp::{ErrorData, model::CallToolResult};

pub async fn read(config: &Config, args: Args) -> Result<CallToolResult, ErrorData> {
    let org = organization(config, args.organization.as_deref())?;
    validate::rows(args.limit, config.max_rows)?;
    let path = route(org, &args)?;
    let mut query = vec![
        ("from".into(), args.offset.to_string()),
        ("offset".into(), args.offset.to_string()),
        ("size".into(), args.limit.to_string()),
        ("limit".into(), args.limit.to_string()),
        ("page_idx".into(), args.page_index.to_string()),
        ("page_size".into(), args.limit.to_string()),
    ];
    if let Some(folder) = &args.folder {
        validate::segment(folder)?;
        query.push(("folder".into(), folder.clone()));
    }
    if let Some(keyword) = &args.keyword {
        validate::text(keyword, "keyword", 4096)?;
        query.push(("keyword".into(), keyword.clone()));
    }
    for (key, value) in [
        ("user_id", &args.user_id),
        ("category", &args.category),
        ("prefix", &args.prefix),
    ] {
        if let Some(value) = value {
            validate::text(value, key, 512)?;
            query.push((key.into(), value.clone()));
        }
    }
    match (args.start_time, args.end_time) {
        (Some(start), Some(end)) => {
            validate::window(start, end)?;
            query.extend([
                ("start_time".into(), start.to_string()),
                ("end_time".into(), end.to_string()),
            ]);
        }
        (None, None) => {}
        _ => {
            return Err(tool_invalid(
                "start_time and end_time must be supplied together",
            ));
        }
    }
    if matches!(args.resource, Resource::AlertHistory)
        && let Some(id) = &args.identifier
    {
        validate::segment(id)?;
        query.push(("alert_id".into(), id.clone()));
    }
    config.upstream.read(&path, &query, None, true).await
}

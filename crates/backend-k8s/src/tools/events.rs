use super::request::{check_ns, k8s_call};
use crate::server::Config;
use k8s_openapi::api::core::v1::Event;
use kube::api::{Api, ListParams};
use mcp_backend_shared::errors::tool_invalid;
use mcp_backend_shared::json_result;
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;

/// The API server lists events in key order (involved object, then time), not newest first,
/// so the whole window is read before sorting; past `MAX_PAGES` the result says truncated.
const PAGE: u32 = 500;
pub(super) const MAX_PAGES: usize = 20;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct EventsListArgs {
    pub namespace: String,
    #[serde(default)]
    pub field_selector: Option<String>,
    #[serde(default)]
    pub since_seconds: Option<i64>,
    #[serde(default)]
    pub types: Option<Vec<String>>,
}

pub async fn events_list(
    cfg: &Arc<Config>,
    args: EventsListArgs,
) -> Result<CallToolResult, ErrorData> {
    check_ns(cfg, &args.namespace)?;
    let types = args
        .types
        .unwrap_or_else(|| vec!["Normal".into(), "Warning".into()]);
    let selector = event_selector(args.field_selector.as_deref(), &types)?;
    let what = format!("list events in {}", args.namespace);
    let (events, incomplete) = list_events(cfg, &args.namespace, &selector, &what).await?;

    let allowed_types: HashSet<String> = types.into_iter().collect();
    let cutoff_secs = args
        .since_seconds
        .map(|s| jiff::Timestamp::now().as_second() - s);

    let mut summaries: Vec<Value> = Vec::new();
    for ev in events {
        let t = ev.type_.clone().unwrap_or_else(|| "Normal".into());
        if !allowed_types.contains(&t) {
            continue;
        }
        if let Some(cutoff) = cutoff_secs {
            let last_secs = ev
                .last_timestamp
                .as_ref()
                .map(|t| t.0.as_second())
                .or_else(|| ev.event_time.as_ref().map(|t| t.0.as_second()));
            match last_secs {
                None => continue,
                Some(s) if s < cutoff => continue,
                _ => {}
            }
        }
        summaries.push(event_to_summary(&ev));
    }

    newest_first(&mut summaries);
    let truncated = incomplete || summaries.len() > cfg.max_events;
    summaries.truncate(cfg.max_events);

    json_result(&json!({
        "namespace": args.namespace,
        "items": summaries,
        "item_count": summaries.len(),
        "truncated": truncated,
    }))
}

/// A single requested type filters on the server, so fewer pages are read. Types must be
/// plain words, since they are joined into the selector.
pub(super) fn event_selector(fields: Option<&str>, types: &[String]) -> Result<String, ErrorData> {
    if types.is_empty()
        || types.len() > 8
        || !types
            .iter()
            .all(|t| (1..=32).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        return Err(tool_invalid(
            "types are 1-8 words such as Normal or Warning",
        ));
    }
    let mut selector = fields.unwrap_or_default().to_owned();
    if let [only] = types {
        if !selector.is_empty() {
            selector.push(',');
        }
        selector.push_str("type=");
        selector.push_str(only);
    }
    Ok(selector)
}

/// Every event of a namespace matching `selector`; the flag says pages remained unread.
pub(super) async fn list_events(
    cfg: &Arc<Config>,
    namespace: &str,
    selector: &str,
    what: &str,
) -> Result<(Vec<Event>, bool), ErrorData> {
    let api: Api<Event> = Api::namespaced(cfg.client.clone(), namespace);
    read_pages(|token: Option<String>| {
        let mut params = ListParams::default().limit(PAGE);
        if !selector.is_empty() {
            params = params.fields(selector);
        }
        if let Some(token) = &token {
            params = params.continue_token(token);
        }
        let api = api.clone();
        async move {
            let list = k8s_call(cfg, what, api.list(&params)).await?;
            Ok::<_, ErrorData>((list.items, list.metadata.continue_))
        }
    })
    .await
}

/// Follows continue tokens for at most `MAX_PAGES` pages.
pub(super) async fn read_pages<T, F, Fut>(mut page: F) -> Result<(Vec<T>, bool), ErrorData>
where
    F: FnMut(Option<String>) -> Fut,
    Fut: Future<Output = Result<(Vec<T>, Option<String>), ErrorData>>,
{
    let mut items = Vec::new();
    let mut token = None;
    for _ in 0..MAX_PAGES {
        let (batch, next) = page(token.take()).await?;
        items.extend(batch);
        match next.filter(|t| !t.is_empty()) {
            Some(next) => token = Some(next),
            None => return Ok((items, false)),
        }
    }
    Ok((items, true))
}

pub(super) fn newest_first(summaries: &mut [Value]) {
    let seen = |v: &Value| {
        v.get("last_seen")
            .and_then(Value::as_str)
            .or_else(|| v.get("first_seen").and_then(Value::as_str))
            .unwrap_or("")
            .to_owned()
    };
    summaries.sort_by_cached_key(|v| std::cmp::Reverse(seen(v)));
}

pub(super) fn event_to_summary(ev: &Event) -> Value {
    let invo = ev.involved_object.clone();
    let inv = json!({
        "kind": invo.kind,
        "name": invo.name,
        "namespace": invo.namespace,
    });
    let first_seen = ev
        .first_timestamp
        .as_ref()
        .map(|t| t.0.to_string())
        .or_else(|| ev.event_time.as_ref().map(|t| t.0.to_string()));
    let last_seen = ev
        .last_timestamp
        .as_ref()
        .map(|t| t.0.to_string())
        .or_else(|| ev.event_time.as_ref().map(|t| t.0.to_string()));
    json!({
        "type": ev.type_.clone().unwrap_or_else(|| "Normal".into()),
        "reason": ev.reason.clone(),
        "message": ev.message.clone(),
        "involved_object": inv,
        "count": ev.count.unwrap_or(0),
        "first_seen": first_seen,
        "last_seen": last_seen,
        "source": ev.source.as_ref().and_then(|s| s.component.clone()),
    })
}

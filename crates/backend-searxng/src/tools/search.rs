use crate::server::Config;
use mcp_backend_shared::errors::tool_invalid;
use mcp_backend_shared::json_result;
use mcp_trace_context::{Operation, Unit};
use mcp_transport_client::{Exchange, Peer, exchange};
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SearchArgs {
    #[schemars(description = "Search query string.")]
    pub query: String,
    #[schemars(description = "Max results to return (1-100, default 10).")]
    #[serde(default = "default_limit")]
    pub limit: u32,
    #[serde(default)]
    pub categories: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub time_range: Option<String>,
    #[serde(default)]
    pub safesearch: Option<u8>,
}

fn default_limit() -> u32 {
    10
}

#[derive(Debug, Serialize)]
struct SearchResultItem {
    title: Option<String>,
    url: Option<String>,
    snippet: Option<String>,
    engine: Option<String>,
    score: Option<f64>,
    published_date: Option<String>,
}

#[derive(Debug, Serialize)]
struct Infobox {
    title: Option<String>,
    content: Option<String>,
    urls: Option<serde_json::Value>,
}

#[derive(Debug, Serialize)]
struct SearchResponse {
    query: String,
    count: usize,
    results: Vec<SearchResultItem>,
    suggestions: Vec<String>,
    infoboxes: Vec<Infobox>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    dropped_categories: Vec<String>,
}

pub(super) fn split_categories(raw: &str, known: &HashSet<String>) -> (Vec<String>, Vec<String>) {
    let mut kept = Vec::new();
    let mut dropped = Vec::new();
    for c in raw.split(',') {
        let name = c.trim();
        if name.is_empty() {
            continue;
        }
        if known.contains(&name.to_lowercase()) {
            kept.push(name.to_string());
        } else {
            dropped.push(name.to_string());
        }
    }
    (kept, dropped)
}

pub async fn search(cfg: &Arc<Config>, args: SearchArgs) -> Result<CallToolResult, ErrorData> {
    if args.query.is_empty() || args.query.len() > 4096 {
        return Err(tool_invalid("query length 1..=4096"));
    }
    let limit = args.limit.clamp(1, 100) as usize;
    let safesearch = args.safesearch.unwrap_or(0).min(2);

    let mut query_params: Vec<(String, String)> = vec![
        ("q".into(), args.query.clone()),
        ("format".into(), "json".into()),
        ("safesearch".into(), safesearch.to_string()),
    ];

    let mut dropped: Vec<String> = Vec::new();
    if let Some(cat) = args.categories.as_deref() {
        let (kept, drop) = split_categories(cat, &cfg.known_categories);
        if !kept.is_empty() {
            query_params.push(("categories".into(), kept.join(",")));
        }
        dropped = drop;
    }
    if let Some(lang) = args.language {
        query_params.push(("language".into(), lang));
    }
    if let Some(tr) = args.time_range {
        query_params.push(("time_range".into(), tr));
    }

    let mut url = format!("{}/search", cfg.searxng_url);
    let qs = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(query_params.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .finish();
    if !qs.is_empty() {
        url.push('?');
        url.push_str(&qs);
    }
    let res = exchange(
        Unit::new(Operation::SearxngSearch).with_backend("searxng"),
        cfg.search_client.get(&url),
        Peer::HostAndPath,
        |r| async move {
            let status = r.status();
            if !status.is_success() {
                return Err(Refused::Status(status));
            }
            r.json::<serde_json::Value>()
                .await
                .map_err(Refused::NotJson)
        },
    )
    .await;

    match res {
        Ok(body) => {
            let results: Vec<SearchResultItem> = body
                .get("results")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .take(limit)
                        .map(|item| SearchResultItem {
                            title: item.get("title").and_then(|v| v.as_str()).map(String::from),
                            url: item.get("url").and_then(|v| v.as_str()).map(String::from),
                            snippet: item
                                .get("content")
                                .and_then(|v| v.as_str())
                                .map(String::from),
                            engine: item
                                .get("engine")
                                .and_then(|v| v.as_str())
                                .map(String::from),
                            score: item.get("score").and_then(|v| v.as_f64()),
                            published_date: item
                                .get("publishedDate")
                                .and_then(|v| v.as_str())
                                .map(String::from),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let infoboxes: Vec<Infobox> = body
                .get("infoboxes")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .map(|b| Infobox {
                            title: b.get("infobox").and_then(|v| v.as_str()).map(String::from),
                            content: b.get("content").and_then(|v| v.as_str()).map(String::from),
                            urls: b.get("urls").cloned(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let suggestions: Vec<String> = body
                .get("suggestions")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();

            tracing::info!(hits = results.len(), dropped = dropped.len(), "search");

            json_result(&SearchResponse {
                query: args.query,
                count: results.len(),
                results,
                suggestions,
                infoboxes,
                error: None,
                dropped_categories: dropped,
            })
        }
        Err(Exchange::Read(Refused::NotJson(e))) => {
            tracing::warn!("search non-JSON");
            json_result(&SearchResponse {
                query: args.query,
                count: 0,
                results: vec![],
                suggestions: vec![],
                infoboxes: vec![],
                error: Some(format!("upstream returned non-JSON ({e})")),
                dropped_categories: dropped,
            })
        }
        Err(Exchange::Read(Refused::Status(status))) => {
            tracing::warn!(%status, "search http error");
            json_result(&SearchResponse {
                query: args.query,
                count: 0,
                results: vec![],
                suggestions: vec![],
                infoboxes: vec![],
                error: Some(format!("upstream unreachable (HTTP {})", status.as_u16())),
                dropped_categories: dropped,
            })
        }
        Err(Exchange::Unsent(e)) => {
            tracing::warn!(err = %e, "search transport error");
            json_result(&SearchResponse {
                query: args.query,
                count: 0,
                results: vec![],
                suggestions: vec![],
                infoboxes: vec![],
                error: Some(format!("upstream unreachable ({e})")),
                dropped_categories: dropped,
            })
        }
    }
}

/// Why a search answer gave no results.
enum Refused {
    Status(reqwest::StatusCode),
    NotJson(reqwest::Error),
}

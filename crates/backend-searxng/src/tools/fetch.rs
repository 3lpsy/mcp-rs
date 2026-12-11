use super::body::page_text;
use crate::server::Config;
use crate::ssrf::resolve_and_validate;
use futures::StreamExt;
use mcp_backend_shared::errors::tool_invalid;
use mcp_backend_shared::json_result;
use mcp_trace_context::{Operation, Unit};
use mcp_transport_client::{Exchange, Peer, exchange};
use reqwest::header::{ACCEPT, HeaderMap, HeaderValue, USER_AGENT};
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::convert::Infallible;
use std::sync::Arc;
use url::Url;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct FetchArgs {
    #[schemars(description = "Absolute http(s) URL to fetch.")]
    pub url: String,
    #[schemars(
        description = "Truncate returned text to this many characters (1-200000, default 5000)."
    )]
    #[serde(default = "default_max_chars")]
    pub max_chars: usize,
}

fn default_max_chars() -> usize {
    5000
}

#[derive(Debug, Serialize)]
struct FetchResponse {
    url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bytes_read: Option<usize>,
    truncated: bool,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

pub async fn fetch(cfg: &Arc<Config>, args: FetchArgs) -> Result<CallToolResult, ErrorData> {
    if args.url.is_empty() || args.url.len() > 2048 {
        return Err(tool_invalid("url length 1..=2048"));
    }
    let max_chars = args.max_chars.clamp(1, 200_000);

    let mut current = args.url.clone();
    let mut status: Option<u16> = None;
    let mut ctype = String::new();
    let bytes_read: usize;
    let chunks: Vec<u8>;

    let mut hops = 0;
    loop {
        if hops > cfg.fetch_max_redirects {
            return json_result(&FetchResponse {
                url: current,
                status,
                content_type: Some(ctype),
                bytes_read: None,
                truncated: false,
                text: String::new(),
                error: Some(format!(
                    "blocked: too many redirects (> {})",
                    cfg.fetch_max_redirects
                )),
            });
        }

        // This check names the refusal; the client's `Guard` resolver enforces it at connect time.
        if let Err(e) = resolve_and_validate(&current, &cfg.allowed_cidrs, cfg.fetch_timeout).await
        {
            tracing::warn!(reason = e.reason(), "fetch ssrf reject");
            return json_result(&FetchResponse {
                url: current,
                status: None,
                content_type: None,
                bytes_read: None,
                truncated: false,
                text: String::new(),
                error: Some(format!("blocked: {e}")),
            });
        }

        let mut headers = HeaderMap::new();
        headers.insert(USER_AGENT, HeaderValue::from_static("mcp-searxng/1.0"));
        headers.insert(ACCEPT, HeaderValue::from_static("*/*"));

        let max_bytes = cfg.fetch_max_bytes;
        let answered = exchange(
            Unit::new(Operation::WebFetch).with_backend("searxng"),
            cfg.fetch_client.get(&current).headers(headers),
            Peer::Host,
            |r| read_page(r, max_bytes),
        )
        .await;
        let page = match answered {
            Ok(page) => page,
            Err(Exchange::Read(never)) => match never {},
            Err(Exchange::Unsent(e)) => {
                let error = if e.is_timeout() {
                    format!("upstream timeout ({e})")
                } else {
                    tracing::warn!(err = %e, "fetch transport error");
                    format!("upstream unreachable ({e})")
                };
                return json_result(&FetchResponse {
                    url: current,
                    status: None,
                    content_type: None,
                    bytes_read: None,
                    truncated: false,
                    text: String::new(),
                    error: Some(error),
                });
            }
        };
        status = Some(page.status);
        ctype = page.content_type;
        if let Some(loc_str) = page.location {
            let base = Url::parse(&current).map_err(|e| tool_invalid(e.to_string()))?;
            let next = base
                .join(&loc_str)
                .map_err(|e| tool_invalid(e.to_string()))?;
            current = next.to_string();
            hops += 1;
            continue;
        }
        if page.status >= 400 {
            return json_result(&FetchResponse {
                url: current,
                status,
                content_type: Some(ctype),
                bytes_read: None,
                truncated: false,
                text: String::new(),
                error: Some(format!("HTTP {}", page.status)),
            });
        }
        bytes_read = page.body.len();
        chunks = page.body;
        break;
    }

    let (text, truncated) = page_text(&chunks, &ctype, max_chars);

    tracing::info!(
        status = ?status,
        bytes = bytes_read,
        truncated = truncated,
        "fetch"
    );

    json_result(&FetchResponse {
        url: current,
        status,
        content_type: Some(ctype),
        bytes_read: Some(bytes_read),
        truncated,
        text,
        error: None,
    })
}

/// One answer of the fetch loop: a redirect to follow, a refusal, or a body of at most
/// `max_bytes`, read inside the outbound unit.
struct Page {
    status: u16,
    content_type: String,
    location: Option<String>,
    body: Vec<u8>,
}

async fn read_page(r: reqwest::Response, max_bytes: usize) -> Result<Page, Infallible> {
    let status = r.status();
    let content_type = r
        .headers()
        .get(http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();
    let location = status
        .is_redirection()
        .then(|| r.headers().get(http::header::LOCATION))
        .flatten()
        .map(|loc| loc.to_str().unwrap_or("").to_string());
    let mut body = Vec::new();
    if location.is_none() && status.as_u16() < 400 {
        let mut stream = r.bytes_stream();
        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(bytes) => {
                    if body.len() + bytes.len() > max_bytes {
                        let take = max_bytes - body.len();
                        body.extend_from_slice(&bytes[..take]);
                        break;
                    }
                    body.extend_from_slice(&bytes);
                }
                Err(e) => {
                    tracing::warn!(err = %e.without_url(), "fetch chunk error");
                    break;
                }
            }
        }
    }
    Ok(Page {
        status: status.as_u16(),
        content_type,
        location,
        body,
    })
}

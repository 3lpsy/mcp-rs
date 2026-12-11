use crate::server::Config;
use mcp_backend_shared::errors::tool_internal;
use mcp_trace_context::{Operation, Unit};
use mcp_transport_client::{Exchange, Peer, exchange};
use rmcp::ErrorData;
use rmcp::model::{CallToolResult, ContentBlock};
use serde::Serialize;
use serde_json::Value;
use std::sync::Arc;

#[derive(Debug, Serialize)]
pub(super) struct PromError {
    pub(super) error: String,
    pub(super) error_type: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) status: Option<u16>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) warnings: Vec<String>,
}

pub(super) fn err_validation(msg: impl Into<String>) -> PromError {
    PromError {
        error: msg.into(),
        error_type: "validation",
        status: None,
        warnings: Vec::new(),
    }
}

pub(super) struct Ok2 {
    pub(super) data: Value,
    pub(super) warnings: Vec<String>,
    #[allow(dead_code)]
    status: u16,
}

pub(super) async fn get_api(
    cfg: &Arc<Config>,
    path: &str,
    params: &[(String, String)],
) -> Result<Ok2, PromError> {
    let mut url = format!("{}{}", cfg.base_url, path);
    let qs = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(params.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .finish();
    if !qs.is_empty() {
        url.push('?');
        url.push_str(&qs);
    }

    let max = cfg.max_response_bytes;
    let answered = exchange(
        Unit::new(Operation::PrometheusRequest).with_backend("prometheus"),
        cfg.client.get(&url),
        Peer::HostAndPath,
        |resp| read_api(resp, max),
    )
    .await;
    match answered {
        Ok(ok) => Ok(ok),
        Err(Exchange::Read(error)) => Err(error),
        Err(Exchange::Unsent(e)) => Err(unsent(&e)),
    }
}

/// The upstream could not be reached; the error names no URL.
pub(super) fn unsent(e: &reqwest::Error) -> PromError {
    let (error, error_type) = if e.is_timeout() {
        (format!("upstream timeout ({e})"), "timeout")
    } else {
        (format!("upstream unreachable ({e})"), "upstream_http")
    };
    PromError {
        error,
        error_type,
        status: None,
        warnings: Vec::new(),
    }
}

/// The answer's status and its bounded JSON body, read inside the outbound unit.
async fn read_api(resp: reqwest::Response, max: usize) -> Result<Ok2, PromError> {
    let status = resp.status();
    if status.as_u16() >= 400 {
        let body_text = read_capped(resp, max)
            .await
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        let body_error = serde_json::from_str::<Value>(&body_text)
            .ok()
            .and_then(|v| {
                v.get("error")
                    .or_else(|| v.get("errorType"))
                    .and_then(|s| s.as_str())
                    .map(String::from)
            })
            .unwrap_or_else(|| body_text.chars().take(512).collect());
        return Err(PromError {
            error: if body_error.is_empty() {
                format!("HTTP {}", status.as_u16())
            } else {
                body_error
            },
            error_type: "upstream_http",
            status: Some(status.as_u16()),
            warnings: Vec::new(),
        });
    }

    let bytes = read_capped(resp, max).await?;
    let body: Value = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(e) => {
            return Err(PromError {
                error: format!("upstream returned non-JSON: {e}"),
                error_type: "upstream_json",
                status: Some(status.as_u16()),
                warnings: Vec::new(),
            });
        }
    };

    let warnings: Vec<String> = body
        .get("warnings")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();

    if body.get("status").and_then(|s| s.as_str()) == Some("error") {
        let msg = body
            .get("error")
            .or_else(|| body.get("errorType"))
            .and_then(|s| s.as_str())
            .unwrap_or("unknown error")
            .to_string();
        return Err(PromError {
            error: msg,
            error_type: "upstream_api",
            status: Some(status.as_u16()),
            warnings,
        });
    }

    let data = match body.get("data") {
        Some(d) => d.clone(),
        None => {
            return Err(PromError {
                error: "missing data field in response".into(),
                error_type: "upstream_json",
                status: Some(status.as_u16()),
                warnings,
            });
        }
    };

    Ok(Ok2 {
        data,
        warnings,
        status: status.as_u16(),
    })
}

/// Streams the body under `max` bytes, so a wide query errors instead of exhausting memory.
pub(super) async fn read_capped(
    mut resp: reqwest::Response,
    max: usize,
) -> Result<Vec<u8>, PromError> {
    let status = Some(resp.status().as_u16());
    let too_large = || PromError {
        error: "upstream response exceeds max_response_bytes; narrow the query, range or step"
            .into(),
        error_type: "upstream_too_large",
        status,
        warnings: Vec::new(),
    };
    if resp.content_length().is_some_and(|n| n > max as u64) {
        return Err(too_large());
    }
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| PromError {
        error: format!("upstream body read failed ({})", e.without_url()),
        error_type: "upstream_http",
        status,
        warnings: Vec::new(),
    })? {
        if chunk.len() > max.saturating_sub(body.len()) {
            return Err(too_large());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

pub(super) fn json_err(e: &PromError) -> Result<CallToolResult, ErrorData> {
    let text = serde_json::to_string(e).map_err(|e| tool_internal(format!("serialize: {e}")))?;
    Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
}

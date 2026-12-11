use mcp_backend_shared::errors::tool_internal;
use mcp_trace_context::{Operation, Unit};
use mcp_transport_client::{Exchange, Peer, exchange};
use rmcp::{
    ErrorData,
    model::{CallToolResult, ContentBlock},
};
use serde_json::Value;
use url::Url;

pub struct Upstream {
    base: Url,
    client: reqwest::Client,
    max_bytes: usize,
    secrets: Vec<String>,
}

impl Upstream {
    pub fn new(base: Url, client: reqwest::Client, max_bytes: usize, secrets: Vec<String>) -> Self {
        Self {
            base,
            client,
            max_bytes,
            secrets,
        }
    }

    // Callers construct these segments from fixed routes and validated opaque identifiers.
    pub async fn read(
        &self,
        segments: &[&str],
        query: &[(String, String)],
        body: Option<&Value>,
        metadata: bool,
    ) -> Result<CallToolResult, ErrorData> {
        let mut url = self.base.clone();
        {
            let mut path = url
                .path_segments_mut()
                .map_err(|_| tool_internal("invalid upstream base URL"))?;
            path.pop_if_empty();
            for segment in segments {
                path.push(segment);
            }
        }
        if !query.is_empty() {
            url.query_pairs_mut()
                .extend_pairs(query.iter().map(|(key, value)| (key, value)));
        }
        let request = if let Some(body) = body {
            self.client.post(url).json(body)
        } else {
            self.client.get(url)
        };
        let max_bytes = self.max_bytes;
        let (is_text, bytes) = exchange(
            Unit::new(Operation::OpenobserveRequest).with_backend("openobserve"),
            request,
            Peer::Host,
            |response| read_body(response, max_bytes),
        )
        .await
        .map_err(|error| match error {
            Exchange::Read(error) => error,
            Exchange::Unsent(_) => {
                tool_internal("OpenObserve request failed; check upstream health and TLS")
            }
        })?;
        let mut value: Value = if is_text {
            Value::String(
                String::from_utf8(bytes)
                    .map_err(|_| tool_internal("OpenObserve returned invalid UTF-8 text"))?,
            )
        } else {
            serde_json::from_slice(&bytes)
                .map_err(|_| tool_internal("OpenObserve returned invalid JSON"))?
        };
        if value.get("status").and_then(Value::as_str) == Some("error") {
            return Err(tool_internal(
                "OpenObserve query failed; upstream error details are withheld",
            ));
        }
        if metadata {
            crate::redact::credentials(&mut value);
        }
        crate::redact::upstream_secrets(&mut value, &self.secrets);
        Ok(CallToolResult::success(vec![ContentBlock::text(
            value.to_string(),
        )]))
    }
}

/// The answer's status and its body of at most `max_bytes`, read inside the outbound unit;
/// `true` when the body is plain text rather than JSON.
async fn read_body(
    mut response: reqwest::Response,
    max_bytes: usize,
) -> Result<(bool, Vec<u8>), ErrorData> {
    let too_large = || {
        tool_internal(
            "OpenObserve response exceeds max_response_bytes; paginate or narrow the read",
        )
    };
    if !response.status().is_success() {
        return Err(tool_internal(format!(
            "OpenObserve returned HTTP {}; no upstream error body is exposed",
            response.status().as_u16()
        )));
    }
    if response
        .content_length()
        .is_some_and(|length| length > max_bytes as u64)
    {
        return Err(too_large());
    }
    let is_text = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("text/plain"));
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| tool_internal("OpenObserve response read failed"))?
    {
        if chunk.len() > max_bytes.saturating_sub(bytes.len()) {
            return Err(too_large());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok((is_text, bytes))
}

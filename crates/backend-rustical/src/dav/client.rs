use mcp_backend_shared::errors::{tool_internal, tool_invalid};
use mcp_trace_context::{Operation, Unit};
use mcp_transport_client::{Exchange, Peer, exchange};
use reqwest::{Method, header};
use rmcp::ErrorData;
use url::Url;

/// The Rustical account a request acts as: a linked app token, never a shared identity.
#[derive(Clone, Copy)]
pub(crate) struct Account<'a> {
    pub name: &'a str,
    pub secret: &'a str,
}

pub(crate) struct Reply {
    pub status: u16,
    /// Whether the request tried to change something, which decides how a 403 reads.
    pub write: bool,
    pub etag: Option<String>,
    pub body: String,
}

pub(crate) struct Dav {
    base: Url,
    client: reqwest::Client,
    max_bytes: usize,
}

impl Dav {
    pub fn new(base: Url, client: reqwest::Client, max_bytes: usize) -> Self {
        Self {
            base,
            client,
            max_bytes,
        }
    }
    pub fn base(&self) -> &Url {
        &self.base
    }
    pub fn max_bytes(&self) -> usize {
        self.max_bytes
    }
    /// Percent-encodes each segment, so an identifier can never add or leave a path level.
    pub fn url(&self, segments: &[&str], collection: bool) -> Result<Url, ErrorData> {
        let mut url = self.base.clone();
        {
            let mut path = url
                .path_segments_mut()
                .map_err(|_| tool_internal("invalid Rustical base URL"))?;
            path.clear();
            for segment in segments {
                path.push(segment);
            }
            if collection {
                path.push("");
            }
        }
        Ok(url)
    }

    pub async fn send(
        &self,
        account: Option<Account<'_>>,
        method: &str,
        url: Url,
        headers: &[(&str, &str)],
        body: Option<(&'static str, String)>,
    ) -> Result<Reply, ErrorData> {
        let write = matches!(
            method,
            "PUT" | "DELETE" | "PROPPATCH" | "MKCOL" | "MKCALENDAR"
        );
        let method = Method::from_bytes(method.as_bytes())
            .map_err(|_| tool_internal("invalid DAV method"))?;
        let mut request = self.client.request(method, url);
        if let Some(account) = account {
            request = request.basic_auth(account.name, Some(account.secret));
        }
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        if let Some((kind, text)) = body {
            request = request.header(header::CONTENT_TYPE, kind).body(text);
        }
        let max_bytes = self.max_bytes;
        let (status, etag, body) = exchange(
            Unit::new(Operation::CaldavRequest).with_backend("rustical"),
            request,
            Peer::Host,
            |response| read_reply(response, max_bytes),
        )
        .await
        .map_err(|error| match error {
            Exchange::Read(error) => error,
            Exchange::Unsent(_) => {
                tool_internal("Rustical request failed; check upstream health and TLS")
            }
        })?;
        Ok(Reply {
            status,
            write,
            etag,
            body,
        })
    }
}

fn too_large() -> ErrorData {
    tool_invalid("Rustical response exceeds max_response_bytes; narrow the range or calendars")
}

impl Reply {
    /// Maps upstream refusals to messages that hold no upstream body.
    pub fn ensure_ok(self, what: &str) -> Result<Self, ErrorData> {
        match self.status {
            200..=299 => Ok(self),
            401 => Err(tool_invalid(format!(
                "Rustical refused the linked account for {what}; if its app token or membership was removed, authorize this client again"
            ))),
            403 if self.body.contains("valid-calendar-data") => Err(tool_invalid(format!(
                "Rustical rejected the calendar data for {what}"
            ))),
            403 if self.write => Err(tool_invalid(format!("Rustical refused to change {what}"))),
            403 => Err(tool_invalid(format!(
                "Rustical denied the linked account access to {what}; it may have lost that calendar"
            ))),
            409 => Err(tool_invalid(format!(
                "{what} conflicts with an existing object with the same UID"
            ))),
            404 | 410 => Err(tool_invalid(format!("not found: {what}"))),
            412 => Err(tool_invalid(format!(
                "{what} changed since it was read; read it again and retry with its etag"
            ))),
            413 | 507 => Err(tool_invalid(format!("Rustical cannot store {what}"))),
            code => Err(tool_internal(format!(
                "Rustical returned HTTP {code} for {what}; no upstream body is exposed"
            ))),
        }
    }
}

/// The status, etag and body of at most `max_bytes` of one answer, read inside the outbound
/// unit. The status is the caller's to judge, so every body is read.
async fn read_reply(
    mut response: reqwest::Response,
    max_bytes: usize,
) -> Result<(u16, Option<String>, String), ErrorData> {
    let status = response.status().as_u16();
    let etag = response
        .headers()
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .filter(|v| v.len() <= 256)
        .map(str::to_owned);
    if response
        .content_length()
        .is_some_and(|n| n > max_bytes as u64)
    {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| tool_internal("Rustical response read failed"))?
    {
        if chunk.len() > max_bytes.saturating_sub(bytes.len()) {
            return Err(too_large());
        }
        bytes.extend_from_slice(&chunk);
    }
    let body = String::from_utf8(bytes)
        .map_err(|_| tool_internal("Rustical returned a body that is not UTF-8"))?;
    Ok((status, etag, body))
}

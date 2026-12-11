use mcp_backend_shared::errors::tool_invalid;
use rmcp::ErrorData;
use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct Page<T> {
    pub items: Vec<T>,
    pub total: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// Calendars that failed upstream; the rest of the page is still complete for the others.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unavailable: Vec<String>,
    /// Series Rustical stopped expanding at its cap; a narrower range shows the rest.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub capped: Vec<String>,
}

pub(crate) fn limit(requested: Option<usize>, max: usize) -> usize {
    requested.unwrap_or(50).clamp(1, max)
}

pub(crate) fn offset(cursor: Option<&str>) -> Result<usize, ErrorData> {
    match cursor {
        None => Ok(0),
        Some(c) => c
            .parse::<usize>()
            .ok()
            .filter(|n| *n <= 1_000_000)
            .ok_or_else(|| tool_invalid("invalid cursor")),
    }
}

pub(crate) fn page<T>(
    mut items: Vec<T>,
    offset: usize,
    limit: usize,
    unavailable: Vec<String>,
) -> Page<T> {
    let total = items.len();
    let items = if offset >= total {
        Vec::new()
    } else {
        items.drain(offset..total.min(offset + limit)).collect()
    };
    let next = offset + limit;
    Page {
        items,
        total,
        next_cursor: (next < total).then(|| next.to_string()),
        unavailable,
        capped: Vec::new(),
    }
}

/// A lowercase search needle; matching is plain substring search.
pub(crate) fn needle(query: Option<&str>) -> Result<Option<String>, ErrorData> {
    match query.map(str::trim).filter(|q| !q.is_empty()) {
        None => Ok(None),
        Some(q) if q.chars().count() <= 200 => Ok(Some(q.to_lowercase())),
        Some(_) => Err(tool_invalid("query exceeds 200 characters")),
    }
}

pub(crate) fn is_match(needle: Option<&str>, fields: &[Option<&str>]) -> bool {
    needle.is_none_or(|n| {
        fields
            .iter()
            .flatten()
            .any(|f| f.to_lowercase().contains(n))
    })
}

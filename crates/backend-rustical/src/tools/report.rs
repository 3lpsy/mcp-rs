//! calendar-query REPORTs over the granted calendars.
use crate::{
    dav::{CalendarRef, parse_multistatus},
    ical::Component,
    scope::account,
    server::Config,
};
use mcp_backend_shared::errors::tool_invalid;
use mcp_grants::Grant;
use rmcp::ErrorData;

const XML: &str = "application/xml; charset=utf-8";

/// Rustical stops expanding one series at this many occurrences.
pub(crate) const EXPANSION_CAP: usize = 1024;

pub(crate) struct Found {
    pub id: String,
    pub etag: Option<String>,
    pub calendar: Component,
}

/// Runs a calendar-query; objects outside the calendar or unreadable data are skipped.
pub(crate) async fn query(
    cfg: &Config,
    grant: &Grant,
    cal: &CalendarRef,
    body: String,
) -> Result<(Vec<Found>, usize), ErrorData> {
    let reply = cfg
        .dav
        .send(
            Some(account(grant)),
            "REPORT",
            cal.collection(&cfg.dav)?,
            &[("Depth", "1")],
            Some((XML, body)),
        )
        .await?
        .ensure_ok(&format!("calendar {}", cal.id()))?;
    let found = parse_multistatus(&reply.body)?
        .into_iter()
        .filter_map(|entry| {
            Some(Found {
                id: cal.object_id(&cfg.dav, &entry.href)?,
                calendar: Component::parse_calendar(entry.data.as_deref()?)?,
                etag: entry.etag,
            })
        })
        .collect();
    Ok((found, reply.body.len()))
}

/// Queries calendars eight at a time; each result stays with its calendar's position.
/// `max_response_bytes` also bounds the bodies of all calendars together.
pub(crate) async fn query_all(
    cfg: &Config,
    grant: &Grant,
    calendars: &[CalendarRef],
    body: &str,
) -> Result<Vec<Result<Vec<Found>, ErrorData>>, ErrorData> {
    let mut out = Vec::with_capacity(calendars.len());
    let mut total = 0usize;
    for chunk in calendars.chunks(8) {
        let pending = chunk
            .iter()
            .map(|cal| query(cfg, grant, cal, body.to_owned()))
            .collect::<Vec<_>>();
        for reply in futures::future::join_all(pending).await {
            out.push(reply.map(|(found, bytes)| {
                total = total.saturating_add(bytes);
                found
            }));
        }
        if total > cfg.dav.max_bytes() {
            return Err(tool_invalid(
                "Rustical responses exceed max_response_bytes together; narrow the range or calendars",
            ));
        }
    }
    Ok(out)
}

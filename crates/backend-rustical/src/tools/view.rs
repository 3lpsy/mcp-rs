//! What tools return for an event or task. Times show in the call's zone.
use crate::ical::{Component, When, duration};
use jiff::{SignedDuration, Timestamp, tz::TimeZone};
use serde::Serialize;

const LIST_TEXT: usize = 500;
const FULL_TEXT: usize = 20000;

#[derive(Serialize)]
pub(crate) struct EventView {
    pub calendar_id: String,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub start: String,
    pub end: String,
    pub all_day: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Set on one occurrence of a recurring series.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rrule: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edited_occurrences: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
}

pub(crate) struct Timed<T> {
    pub start: Timestamp,
    pub end: Timestamp,
    pub view: T,
}

fn clip(text: Option<String>, max: usize) -> Option<String> {
    text.filter(|t| !t.is_empty())
        .map(|t| match t.char_indices().nth(max) {
            Some((at, _)) => format!("{}...", &t[..at]),
            None => t,
        })
}

fn when(item: &Component, name: &str) -> Option<When> {
    item.get(name).and_then(When::parse)
}

/// An event's span: DTEND, else DTSTART plus DURATION, else one day for dates.
pub(crate) fn event(
    calendar_id: &str,
    id: &str,
    item: &Component,
    tz: &TimeZone,
    full: bool,
) -> Option<Timed<EventView>> {
    let start = when(item, "DTSTART")?;
    let start_at = start.instant(tz)?;
    let explicit = when(item, "DTEND");
    let end_at = match (
        &explicit,
        item.get("DURATION").and_then(|d| duration(&d.value)),
    ) {
        (Some(end), _) => end.instant(tz)?,
        (None, Some(length)) => start_at.checked_add(length).ok()?,
        (None, None) if start.is_date() => {
            start_at.checked_add(SignedDuration::from_hours(24)).ok()?
        }
        (None, None) => start_at,
    };
    let end_view = match explicit {
        Some(end) => end.view(tz),
        None if start.is_date() => end_at.to_zoned(tz.clone()).date().to_string(),
        None => When::Fixed(end_at.to_zoned(tz.clone())).view(tz),
    };
    let max = if full { FULL_TEXT } else { LIST_TEXT };
    let view = EventView {
        calendar_id: calendar_id.into(),
        id: id.into(),
        summary: clip(item.text("SUMMARY"), max),
        start: start.view(tz),
        end: end_view,
        all_day: start.is_date(),
        location: clip(item.text("LOCATION"), max),
        description: clip(item.text("DESCRIPTION"), max),
        status: item.text("STATUS"),
        occurrence: when(item, "RECURRENCE-ID").map(|w| w.view(tz)),
        rrule: full
            .then(|| item.get("RRULE").map(|p| p.value.clone()))
            .flatten(),
        timezone: full.then(|| start.zone_name()).flatten(),
        edited_occurrences: None,
        etag: None,
    };
    Some(Timed {
        start: start_at,
        end: end_at,
        view,
    })
}

#[derive(Serialize)]
pub(crate) struct TaskView {
    pub calendar_id: String,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub status: String,
    pub completed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rrule: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
}

pub(crate) fn status(item: &Component) -> String {
    item.text("STATUS")
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "NEEDS-ACTION".into())
}

/// The view and its due instant, which orders the task list.
pub(crate) fn task(
    calendar_id: &str,
    id: &str,
    item: &Component,
    tz: &TimeZone,
    full: bool,
) -> (Option<Timestamp>, TaskView) {
    let due = when(item, "DUE");
    let status = status(item);
    let max = if full { FULL_TEXT } else { LIST_TEXT };
    let view = TaskView {
        calendar_id: calendar_id.into(),
        id: id.into(),
        summary: clip(item.text("SUMMARY"), max),
        completed: status == "COMPLETED",
        status,
        due: due.as_ref().map(|w| w.view(tz)),
        start: when(item, "DTSTART").map(|w| w.view(tz)),
        completed_at: when(item, "COMPLETED").map(|w| w.view(tz)),
        priority: item
            .get("PRIORITY")
            .and_then(|p| p.value.trim().parse().ok())
            .filter(|p| (1..=9).contains(p)),
        description: clip(item.text("DESCRIPTION"), max),
        rrule: item.get("RRULE").map(|p| p.value.clone()),
        etag: None,
    };
    (due.and_then(|w| w.instant(tz)), view)
}

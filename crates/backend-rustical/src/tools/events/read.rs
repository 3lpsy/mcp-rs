use crate::tools::{
    args::{GetArgs, ListEventsArgs},
    objects, page, report,
    view::{self, Timed},
};
use crate::{
    dav::events_query,
    ical::{Component, parse_input, stamp, zone},
    scope::{self, EVENTS},
    server::Config,
};
use jiff::{SignedDuration, tz::TimeZone};
use mcp_backend_shared::{
    errors::{tool_internal, tool_invalid},
    json_result,
};
use mcp_grants::{Access, Grant};
use rmcp::{ErrorData, model::CallToolResult};

/// Lists occurrences in a range. Rustical expands recurrences with a time-range REPORT.
pub(crate) async fn list(
    cfg: &Config,
    grant: &Grant,
    a: ListEventsArgs,
) -> Result<CallToolResult, ErrorData> {
    let tz = zone(a.timezone.as_deref().unwrap_or(&cfg.default_timezone))?;
    let start = parse_input(&a.start, "start")?.instant(&tz)?;
    let end = parse_input(&a.end, "end")?.instant(&tz)?;
    if end <= start {
        return Err(tool_invalid("end must be after start"));
    }
    if end.duration_since(start) > SignedDuration::from_hours(24 * cfg.max_range_days as i64) {
        return Err(tool_invalid(format!(
            "the range may span at most {} days",
            cfg.max_range_days
        )));
    }
    let calendars = scope::readable(grant, a.calendar_ids.as_deref(), EVENTS)?;
    let needle = page::needle(a.query.as_deref())?;
    let (offset, limit) = (
        page::offset(a.cursor.as_deref())?,
        page::limit(a.limit, cfg.max_results),
    );
    // Rustical compares floating and all-day values as UTC, so the REPORT asks a day wider on each
    // side and the overlap check below decides in the display zone.
    let pad = SignedDuration::from_hours(24);
    let (wide_start, wide_end) = (start.checked_sub(pad), end.checked_add(pad));
    let (Ok(wide_start), Ok(wide_end)) = (wide_start, wide_end) else {
        return Err(tool_invalid("time is out of range"));
    };
    let body = events_query(&stamp(wide_start), &stamp(wide_end));
    let replies = report::query_all(cfg, grant, &calendars, &body).await?;
    let (mut items, mut unavailable, mut capped) = (Vec::new(), Vec::new(), Vec::new());
    for (cal, reply) in calendars.iter().zip(replies) {
        let found = match reply {
            Ok(found) => found,
            Err(e) if calendars.len() == 1 => return Err(e),
            Err(_) => {
                unavailable.push(cal.id());
                continue;
            }
        };
        for object in found {
            if object.calendar.items("VEVENT").count() >= report::EXPANSION_CAP {
                capped.push(format!("{}/{}", cal.id(), object.id));
            }
            for item in object.calendar.items("VEVENT") {
                let text = ["SUMMARY", "LOCATION", "DESCRIPTION"].map(|n| item.text(n));
                if !page::is_match(needle.as_deref(), &text.each_ref().map(Option::as_deref)) {
                    continue;
                }
                let Some(mut t) = view::event(&cal.id(), &object.id, item, &tz, false) else {
                    continue;
                };
                if t.start < end && (t.end > start || t.start >= start) {
                    t.view.etag = object.etag.clone();
                    items.push(t);
                }
            }
        }
    }
    items.sort_by(|a, b| {
        (a.start, &a.view.calendar_id, &a.view.id, &a.view.occurrence).cmp(&(
            b.start,
            &b.view.calendar_id,
            &b.view.id,
            &b.view.occurrence,
        ))
    });
    let views = items.into_iter().map(|t| t.view).collect();
    let mut page = page::page(views, offset, limit, unavailable);
    page.capped = capped;
    json_result(&page)
}

fn master(calendar: &Component) -> Option<&Component> {
    let mut events = calendar.items("VEVENT");
    let first = events.next();
    calendar
        .items("VEVENT")
        .find(|c| !c.is_present("RECURRENCE-ID"))
        .or(first)
}

pub(super) fn respond(
    cal_id: &str,
    id: &str,
    calendar: &Component,
    tz: &TimeZone,
    etag: Option<String>,
) -> Result<CallToolResult, ErrorData> {
    let item = master(calendar).ok_or_else(|| tool_internal("event data is missing"))?;
    let Timed { mut view, .. } = view::event(cal_id, id, item, tz, true)
        .ok_or_else(|| tool_invalid("the event has no start this server can read"))?;
    let edited = calendar
        .items("VEVENT")
        .filter(|c| c.is_present("RECURRENCE-ID"))
        .count();
    view.edited_occurrences = (edited > 0).then_some(edited);
    view.etag = etag;
    json_result(&view)
}

pub(crate) async fn get(
    cfg: &Config,
    grant: &Grant,
    a: GetArgs,
) -> Result<CallToolResult, ErrorData> {
    let cal = scope::calendar(grant, &a.calendar_id, EVENTS, Access::Read)?;
    let tz = zone(a.timezone.as_deref().unwrap_or(&cfg.default_timezone))?;
    let loaded = objects::load(cfg, grant, &cal, &a.id, EVENTS).await?;
    respond(&cal.id(), &a.id, &loaded.calendar, &tz, Some(loaded.etag))
}

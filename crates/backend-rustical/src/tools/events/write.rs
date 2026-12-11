use super::read::respond;
use crate::tools::{
    args::{CreateEventArgs, UpdateEventArgs},
    objects::{self, DESCRIPTION_MAX, SUMMARY_MAX, Write, patch_text, required_text},
    view,
};
use crate::{
    ical::{Component, Input, Property, When, parse_input, rrule, zone},
    scope::{self, EVENTS},
    server::Config,
};
use jiff::{SignedDuration, Span, tz::TimeZone};
use mcp_backend_shared::errors::tool_invalid;
use mcp_grants::{Access, Grant};
use rmcp::{ErrorData, model::CallToolResult};

/// Both ends must be dates or both times, and the end must come later.
fn span(
    start: Input,
    end: Input,
    tz: &TimeZone,
    tz_name: &str,
) -> Result<[Property; 2], ErrorData> {
    if start.is_date() != end.is_date() {
        return Err(tool_invalid(
            "start and end must both be dates or both be times",
        ));
    }
    if end.instant(tz)? <= start.instant(tz)? {
        return Err(tool_invalid("end must be after start"));
    }
    Ok([
        start.property("DTSTART", tz, tz_name)?,
        end.property("DTEND", tz, tz_name)?,
    ])
}

/// The end that keeps `length` (days for dates, else exact time) or the default of a day or an hour.
fn end_after(
    start: Input,
    tz: &TimeZone,
    length: Option<(bool, SignedDuration)>,
) -> Result<Input, ErrorData> {
    let out_of_range = || tool_invalid("time is out of range");
    match (start, length) {
        (Input::Date(d), Some((true, len))) => {
            let days = (len.as_secs() / 86400).max(1);
            d.checked_add(Span::new().days(days))
                .map(Input::Date)
                .map_err(|_| out_of_range())
        }
        (Input::Date(d), _) => d.tomorrow().map(Input::Date).map_err(|_| out_of_range()),
        (other, length) => {
            let len = length
                .filter(|(date, _)| !date)
                .map_or(SignedDuration::from_hours(1), |l| l.1);
            let at = other
                .instant(tz)?
                .checked_add(len)
                .map_err(|_| out_of_range())?;
            Ok(Input::Instant(at))
        }
    }
}

/// A floating or non-IANA start keeps its form: the new end copies its parameters, TZID included.
fn end_like(start: &Property, end: Input) -> Result<Option<Property>, ErrorData> {
    let from = match When::parse(start) {
        Some(When::Floating(dt) | When::Foreign(_, dt)) => dt,
        _ => return Ok(None),
    };
    let Input::Local(to) = end else {
        return Ok(None);
    };
    if to <= from {
        return Err(tool_invalid("end must be after start"));
    }
    let mut dtend = start.clone();
    dtend.name = "DTEND".into();
    dtend.value = to.strftime("%Y%m%dT%H%M%S").to_string();
    Ok(Some(dtend))
}

pub(crate) async fn create(
    cfg: &Config,
    grant: &Grant,
    a: CreateEventArgs,
) -> Result<CallToolResult, ErrorData> {
    let cal = scope::calendar(grant, &a.calendar_id, EVENTS, Access::Write)?;
    let tz_name = a
        .timezone
        .clone()
        .unwrap_or_else(|| cfg.default_timezone.clone());
    let tz = zone(&tz_name)?;
    let summary = required_text(&a.summary, "summary", SUMMARY_MAX)?;
    let start = parse_input(&a.start, "start")?;
    let end = match &a.end {
        Some(end) => parse_input(end, "end")?,
        None => end_after(start, &tz, None)?,
    };
    let uid = objects::new_uid()?;
    let mut item = Component::new("VEVENT");
    item.set(Property::new("UID", uid.clone()));
    objects::touch(&mut item, true);
    for prop in span(start, end, &tz, &tz_name)? {
        item.set(prop);
    }
    item.set(Property::text("SUMMARY", &summary));
    patch_text(&mut item, "LOCATION", a.location.as_deref(), SUMMARY_MAX)?;
    patch_text(
        &mut item,
        "DESCRIPTION",
        a.description.as_deref(),
        DESCRIPTION_MAX,
    )?;
    if let Some(rule) = a.rrule.as_deref().filter(|r| !r.trim().is_empty()) {
        item.set(Property::new("RRULE", rrule(rule)?));
    }
    let data = objects::wrap(item);
    let etag = objects::store(cfg, grant, &cal, &uid, &data, Write::Create).await?;
    respond(&cal.id(), &uid, &data, &tz, etag)
}

/// Edits the series master; moving the start of a series with edited occurrences is refused.
pub(crate) async fn update(
    cfg: &Config,
    grant: &Grant,
    a: UpdateEventArgs,
) -> Result<CallToolResult, ErrorData> {
    let cal = scope::calendar(grant, &a.calendar_id, EVENTS, Access::Write)?;
    let fields = [
        &a.summary,
        &a.start,
        &a.end,
        &a.location,
        &a.description,
        &a.rrule,
    ];
    if fields.iter().all(|f| f.is_none()) {
        return Err(tool_invalid("nothing to change"));
    }
    let mut loaded = objects::load(cfg, grant, &cal, &a.id, EVENTS).await?;
    objects::ensure_current(a.etag.as_deref(), &loaded.etag)?;
    let edited = loaded
        .calendar
        .items("VEVENT")
        .any(|c| c.is_present("RECURRENCE-ID"));
    if edited && (a.start.is_some() || a.rrule.is_some()) {
        return Err(tool_invalid(
            "this series has edited occurrences; change its start or rule in a calendar client",
        ));
    }
    let item = loaded.calendar.master_mut("VEVENT").ok_or_else(|| {
        tool_invalid("this object holds only edited occurrences; edit it in a calendar client")
    })?;
    let stored = item
        .get("DTSTART")
        .and_then(When::parse)
        .and_then(|w| w.zone_name())
        .filter(|name| zone(name).is_ok());
    let tz_name = a
        .timezone
        .clone()
        .or(stored)
        .unwrap_or_else(|| cfg.default_timezone.clone());
    let tz = zone(&tz_name)?;
    if a.start.is_some() || a.end.is_some() {
        let old = view::event("", "", item, &tz, false)
            .ok_or_else(|| tool_invalid("the event has no start this server can read"))?;
        let all_day = old.view.all_day;
        match (&a.start, &a.end) {
            (Some(s), end) => {
                let start = parse_input(s, "start")?;
                let end = match end {
                    Some(e) => parse_input(e, "end")?,
                    None => end_after(
                        start,
                        &tz,
                        Some((all_day, old.end.duration_since(old.start))),
                    )?,
                };
                for prop in span(start, end, &tz, &tz_name)? {
                    item.set(prop);
                }
            }
            // DTSTART stays as stored, so a floating or non-IANA start never moves.
            (None, Some(e)) => {
                let end = parse_input(e, "end")?;
                if end.is_date() != all_day {
                    return Err(tool_invalid(
                        "end must be a date for an all-day event and a time otherwise",
                    ));
                }
                let stored = item.get("DTSTART").cloned();
                let keep_form = a.timezone.is_none();
                let dtend = match stored.filter(|_| keep_form) {
                    Some(start) => end_like(&start, end)?,
                    None => None,
                };
                let dtend = match dtend {
                    Some(dtend) => dtend,
                    None if end.instant(&tz)? <= old.start => {
                        return Err(tool_invalid("end must be after start"));
                    }
                    None => end.property("DTEND", &tz, &tz_name)?,
                };
                item.set(dtend);
            }
            (None, None) => {}
        }
        item.remove("DURATION");
    }
    if let Some(summary) = &a.summary {
        item.set(Property::text(
            "SUMMARY",
            &required_text(summary, "summary", SUMMARY_MAX)?,
        ));
    }
    patch_text(item, "LOCATION", a.location.as_deref(), SUMMARY_MAX)?;
    patch_text(
        item,
        "DESCRIPTION",
        a.description.as_deref(),
        DESCRIPTION_MAX,
    )?;
    match a.rrule.as_deref().map(str::trim) {
        Some("") => ["RRULE", "RDATE", "EXDATE"]
            .iter()
            .for_each(|n| item.remove(n)),
        Some(rule) => item.set(Property::new("RRULE", rrule(rule)?)),
        None => {}
    }
    objects::touch(item, false);
    let etag = objects::store(
        cfg,
        grant,
        &cal,
        &a.id,
        &loaded.calendar,
        Write::Replace(&loaded.etag),
    )
    .await?;
    respond(&cal.id(), &a.id, &loaded.calendar, &tz, etag)
}

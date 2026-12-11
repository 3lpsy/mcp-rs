use super::read::respond;
use crate::tools::{
    args::{CompleteTaskArgs, CreateTaskArgs, UpdateTaskArgs},
    objects::{self, DESCRIPTION_MAX, SUMMARY_MAX, Write, patch_text, required_text},
};
use crate::{
    ical::{Component, Property, When, parse_input, stamp, zone},
    scope::{self, TASKS},
    server::Config,
};
use jiff::{Timestamp, tz::TimeZone};
use mcp_backend_shared::errors::tool_invalid;
use mcp_grants::{Access, Grant};
use rmcp::{ErrorData, model::CallToolResult};

fn priority(value: Option<u8>, item: &mut Component) -> Result<(), ErrorData> {
    match value {
        None => Ok(()),
        Some(0) => {
            item.remove("PRIORITY");
            Ok(())
        }
        Some(p @ 1..=9) => {
            item.set(Property::new("PRIORITY", p.to_string()));
            Ok(())
        }
        Some(_) => Err(tool_invalid("priority must be 0 to 9")),
    }
}

/// Sets DUE or DTSTART from a tool value; an empty value removes it.
fn time(
    item: &mut Component,
    name: &str,
    value: Option<&str>,
    tz: &TimeZone,
    tz_name: &str,
) -> Result<(), ErrorData> {
    match value.map(str::trim) {
        None => {}
        Some("") => item.remove(name),
        Some(v) => {
            item.set(parse_input(v, &name.to_ascii_lowercase())?.property(name, tz, tz_name)?)
        }
    }
    Ok(())
}

pub(crate) async fn create(
    cfg: &Config,
    grant: &Grant,
    a: CreateTaskArgs,
) -> Result<CallToolResult, ErrorData> {
    let cal = scope::calendar(grant, &a.calendar_id, TASKS, Access::Write)?;
    let tz_name = a
        .timezone
        .clone()
        .unwrap_or_else(|| cfg.default_timezone.clone());
    let tz = zone(&tz_name)?;
    let uid = objects::new_uid()?;
    let mut item = Component::new("VTODO");
    item.set(Property::new("UID", uid.clone()));
    objects::touch(&mut item, true);
    item.set(Property::text(
        "SUMMARY",
        &required_text(&a.summary, "summary", SUMMARY_MAX)?,
    ));
    item.set(Property::new("STATUS", "NEEDS-ACTION"));
    time(&mut item, "DTSTART", a.start.as_deref(), &tz, &tz_name)?;
    time(&mut item, "DUE", a.due.as_deref(), &tz, &tz_name)?;
    patch_text(
        &mut item,
        "DESCRIPTION",
        a.description.as_deref(),
        DESCRIPTION_MAX,
    )?;
    priority(a.priority, &mut item)?;
    let data = objects::wrap(item);
    let etag = objects::store(cfg, grant, &cal, &uid, &data, Write::Create).await?;
    respond(&cal.id(), &uid, &data, &tz, etag)
}

async fn edit<F>(
    cfg: &Config,
    grant: &Grant,
    (calendar_id, id, etag): (&str, &str, Option<&str>),
    tz_arg: Option<&str>,
    change: F,
) -> Result<CallToolResult, ErrorData>
where
    F: FnOnce(&mut Component, &TimeZone, &str) -> Result<(), ErrorData>,
{
    let cal = scope::calendar(grant, calendar_id, TASKS, Access::Write)?;
    let mut loaded = objects::load(cfg, grant, &cal, id, TASKS).await?;
    objects::ensure_current(etag, &loaded.etag)?;
    let item = loaded.calendar.master_mut("VTODO").ok_or_else(|| {
        tool_invalid("this object holds only edited occurrences; edit it in a calendar client")
    })?;
    let stored = ["DUE", "DTSTART"]
        .iter()
        .find_map(|n| {
            item.get(n)
                .and_then(When::parse)
                .and_then(|w| w.zone_name())
        })
        .filter(|name| zone(name).is_ok());
    let tz_name = tz_arg
        .map(str::to_owned)
        .or(stored)
        .unwrap_or_else(|| cfg.default_timezone.clone());
    let tz = zone(&tz_name)?;
    change(item, &tz, &tz_name)?;
    objects::touch(item, false);
    let etag = objects::store(
        cfg,
        grant,
        &cal,
        id,
        &loaded.calendar,
        Write::Replace(&loaded.etag),
    )
    .await?;
    respond(&cal.id(), id, &loaded.calendar, &tz, etag)
}

pub(crate) async fn update(
    cfg: &Config,
    grant: &Grant,
    a: UpdateTaskArgs,
) -> Result<CallToolResult, ErrorData> {
    if a.summary.is_none()
        && a.due.is_none()
        && a.start.is_none()
        && a.description.is_none()
        && a.priority.is_none()
    {
        return Err(tool_invalid("nothing to change"));
    }
    let target = (a.calendar_id.as_str(), a.id.as_str(), a.etag.as_deref());
    edit(
        cfg,
        grant,
        target,
        a.timezone.as_deref(),
        |item, tz, tz_name| {
            if let Some(summary) = &a.summary {
                item.set(Property::text(
                    "SUMMARY",
                    &required_text(summary, "summary", SUMMARY_MAX)?,
                ));
            }
            time(item, "DTSTART", a.start.as_deref(), tz, tz_name)?;
            time(item, "DUE", a.due.as_deref(), tz, tz_name)?;
            patch_text(
                item,
                "DESCRIPTION",
                a.description.as_deref(),
                DESCRIPTION_MAX,
            )?;
            priority(a.priority, item)
        },
    )
    .await
}

/// Completing a recurring task is refused: clients disagree on how a series advances.
pub(crate) async fn set_completed(
    cfg: &Config,
    grant: &Grant,
    a: CompleteTaskArgs,
) -> Result<CallToolResult, ErrorData> {
    let target = (a.calendar_id.as_str(), a.id.as_str(), a.etag.as_deref());
    edit(cfg, grant, target, None, |item, _, _| {
        if item.is_present("RRULE") {
            return Err(tool_invalid(
                "recurring tasks are completed in a calendar client",
            ));
        }
        if a.completed {
            item.set(Property::new("STATUS", "COMPLETED"));
            item.set(Property::new("COMPLETED", stamp(Timestamp::now())));
            item.set(Property::new("PERCENT-COMPLETE", "100"));
        } else {
            item.set(Property::new("STATUS", "NEEDS-ACTION"));
            item.remove("COMPLETED");
            item.remove("PERCENT-COMPLETE");
        }
        Ok(())
    })
    .await
}

//! Object reads and writes. Every write re-reads the object, so its kind is checked first.
use crate::{
    dav::{CalendarRef, is_object_id},
    ical::{Component, Property, stamp},
    scope::{Kind, account},
    server::Config,
};
use jiff::Timestamp;
use mcp_backend_shared::errors::{tool_internal, tool_invalid};
use mcp_grants::Grant;
use rmcp::ErrorData;

const ICS: &str = "text/calendar; charset=utf-8";
pub(crate) const SUMMARY_MAX: usize = 1000;
pub(crate) const DESCRIPTION_MAX: usize = 20000;

pub(crate) struct Loaded {
    pub calendar: Component,
    pub etag: String,
}

pub(crate) enum Write<'a> {
    Create,
    Replace(&'a str),
}

/// Reads one object; an object of the other kind reads as not found.
pub(crate) async fn load(
    cfg: &Config,
    grant: &Grant,
    cal: &CalendarRef,
    id: &str,
    kind: Kind,
) -> Result<Loaded, ErrorData> {
    if !is_object_id(id) {
        return Err(tool_invalid(format!("invalid {} id", kind.noun())));
    }
    let what = format!("{} {id}", kind.noun());
    let reply = cfg
        .dav
        .send(
            Some(account(grant)),
            "GET",
            cal.object(&cfg.dav, id)?,
            &[("Accept", "text/calendar")],
            None,
        )
        .await?
        .ensure_ok(&what)?;
    let calendar = Component::parse_calendar(&reply.body).ok_or_else(|| {
        tool_internal(format!(
            "{what} holds calendar data this server cannot read"
        ))
    })?;
    if calendar.items(kind.component()).next().is_none() {
        return Err(tool_invalid(format!("not found: {what}")));
    }
    let etag = reply
        .etag
        .ok_or_else(|| tool_internal("Rustical returned no ETag"))?;
    Ok(Loaded { calendar, etag })
}

/// Refuses a stale caller etag before anything is written.
pub(crate) fn ensure_current(given: Option<&str>, current: &str) -> Result<(), ErrorData> {
    let bare = |e: &str| {
        e.trim()
            .trim_start_matches("W/")
            .trim_matches('"')
            .to_owned()
    };
    match given {
        Some(g) if bare(g) != bare(current) => Err(tool_invalid(
            "the object changed since it was read; read it again and retry with its etag",
        )),
        _ => Ok(()),
    }
}

pub(crate) async fn store(
    cfg: &Config,
    grant: &Grant,
    cal: &CalendarRef,
    id: &str,
    data: &Component,
    mode: Write<'_>,
) -> Result<Option<String>, ErrorData> {
    let condition = match mode {
        Write::Create => ("If-None-Match", "*"),
        Write::Replace(etag) => ("If-Match", etag),
    };
    let reply = cfg
        .dav
        .send(
            Some(account(grant)),
            "PUT",
            cal.object(&cfg.dav, id)?,
            &[condition],
            Some((ICS, data.serialize())),
        )
        .await?
        .ensure_ok(&format!("object {id} in calendar {}", cal.id()))?;
    Ok(reply.etag)
}

pub(crate) async fn remove(
    cfg: &Config,
    grant: &Grant,
    cal: &CalendarRef,
    id: &str,
    etag: &str,
) -> Result<(), ErrorData> {
    cfg.dav
        .send(
            Some(account(grant)),
            "DELETE",
            cal.object(&cfg.dav, id)?,
            &[("If-Match", etag)],
            None,
        )
        .await?
        .ensure_ok(&format!("object {id} in calendar {}", cal.id()))?;
    Ok(())
}

/// A random UID that also names the object, so the two always match.
pub(crate) fn new_uid() -> Result<String, ErrorData> {
    use ring::rand::{SecureRandom, SystemRandom};
    let mut bytes = [0u8; 16];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| tool_internal("randomness unavailable"))?;
    Ok(hex::encode(bytes))
}

pub(crate) fn wrap(item: Component) -> Component {
    let mut cal = Component::new("VCALENDAR");
    cal.props.push(Property::new("VERSION", "2.0"));
    cal.props
        .push(Property::new("PRODID", "-//mcp-rs//rustical//EN"));
    cal.children.push(item);
    cal
}

/// Stamps a created or changed item; SEQUENCE grows on every change.
pub(crate) fn touch(item: &mut Component, created: bool) {
    let now = stamp(Timestamp::now());
    item.set(Property::new("DTSTAMP", now.clone()));
    item.set(Property::new("LAST-MODIFIED", now.clone()));
    if created {
        item.set(Property::new("CREATED", now));
        return;
    }
    let sequence = item
        .get("SEQUENCE")
        .and_then(|p| p.value.trim().parse::<u32>().ok())
        .unwrap_or(0);
    item.set(Property::new(
        "SEQUENCE",
        (sequence.saturating_add(1)).to_string(),
    ));
}

pub(crate) fn text_arg(value: &str, label: &str, max: usize) -> Result<String, ErrorData> {
    let value = value.trim();
    if value.chars().count() > max {
        return Err(tool_invalid(format!("{label} exceeds {max} characters")));
    }
    Ok(value.to_owned())
}

pub(crate) fn required_text(value: &str, label: &str, max: usize) -> Result<String, ErrorData> {
    let value = text_arg(value, label, max)?;
    if value.is_empty() {
        return Err(tool_invalid(format!("{label} cannot be empty")));
    }
    Ok(value)
}

/// Sets a TEXT property, or removes it for an empty value.
pub(crate) fn patch_text(
    item: &mut Component,
    name: &str,
    value: Option<&str>,
    max: usize,
) -> Result<(), ErrorData> {
    if let Some(value) = value {
        let value = text_arg(value, &name.to_ascii_lowercase(), max)?;
        if value.is_empty() {
            item.remove(name);
        } else {
            item.set(Property::text(name, &value));
        }
    }
    Ok(())
}

/// Deletes an event or a task after checking its kind; a recurring object goes as a whole.
pub(crate) async fn delete(
    cfg: &Config,
    grant: &Grant,
    a: super::args::DeleteArgs,
    kind: Kind,
) -> Result<rmcp::model::CallToolResult, ErrorData> {
    let cal = crate::scope::calendar(grant, &a.calendar_id, kind, mcp_grants::Access::Write)?;
    let loaded = load(cfg, grant, &cal, &a.id, kind).await?;
    ensure_current(a.etag.as_deref(), &loaded.etag)?;
    remove(cfg, grant, &cal, &a.id, &loaded.etag).await?;
    mcp_backend_shared::json_result(&serde_json::json!({"deleted": a.id, "calendar_id": cal.id()}))
}

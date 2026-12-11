use crate::tools::{
    args::{GetArgs, ListTasksArgs, TaskStatus},
    objects, page, report, view,
};
use crate::{
    dav::tasks_query,
    ical::{Component, zone},
    scope::{self, TASKS},
    server::Config,
};
use jiff::{Timestamp, tz::TimeZone};
use mcp_backend_shared::{errors::tool_internal, json_result};
use mcp_grants::{Access, Grant};
use rmcp::{ErrorData, model::CallToolResult};

fn is_listed(status: &TaskStatus, item: &Component) -> bool {
    let state = view::status(item);
    match status {
        TaskStatus::Open => state != "COMPLETED" && state != "CANCELLED",
        TaskStatus::Completed => state == "COMPLETED",
        TaskStatus::All => true,
    }
}

/// Lists series masters only; tasks without a due date sort last.
pub(crate) async fn list(
    cfg: &Config,
    grant: &Grant,
    a: ListTasksArgs,
) -> Result<CallToolResult, ErrorData> {
    let tz = zone(a.timezone.as_deref().unwrap_or(&cfg.default_timezone))?;
    let calendars = scope::readable(grant, a.calendar_ids.as_deref(), TASKS)?;
    let needle = page::needle(a.query.as_deref())?;
    let (offset, limit) = (
        page::offset(a.cursor.as_deref())?,
        page::limit(a.limit, cfg.max_results),
    );
    let replies = report::query_all(cfg, grant, &calendars, &tasks_query()).await?;
    let (mut items, mut unavailable) = (Vec::new(), Vec::new());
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
            let Some(item) = object
                .calendar
                .items("VTODO")
                .find(|c| !c.is_present("RECURRENCE-ID"))
            else {
                continue;
            };
            let text = ["SUMMARY", "DESCRIPTION"].map(|n| item.text(n));
            if !is_listed(&a.status, item)
                || !page::is_match(needle.as_deref(), &text.each_ref().map(Option::as_deref))
            {
                continue;
            }
            let (due, mut task) = view::task(&cal.id(), &object.id, item, &tz, false);
            task.etag = object.etag.clone();
            items.push((due.unwrap_or(Timestamp::MAX), task));
        }
    }
    items.sort_by(|a, b| (a.0, &a.1.calendar_id, &a.1.id).cmp(&(b.0, &b.1.calendar_id, &b.1.id)));
    let views = items.into_iter().map(|(_, t)| t).collect();
    json_result(&page::page(views, offset, limit, unavailable))
}

pub(super) fn respond(
    cal_id: &str,
    id: &str,
    calendar: &Component,
    tz: &TimeZone,
    etag: Option<String>,
) -> Result<CallToolResult, ErrorData> {
    let item = calendar
        .items("VTODO")
        .find(|c| !c.is_present("RECURRENCE-ID"))
        .ok_or_else(|| tool_internal("task data is missing"))?;
    let (_, mut task) = view::task(cal_id, id, item, tz, true);
    task.etag = etag;
    json_result(&task)
}

pub(crate) async fn get(
    cfg: &Config,
    grant: &Grant,
    a: GetArgs,
) -> Result<CallToolResult, ErrorData> {
    let cal = scope::calendar(grant, &a.calendar_id, TASKS, Access::Read)?;
    let tz = zone(a.timezone.as_deref().unwrap_or(&cfg.default_timezone))?;
    let loaded = objects::load(cfg, grant, &cal, &a.id, TASKS).await?;
    respond(&cal.id(), &a.id, &loaded.calendar, &tz, Some(loaded.etag))
}

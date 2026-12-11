use crate::scope::{EVENTS, TASKS};
use mcp_backend_shared::json_result;
use mcp_grants::Grant;
use rmcp::{ErrorData, model::CallToolResult};
use serde::Serialize;

#[derive(Serialize)]
struct CalendarView<'a> {
    id: &'a str,
    name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    events: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tasks: Option<&'static str>,
}

/// Answers from the grant itself, so it shows exactly what was consented and nothing else.
pub(crate) fn list(grant: &Grant) -> Result<CallToolResult, ErrorData> {
    let calendars = grant
        .scope
        .items
        .iter()
        .map(|item| CalendarView {
            id: &item.id,
            name: &item.label,
            events: item.access.get(EVENTS.as_str()).map(|a| a.word()),
            tasks: item.access.get(TASKS.as_str()).map(|a| a.word()),
        })
        .collect::<Vec<_>>();
    json_result(&serde_json::json!({"account": grant.scope.account, "calendars": calendars}))
}

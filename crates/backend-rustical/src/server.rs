use crate::{dav::Dav, scope, tools};
use rmcp::handler::server::{router::tool::ToolRouter, wrapper::Parameters};
use rmcp::model::{CallToolResult, ServerCapabilities, ServerConfig};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, tool, tool_handler, tool_router};
use std::sync::Arc;

pub const INSTRUCTIONS: &str = "Calendars and tasks in Rustical, limited to the calendars this \
credential was granted.\n  1. `list_calendars` shows each calendar id and whether events and tasks \
are granted read or write.\n  2. `list_events(start, end)` returns occurrences in a range with \
recurrences expanded; `list_tasks` returns open tasks by default.\n  3. Writes take the `id` and, \
when known, the `etag` from a read; a stale etag is refused. Updates and deletes act on the whole \
series of a recurring event.\nTimes accept YYYY-MM-DD, YYYY-MM-DDTHH:MM in `timezone`, or RFC 3339 \
with an offset. Results page with `limit` and `next_cursor`.";

pub(crate) struct Config {
    pub dav: Dav,
    pub default_timezone: String,
    pub max_results: usize,
    pub max_range_days: usize,
}

#[derive(Clone)]
pub struct RusticalServer {
    config: Arc<Config>,
    #[allow(dead_code)]
    tool_router: ToolRouter<Self>,
}

impl RusticalServer {
    pub(crate) fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            tool_router: Self::tool_router(),
        }
    }
}

#[tool_router]
impl RusticalServer {
    #[tool(description = "List the granted calendars with their events and tasks access.")]
    async fn list_calendars(
        &self,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::calendars::list(&scope::grant(&ctx)?)
    }

    #[tool(description = "List event occurrences in a time range, recurrences expanded.")]
    async fn list_events(
        &self,
        Parameters(a): Parameters<tools::ListEventsArgs>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::events::list(&self.config, &scope::grant(&ctx)?, a).await
    }

    #[tool(description = "Get one event with its recurrence rule, time zone and etag.")]
    async fn get_event(
        &self,
        Parameters(a): Parameters<tools::GetArgs>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::events::get(&self.config, &scope::grant(&ctx)?, a).await
    }

    #[tool(description = "Create an event, optionally all-day or recurring.")]
    async fn create_event(
        &self,
        Parameters(a): Parameters<tools::CreateEventArgs>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::events::create(&self.config, &scope::grant(&ctx)?, a).await
    }

    #[tool(description = "Change an event's fields; a recurring event changes as a whole series.")]
    async fn update_event(
        &self,
        Parameters(a): Parameters<tools::UpdateEventArgs>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::events::update(&self.config, &scope::grant(&ctx)?, a).await
    }

    #[tool(description = "Delete an event; a recurring event is deleted as a whole series.")]
    async fn delete_event(
        &self,
        Parameters(a): Parameters<tools::DeleteArgs>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::delete(&self.config, &scope::grant(&ctx)?, a, scope::EVENTS).await
    }

    #[tool(description = "List tasks: open (default), completed or all, ordered by due date.")]
    async fn list_tasks(
        &self,
        Parameters(a): Parameters<tools::ListTasksArgs>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::tasks::list(&self.config, &scope::grant(&ctx)?, a).await
    }

    #[tool(description = "Get one task with its etag.")]
    async fn get_task(
        &self,
        Parameters(a): Parameters<tools::GetArgs>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::tasks::get(&self.config, &scope::grant(&ctx)?, a).await
    }

    #[tool(description = "Create a task with an optional due date, start and priority.")]
    async fn create_task(
        &self,
        Parameters(a): Parameters<tools::CreateTaskArgs>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::tasks::create(&self.config, &scope::grant(&ctx)?, a).await
    }

    #[tool(description = "Change a task's summary, dates, description or priority.")]
    async fn update_task(
        &self,
        Parameters(a): Parameters<tools::UpdateTaskArgs>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::tasks::update(&self.config, &scope::grant(&ctx)?, a).await
    }

    #[tool(description = "Mark a task completed or open again.")]
    async fn set_task_completed(
        &self,
        Parameters(a): Parameters<tools::CompleteTaskArgs>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::tasks::set_completed(&self.config, &scope::grant(&ctx)?, a).await
    }

    #[tool(description = "Delete a task.")]
    async fn delete_task(
        &self,
        Parameters(a): Parameters<tools::DeleteArgs>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::delete(&self.config, &scope::grant(&ctx)?, a, scope::TASKS).await
    }
}

#[tool_handler]
impl ServerHandler for RusticalServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions(INSTRUCTIONS)
    }
}

pub(crate) fn definitions() -> Vec<rmcp::model::Tool> {
    RusticalServer::tool_router().list_all()
}

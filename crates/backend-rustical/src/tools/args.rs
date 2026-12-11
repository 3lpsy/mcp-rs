use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListEventsArgs {
    /// Range start: YYYY-MM-DD, YYYY-MM-DDTHH:MM[:SS] in `timezone`, or RFC 3339 with an offset.
    pub start: String,
    /// Range end (exclusive), same formats as `start`.
    pub end: String,
    /// Calendar ids from list_calendars; omit for every calendar with events access.
    pub calendar_ids: Option<Vec<String>>,
    /// Case-insensitive text matched against summary, location and description.
    pub query: Option<String>,
    /// IANA zone for reading inputs and showing times; defaults to the server setting.
    pub timezone: Option<String>,
    pub limit: Option<usize>,
    /// `next_cursor` from the previous page of the same query.
    pub cursor: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetArgs {
    pub calendar_id: String,
    pub id: String,
    pub timezone: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DeleteArgs {
    pub calendar_id: String,
    pub id: String,
    /// When given, the delete fails if the object changed since it was read.
    pub etag: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreateEventArgs {
    pub calendar_id: String,
    pub summary: String,
    /// YYYY-MM-DD for an all-day event, else a time as in list_events.
    pub start: String,
    /// Exclusive end of the same kind as `start`; defaults to one day or one hour later.
    pub end: Option<String>,
    /// IANA zone the event is stored in; defaults to the server setting.
    pub timezone: Option<String>,
    pub location: Option<String>,
    pub description: Option<String>,
    /// RFC 5545 RRULE value, for example FREQ=WEEKLY;BYDAY=MO,WE;COUNT=10.
    pub rrule: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateEventArgs {
    pub calendar_id: String,
    pub id: String,
    pub etag: Option<String>,
    pub summary: Option<String>,
    /// New start; without `end` the event keeps its length.
    pub start: Option<String>,
    pub end: Option<String>,
    pub timezone: Option<String>,
    /// Empty string removes the field.
    pub location: Option<String>,
    /// Empty string removes the field.
    pub description: Option<String>,
    /// Empty string makes the event non-recurring.
    pub rrule: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum TaskStatus {
    #[default]
    Open,
    Completed,
    All,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListTasksArgs {
    /// Calendar ids from list_calendars; omit for every calendar with tasks access.
    pub calendar_ids: Option<Vec<String>>,
    /// open (default), completed or all.
    #[serde(default)]
    pub status: TaskStatus,
    pub query: Option<String>,
    pub timezone: Option<String>,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreateTaskArgs {
    pub calendar_id: String,
    pub summary: String,
    /// YYYY-MM-DD or a time as in list_events.
    pub due: Option<String>,
    pub start: Option<String>,
    pub timezone: Option<String>,
    pub description: Option<String>,
    /// 1 (highest) to 9 (lowest); 0 means undefined.
    pub priority: Option<u8>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateTaskArgs {
    pub calendar_id: String,
    pub id: String,
    pub etag: Option<String>,
    pub summary: Option<String>,
    /// Empty string removes the field.
    pub due: Option<String>,
    /// Empty string removes the field.
    pub start: Option<String>,
    pub timezone: Option<String>,
    /// Empty string removes the field.
    pub description: Option<String>,
    pub priority: Option<u8>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CompleteTaskArgs {
    pub calendar_id: String,
    pub id: String,
    pub completed: bool,
    pub etag: Option<String>,
}

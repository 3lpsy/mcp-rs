use crate::validate;
use mcp_backend_shared::errors::tool_invalid;
use rmcp::ErrorData;
use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Resource {
    Organizations,
    OrganizationSummary,
    SystemSettings,
    SystemSetting,
    Users,
    User,
    UserRoles,
    ServiceAccounts,
    Alerts,
    Alert,
    AlertHistory,
    AlertGroups,
    AlertGroupTransitions,
    Destinations,
    Destination,
    Templates,
    Template,
    SystemTemplates,
    Dashboards,
    Dashboard,
    Folders,
    Folder,
    Functions,
    FunctionDependencies,
    Pipelines,
    Pipeline,
    PipelineStreams,
    SavedViews,
    SavedView,
    Reports,
    Report,
    SearchJobs,
    SearchJob,
    SearchJobResults,
    Sourcemaps,
    SourcemapValues,
    KeyValueKeys,
    KeyValue,
    Incidents,
    Incident,
    IncidentStats,
    StreamRelationships,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum FolderType {
    #[default]
    Dashboards,
    Alerts,
    Reports,
    Synthetics,
    Workflows,
    Prompts,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Args {
    pub organization: Option<String>,
    pub resource: Resource,
    /// Opaque object ID, name, email, or KV key, according to resource.
    pub identifier: Option<String>,
    pub folder: Option<String>,
    #[serde(default)]
    pub folder_type: FolderType,
    pub keyword: Option<String>,
    pub user_id: Option<String>,
    pub category: Option<String>,
    pub prefix: Option<String>,
    pub start_time: Option<i64>,
    pub end_time: Option<i64>,
    #[serde(default)]
    pub offset: u32,
    /// Zero-based page for metadata APIs using page_idx/page_size.
    #[serde(default)]
    pub page_index: u32,
    #[serde(default = "crate::types::default_limit")]
    pub limit: usize,
}

impl Args {
    pub(super) fn identifier(&self) -> Result<&str, ErrorData> {
        let value = self
            .identifier
            .as_deref()
            .ok_or_else(|| tool_invalid("identifier is required for this resource"))?;
        validate::segment(value)?;
        Ok(value)
    }
}

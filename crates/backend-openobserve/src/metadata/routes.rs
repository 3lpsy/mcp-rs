use super::types::{Args, FolderType, Resource};
use rmcp::ErrorData;

// Each variant names a reviewed read operation; methods and route suffixes never come from callers.
pub fn route<'a>(org: &'a str, args: &'a Args) -> Result<Vec<&'a str>, ErrorData> {
    use Resource::*;
    let mut path = vec!["api", org];
    match args.resource {
        Organizations => path = vec!["api", "organizations"],
        OrganizationSummary => path.push("summary"),
        SystemSettings | SystemSetting => {
            path.extend(["settings", "v2"]);
            if matches!(args.resource, SystemSetting) {
                path.push(args.identifier()?);
            }
        }
        Users => path.push("users"),
        User => path.extend(["users", args.identifier()?]),
        UserRoles => path.extend(["users", "roles"]),
        ServiceAccounts => path.push("service_accounts"),
        Alerts | Alert | AlertGroups | AlertGroupTransitions => {
            path = vec!["api", "v2", org, "alerts"];
            if !matches!(args.resource, Alerts) {
                path.push(args.identifier()?);
            }
            if matches!(args.resource, AlertGroups | AlertGroupTransitions) {
                path.push("groups");
            }
            if matches!(args.resource, AlertGroupTransitions) {
                path.push("transitions");
            }
        }
        AlertHistory => path.extend(["alerts", "history"]),
        Destinations | Destination => {
            path.extend(["alerts", "destinations"]);
            if matches!(args.resource, Destination) {
                path.push(args.identifier()?);
            }
        }
        Templates | Template | SystemTemplates => {
            path.extend(["alerts", "templates"]);
            if matches!(args.resource, Template) {
                path.push(args.identifier()?);
            }
            if matches!(args.resource, SystemTemplates) {
                path.extend(["system", "prebuilt"]);
            }
        }
        Dashboards | Dashboard => {
            path.push("dashboards");
            if matches!(args.resource, Dashboard) {
                path.push(args.identifier()?);
            }
        }
        Folders | Folder => {
            let kind = match args.folder_type {
                FolderType::Dashboards => "dashboards",
                FolderType::Alerts => "alerts",
                FolderType::Reports => "reports",
                FolderType::Synthetics => "synthetics",
                FolderType::Workflows => "workflows",
                FolderType::Prompts => "prompts",
            };
            path = vec!["api", "v2", org, "folders", kind];
            if matches!(args.resource, Folder) {
                path.push(args.identifier()?);
            }
        }
        Functions | FunctionDependencies => {
            path.push("functions");
            if matches!(args.resource, FunctionDependencies) {
                path.push(args.identifier()?);
            }
        }
        Pipelines | Pipeline | PipelineStreams => {
            path.push("pipelines");
            if matches!(args.resource, Pipeline) {
                path.push(args.identifier()?);
            }
            if matches!(args.resource, PipelineStreams) {
                path.push("streams");
            }
        }
        SavedViews | SavedView => {
            path.push("savedviews");
            if matches!(args.resource, SavedView) {
                path.push(args.identifier()?);
            }
        }
        Reports | Report => {
            path.push("reports");
            if matches!(args.resource, Report) {
                path.push(args.identifier()?);
            }
        }
        SearchJobs | SearchJob | SearchJobResults => {
            path.push("search_jobs");
            if !matches!(args.resource, SearchJobs) {
                path.push(args.identifier()?);
            }
            if matches!(args.resource, SearchJobResults) {
                path.push("result");
            }
        }
        Sourcemaps => path.push("sourcemaps"),
        SourcemapValues => path.extend(["sourcemaps", "values"]),
        KeyValueKeys | KeyValue => {
            path.push("kv");
            if matches!(args.resource, KeyValue) {
                path.push(args.identifier()?);
            }
        }
        Incidents | Incident | IncidentStats => {
            path = vec!["api", "v2", org, "alerts", "incidents"];
            if matches!(args.resource, Incident) {
                path.push(args.identifier()?);
            }
            if matches!(args.resource, IncidentStats) {
                path.push("stats");
            }
        }
        StreamRelationships => path.push("service_streams"),
    }
    Ok(path)
}

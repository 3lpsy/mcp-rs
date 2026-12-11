use dioxus::prelude::*;
use mcp_webui_component_kit::Timestamp;
use mcp_wire::{AuditOutcome, LogsData};
#[component]
pub fn Logs(data: LogsData) -> Element {
    rsx! {h1 {"Logs"} if data.rows.is_empty(){p{"No events to show."}}else{
        ol {class:"records events",for row in data.rows {
            li {class:"record",div {h2 {"{row.operation}"} p {class:"meta",
                if let Some(v)=row.owner {span{"Owner {v}"}}
                if let Some(v)=row.workspace {span{"Workspace {v}"}}
                if let Some(v)=row.credential {span{"Credential {v}"}}
            }}div {class:"event-meta",strong {match row.outcome {
                AuditOutcome::Allowed=>rsx!{"Allowed"},AuditOutcome::Denied=>rsx!{"Denied"},AuditOutcome::Error=>rsx!{"Error"}
            }} Timestamp { seconds:row.at }}}
        }}
    }}
}

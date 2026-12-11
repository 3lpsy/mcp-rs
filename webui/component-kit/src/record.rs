use crate::{Revoke, Timestamp};
use dioxus::prelude::*;
use mcp_apiclient::Action;
use mcp_wire::CredentialRow;
#[component]
pub fn Credential(
    row: CredentialRow,
    is_seeded: bool,
    client_id: Option<String>,
    csrf: String,
    now: i64,
    on_refresh: EventHandler<()>,
) -> Element {
    let name = if row.label.is_empty() {
        row.id.clone()
    } else {
        row.label.clone()
    };
    let expired = row.expires_at.is_some_and(|t| t <= now);
    let action = if client_id.is_some() {
        Action::RevokeGrant(row.id.clone())
    } else {
        Action::RevokeKey(row.id.clone())
    };
    let identity = if client_id.is_some() {
        "OAuth grant"
    } else {
        "API key"
    };
    let scopes = if row.scopes.is_empty() {
        "None".into()
    } else {
        row.scopes.join(", ")
    };
    let mut granted = std::collections::BTreeMap::<(String, String, String), Vec<String>>::new();
    for line in &row.resources {
        let access = line
            .access
            .iter()
            .map(|(k, v)| format!("{k} {v}"))
            .collect::<Vec<_>>();
        let entry = granted
            .entry((
                line.backend.clone(),
                line.account.clone(),
                line.credential_name
                    .clone()
                    .map(|n| format!(", token {n}"))
                    .unwrap_or_default(),
            ))
            .or_default();
        entry.push(format!("{} {}", line.label, access.join(", ")));
    }
    rsx! {li {class:"record",div {h2 {"{name}"}
        p {class:"meta",span {"Workspace " strong {"{row.workspace_name}"}} span {"Owner {row.owner}"}
            if is_seeded {span {"Seeded key"}}
            if let Some(client)=client_id {span {"Client ID " code {"{client}"}}}
        }
        p {class:"meta",span {
            if let Some(t)=row.revoked_at {"Revoked " Timestamp{seconds:t}}
            else if let Some(t)=row.expires_at {if expired {"Expired "}else{"Expires "} Timestamp{seconds:t}}
            else {"No expiry"}
        } if let Some(t)=row.created_at {span{"Created " Timestamp{seconds:t}}}}
        p {class:"access","MCP access " span{"{scopes}"}}
        for ((backend, account, token), lines) in granted {
            p {class:"access",key:"{backend}{token}","{backend} as {account}{token} " span {{lines.join("; ")}}}
        }
    }div {if row.revoked_at.is_none() && !expired { Revoke {action,identity,label:name,csrf,on_refresh} }} }}
}

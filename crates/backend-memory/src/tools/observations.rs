use super::storage::{check_str_caps, load, save};
use crate::server::Config;
use mcp_backend_shared::errors::tool_invalid;
use mcp_backend_shared::{TenantCtx, json_result};
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use std::collections::HashSet;
use std::sync::Arc;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ObservationAdd {
    #[serde(rename = "entityName")]
    pub entity_name: String,
    pub contents: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddObservationsArgs {
    pub observations: Vec<ObservationAdd>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ObservationDelete {
    #[serde(rename = "entityName")]
    pub entity_name: String,
    pub observations: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DeleteObservationsArgs {
    pub deletions: Vec<ObservationDelete>,
}

pub async fn add_observations(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
    args: AddObservationsArgs,
) -> Result<CallToolResult, ErrorData> {
    if args.observations.is_empty() || args.observations.len() > cfg.max_observations {
        return Err(tool_invalid(format!(
            "observations length 1..={}",
            cfg.max_observations
        )));
    }
    let lock = cfg.tenant_lock(&tenant.lock_id());
    let _g = lock.lock().await;
    let mut g = load(cfg, tenant).await?;
    let mut result: Vec<serde_json::Value> = Vec::new();
    for op in &args.observations {
        check_str_caps(cfg, &op.entity_name, "entityName")?;
        for c in &op.contents {
            check_str_caps(cfg, c, "content")?;
        }
        let Some(ent) = g.entities.iter_mut().find(|e| e.name == op.entity_name) else {
            return Err(tool_invalid(format!(
                "entity {:?} does not exist — create it first with create_entities, or check spelling with read_graph/search_nodes",
                op.entity_name
            )));
        };
        let existing: HashSet<String> = ent.observations.iter().cloned().collect();
        let added: Vec<String> = op
            .contents
            .iter()
            .filter(|c| !existing.contains(*c))
            .cloned()
            .collect();
        ent.observations.extend(added.iter().cloned());
        result.push(serde_json::json!({
            "entityName": op.entity_name,
            "addedObservations": added,
        }));
    }
    save(cfg, tenant, &g).await?;
    json_result(&result)
}

pub async fn delete_observations(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
    args: DeleteObservationsArgs,
) -> Result<CallToolResult, ErrorData> {
    if args.deletions.is_empty() || args.deletions.len() > cfg.max_observations {
        return Err(tool_invalid(format!(
            "deletions length 1..={}",
            cfg.max_observations
        )));
    }
    let lock = cfg.tenant_lock(&tenant.lock_id());
    let _g = lock.lock().await;
    let mut g = load(cfg, tenant).await?;
    let mut removed = 0usize;
    for op in &args.deletions {
        check_str_caps(cfg, &op.entity_name, "entityName")?;
        let Some(ent) = g.entities.iter_mut().find(|e| e.name == op.entity_name) else {
            return Err(tool_invalid(format!(
                "entity {:?} does not exist — check spelling with read_graph/search_nodes",
                op.entity_name
            )));
        };
        let drop_set: HashSet<&String> = op.observations.iter().collect();
        let before = ent.observations.len();
        ent.observations.retain(|o| !drop_set.contains(o));
        removed += before - ent.observations.len();
    }
    save(cfg, tenant, &g).await?;
    json_result(&serde_json::json!({ "observationsRemoved": removed }))
}

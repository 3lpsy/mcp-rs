use super::storage::{check_str_caps, load, save};
use crate::graph::Entity;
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
pub struct CreateEntitiesArgs {
    pub entities: Vec<Entity>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DeleteEntitiesArgs {
    #[serde(rename = "entityNames")]
    pub entity_names: Vec<String>,
}

pub async fn create_entities(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
    args: CreateEntitiesArgs,
) -> Result<CallToolResult, ErrorData> {
    if args.entities.is_empty() || args.entities.len() > cfg.max_entities {
        return Err(tool_invalid(format!(
            "entities length 1..={}",
            cfg.max_entities
        )));
    }
    for e in &args.entities {
        check_str_caps(cfg, &e.name, "entity.name")?;
        check_str_caps(cfg, &e.entity_type, "entity.entityType")?;
        for o in &e.observations {
            check_str_caps(cfg, o, "observation")?;
        }
    }
    let lock = cfg.tenant_lock(&tenant.lock_id());
    let _g = lock.lock().await;

    let mut g = load(cfg, tenant).await?;
    let mut have: HashSet<String> = g.entities.iter().map(|e| e.name.clone()).collect();
    let mut added: Vec<Entity> = Vec::new();
    for e in args.entities {
        if have.contains(&e.name) {
            continue;
        }
        have.insert(e.name.clone());
        added.push(e.clone());
        g.entities.push(e);
    }
    save(cfg, tenant, &g).await?;
    json_result(&added)
}

pub async fn delete_entities(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
    args: DeleteEntitiesArgs,
) -> Result<CallToolResult, ErrorData> {
    if args.entity_names.is_empty() || args.entity_names.len() > cfg.max_names {
        return Err(tool_invalid(format!(
            "entityNames length 1..={}",
            cfg.max_names
        )));
    }
    let lock = cfg.tenant_lock(&tenant.lock_id());
    let _g = lock.lock().await;
    let mut g = load(cfg, tenant).await?;
    let targets: HashSet<String> = args.entity_names.into_iter().collect();
    let before_e = g.entities.len();
    let before_r = g.relations.len();
    g.entities.retain(|e| !targets.contains(&e.name));
    g.relations
        .retain(|r| !(targets.contains(&r.from) || targets.contains(&r.to)));
    save(cfg, tenant, &g).await?;
    json_result(&serde_json::json!({
        "entitiesRemoved": before_e - g.entities.len(),
        "relationsRemoved": before_r - g.relations.len(),
    }))
}

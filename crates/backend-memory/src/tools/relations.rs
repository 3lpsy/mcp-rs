use super::storage::{check_str_caps, load, save};
use crate::graph::{Relation, rel_key};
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
pub struct CreateRelationsArgs {
    pub relations: Vec<Relation>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DeleteRelationsArgs {
    pub relations: Vec<Relation>,
}

pub async fn create_relations(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
    args: CreateRelationsArgs,
) -> Result<CallToolResult, ErrorData> {
    if args.relations.is_empty() || args.relations.len() > cfg.max_relations {
        return Err(tool_invalid(format!(
            "relations length 1..={}",
            cfg.max_relations
        )));
    }
    for r in &args.relations {
        check_str_caps(cfg, &r.from, "relation.from")?;
        check_str_caps(cfg, &r.to, "relation.to")?;
        check_str_caps(cfg, &r.relation_type, "relation.relationType")?;
    }
    let lock = cfg.tenant_lock(&tenant.lock_id());
    let _g = lock.lock().await;
    let mut g = load(cfg, tenant).await?;
    let mut have: HashSet<(String, String, String)> = g.relations.iter().map(rel_key).collect();
    let mut added: Vec<Relation> = Vec::new();
    for r in args.relations {
        let k = rel_key(&r);
        if have.contains(&k) {
            continue;
        }
        have.insert(k);
        added.push(r.clone());
        g.relations.push(r);
    }
    save(cfg, tenant, &g).await?;
    json_result(&added)
}

pub async fn delete_relations(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
    args: DeleteRelationsArgs,
) -> Result<CallToolResult, ErrorData> {
    if args.relations.is_empty() || args.relations.len() > cfg.max_relations {
        return Err(tool_invalid(format!(
            "relations length 1..={}",
            cfg.max_relations
        )));
    }
    let lock = cfg.tenant_lock(&tenant.lock_id());
    let _g = lock.lock().await;
    let mut g = load(cfg, tenant).await?;
    let drop: HashSet<(String, String, String)> = args.relations.iter().map(rel_key).collect();
    let before = g.relations.len();
    g.relations.retain(|r| !drop.contains(&rel_key(r)));
    let removed = before - g.relations.len();
    save(cfg, tenant, &g).await?;
    json_result(&serde_json::json!({ "relationsRemoved": removed }))
}

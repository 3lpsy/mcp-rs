use super::storage::load;
use crate::graph::{Entity, Graph, Relation};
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
pub struct SearchNodesArgs {
    pub query: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct OpenNodesArgs {
    pub names: Vec<String>,
}

pub async fn read_graph(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
) -> Result<CallToolResult, ErrorData> {
    let g = load(cfg, tenant).await?;
    json_result(&g)
}

pub async fn search_nodes(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
    args: SearchNodesArgs,
) -> Result<CallToolResult, ErrorData> {
    let q = args.query.trim().to_lowercase();
    if q.is_empty() {
        return Err(tool_invalid(
            "query must contain at least one non-whitespace character",
        ));
    }
    if q.len() > cfg.max_query {
        return Err(tool_invalid(format!(
            "query exceeds max_query_chars={}",
            cfg.max_query
        )));
    }
    let g = load(cfg, tenant).await?;
    let hits: Vec<Entity> = g
        .entities
        .iter()
        .filter(|e| {
            e.name.to_lowercase().contains(&q)
                || e.entity_type.to_lowercase().contains(&q)
                || e.observations.iter().any(|o| o.to_lowercase().contains(&q))
        })
        .cloned()
        .collect();
    let names: HashSet<String> = hits.iter().map(|e| e.name.clone()).collect();
    let rels: Vec<Relation> = g
        .relations
        .iter()
        .filter(|r| names.contains(&r.from) && names.contains(&r.to))
        .cloned()
        .collect();
    json_result(&Graph {
        entities: hits,
        relations: rels,
    })
}

pub async fn open_nodes(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
    args: OpenNodesArgs,
) -> Result<CallToolResult, ErrorData> {
    if args.names.is_empty() || args.names.len() > cfg.max_names {
        return Err(tool_invalid(format!("names length 1..={}", cfg.max_names)));
    }
    let g = load(cfg, tenant).await?;
    let wanted: HashSet<String> = args.names.into_iter().collect();
    let ents: Vec<Entity> = g
        .entities
        .iter()
        .filter(|e| wanted.contains(&e.name))
        .cloned()
        .collect();
    let present: HashSet<String> = ents.iter().map(|e| e.name.clone()).collect();
    let rels: Vec<Relation> = g
        .relations
        .iter()
        .filter(|r| present.contains(&r.from) && present.contains(&r.to))
        .cloned()
        .collect();
    json_result(&Graph {
        entities: ents,
        relations: rels,
    })
}

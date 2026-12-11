use crate::graph::Graph;
use crate::server::Config;
use mcp_backend_shared::TenantCtx;
use mcp_backend_shared::errors::{tool_internal, tool_invalid};
use rmcp::ErrorData;
use std::path::PathBuf;
use std::sync::Arc;

fn tenant_dir(cfg: &Arc<Config>, tenant: &TenantCtx) -> PathBuf {
    tenant.directory(&cfg.data_root, "memory")
}

fn memory_path(cfg: &Arc<Config>, tenant: &TenantCtx) -> PathBuf {
    tenant_dir(cfg, tenant).join("memory.jsonl")
}

pub(super) async fn load(cfg: &Arc<Config>, tenant: &TenantCtx) -> Result<Graph, ErrorData> {
    let path = memory_path(cfg, tenant);
    match tokio::fs::metadata(&path).await {
        Ok(md) => {
            if md.len() as usize > cfg.max_graph_bytes {
                return Err(tool_invalid(format!(
                    "memory graph is too large to load ({} bytes, limit {}). Delete entities or observations, or ask the admin to raise max_graph_bytes.",
                    md.len(),
                    cfg.max_graph_bytes
                )));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Graph::new()),
        Err(e) => return Err(tool_internal(format!("memory graph stat: {e}"))),
    }
    let bytes = tokio::fs::read_to_string(&path)
        .await
        .map_err(|e| tool_internal(format!("memory graph read: {e}")))?;
    Ok(Graph::from_ndjson(&bytes))
}

pub(super) async fn save(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
    g: &Graph,
) -> Result<(), ErrorData> {
    let dir = tenant_dir(cfg, tenant);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| tool_internal(format!("mkdir: {e}")))?;
    let body = g.to_ndjson();
    if body.len() > cfg.max_graph_bytes {
        return Err(tool_invalid(format!(
            "write would exceed memory graph size limit ({} bytes, limit {}). Delete some entities or observations, or ask the admin to raise max_graph_bytes.",
            body.len(),
            cfg.max_graph_bytes
        )));
    }
    let target = memory_path(cfg, tenant);
    let tmp = dir.join(format!("memory.jsonl.{}.tmp", std::process::id()));
    tokio::fs::write(&tmp, body.as_bytes())
        .await
        .map_err(|e| tool_internal(format!("memory graph write: {e}")))?;
    tokio::fs::rename(&tmp, &target)
        .await
        .map_err(|e| tool_internal(format!("memory graph rename: {e}")))
}

pub(super) fn check_str_caps(cfg: &Arc<Config>, s: &str, label: &str) -> Result<(), ErrorData> {
    if s.is_empty() {
        return Err(tool_invalid(format!("{label} must be non-empty")));
    }
    if s.len() > cfg.max_string {
        return Err(tool_invalid(format!(
            "{label} exceeds max_string_chars={}",
            cfg.max_string
        )));
    }
    Ok(())
}

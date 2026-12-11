use super::paths::{sessions_file, tenant_dir};
use crate::server::Config;
use mcp_backend_shared::TenantCtx;
use mcp_backend_shared::errors::{tool_internal, tool_invalid};
use rmcp::ErrorData;
use std::sync::Arc;

/// File bytes, and every file, directory and link below the session roots as an entry, so
/// empty files and directories cannot fill the shared volume. Session roots and the index
/// are bounded by `max_sessions` instead.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub bytes: u64,
    pub entries: u64,
}

pub fn tenant_usage(cfg: &Arc<Config>, tenant: &TenantCtx) -> Usage {
    let root = tenant_dir(cfg, tenant);
    let mut usage = Usage::default();
    if !root.exists() {
        return usage;
    }
    let sessions_idx = sessions_file(cfg, tenant);
    for entry in walkdir::WalkDir::new(&root)
        .min_depth(1)
        .follow_links(false)
    {
        let Ok(e) = entry else { continue };
        if e.path() == sessions_idx || (e.depth() == 1 && e.file_type().is_dir()) {
            continue;
        }
        usage.entries += 1;
        if e.file_type().is_file()
            && let Ok(md) = e.metadata()
        {
            usage.bytes += md.len();
        }
    }
    usage
}

/// Checks a change that writes `new_bytes` over `replaced_bytes` and creates `new_entries`,
/// and returns the usage after it. `cached` is the tenant lock's total: measured once, then
/// carried forward by `settle`, so a write does not walk the workspace.
pub async fn check_quota(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
    cached: &mut Option<Usage>,
    new_bytes: usize,
    replaced_bytes: usize,
    new_entries: usize,
) -> Result<Usage, ErrorData> {
    let cur = match *cached {
        Some(usage) => usage,
        None => *cached.insert(measure(cfg, tenant).await?),
    };
    let projected = (cur.bytes + new_bytes as u64).saturating_sub(replaced_bytes as u64);
    if projected > cfg.max_tenant_bytes as u64 {
        return Err(tool_invalid(format!(
            "tenant disk quota exceeded: projected {projected} > max_workspace_bytes={}",
            cfg.max_tenant_bytes
        )));
    }
    let entries = cur.entries + new_entries as u64;
    if new_entries > 0 && entries > cfg.max_tenant_entries as u64 {
        return Err(tool_invalid(format!(
            "workspace entry quota exceeded: projected {entries} > max_workspace_entries={}",
            cfg.max_tenant_entries
        )));
    }
    Ok(Usage {
        bytes: projected,
        entries,
    })
}

/// The walk runs off the runtime workers; a large workspace takes a while to measure.
async fn measure(cfg: &Arc<Config>, tenant: &TenantCtx) -> Result<Usage, ErrorData> {
    let (cfg, tenant) = (cfg.clone(), tenant.clone());
    tokio::task::spawn_blocking(move || tenant_usage(&cfg, &tenant))
        .await
        .map_err(|e| tool_internal(format!("measure workspace: {e}")))
}

/// Keeps the checked total when the change succeeded; after a failure the next check measures.
pub fn settle<T>(
    cached: &mut Option<Usage>,
    next: Usage,
    result: Result<T, ErrorData>,
) -> Result<T, ErrorData> {
    *cached = result.is_ok().then_some(next);
    result
}

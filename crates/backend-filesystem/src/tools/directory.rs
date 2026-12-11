use crate::sandbox::{check_quota, display, ensure_session_root, missing_parents, safe, settle};
use crate::server::Config;
use mcp_backend_shared::errors::{tool_internal, tool_invalid};
use mcp_backend_shared::{TenantCtx, json_result};
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreateDirArgs {
    pub session_id: String,
    pub path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListDirArgs {
    pub session_id: String,
    #[serde(default = "dot")]
    pub path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DirTreeArgs {
    pub session_id: String,
    #[serde(default = "dot")]
    pub path: String,
}

pub(super) fn dot() -> String {
    ".".into()
}

pub async fn create_directory(
    cfg: &Arc<Config>,
    t: &TenantCtx,
    args: CreateDirArgs,
) -> Result<CallToolResult, ErrorData> {
    let lock = cfg.tenant_lock(&t.lock_id());
    let mut usage = lock.lock().await;
    let p = safe(cfg, t, &args.session_id, &args.path, false)?;
    let entries = missing_parents(&p) + usize::from(!p.exists());
    let next = check_quota(cfg, t, &mut usage, 0, 0, entries).await?;
    let made = std::fs::create_dir_all(&p).map_err(|e| tool_internal(format!("mkdir: {e}")));
    settle(&mut usage, next, made)?;
    let root = ensure_session_root(cfg, t, &args.session_id)?;
    json_result(&json!({ "path": display(&p, &root) }))
}

pub async fn list_directory(
    cfg: &Arc<Config>,
    t: &TenantCtx,
    args: ListDirArgs,
) -> Result<CallToolResult, ErrorData> {
    let p = safe(cfg, t, &args.session_id, &args.path, true)?;
    if !p.is_dir() {
        return Err(tool_invalid(format!("not a directory: {}", args.path)));
    }
    let mut entries: Vec<(String, String)> = Vec::new();
    let mut truncated = false;
    for de in std::fs::read_dir(&p).map_err(|e| tool_internal(format!("read_dir: {e}")))? {
        if entries.len() >= cfg.max_dir_entries {
            truncated = true;
            break;
        }
        let Ok(de) = de else { continue };
        let name = de.file_name().to_string_lossy().to_string();
        let md = de.metadata().ok();
        let typ = if md
            .as_ref()
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
        {
            "symlink"
        } else if md.as_ref().map(|m| m.is_dir()).unwrap_or(false) {
            "dir"
        } else {
            "file"
        };
        entries.push((name, typ.to_string()));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut result: Vec<serde_json::Value> = entries
        .into_iter()
        .map(|(n, t)| json!({ "name": n, "type": t }))
        .collect();
    if truncated {
        result.push(json!({ "name": "...", "type": "truncated" }));
    }
    json_result(&result)
}

pub async fn directory_tree(
    cfg: &Arc<Config>,
    t: &TenantCtx,
    args: DirTreeArgs,
) -> Result<CallToolResult, ErrorData> {
    let p = safe(cfg, t, &args.session_id, &args.path, true)?;
    if !p.is_dir() {
        return Err(tool_invalid(format!("not a directory: {}", args.path)));
    }
    let mut counter = 0usize;
    let nodes = walk(&p, 0, cfg, &mut counter);
    json_result(&nodes)
}

fn walk(
    d: &std::path::Path,
    depth: usize,
    cfg: &Arc<Config>,
    counter: &mut usize,
) -> Vec<serde_json::Value> {
    if *counter >= cfg.max_tree_nodes {
        return vec![json!({ "name": "...", "type": "truncated" })];
    }
    let mut names: Vec<String> = Vec::new();
    let mut per_dir_truncated = false;
    if let Ok(rd) = std::fs::read_dir(d) {
        for entry in rd {
            if names.len() >= cfg.max_dir_entries {
                per_dir_truncated = true;
                break;
            }
            let Ok(e) = entry else { continue };
            names.push(e.file_name().to_string_lossy().to_string());
        }
    }
    names.sort();
    let mut nodes: Vec<serde_json::Value> = Vec::new();
    for name in names {
        if *counter >= cfg.max_tree_nodes {
            nodes.push(json!({ "name": "...", "type": "truncated" }));
            return nodes;
        }
        *counter += 1;
        let child = d.join(&name);
        let md = std::fs::symlink_metadata(&child).ok();
        let is_link = md
            .as_ref()
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
        let is_dir = !is_link && md.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        if is_dir {
            if depth >= cfg.max_tree_depth {
                nodes.push(json!({
                    "name": name,
                    "type": "dir",
                    "children": [{ "name": "...", "type": "truncated" }],
                }));
            } else {
                nodes.push(json!({
                    "name": name,
                    "type": "dir",
                    "children": walk(&child, depth + 1, cfg, counter),
                }));
            }
        } else {
            let typ = if is_link { "symlink" } else { "file" };
            nodes.push(json!({ "name": name, "type": typ }));
        }
    }
    if per_dir_truncated {
        nodes.push(json!({ "name": "...", "type": "truncated" }));
    }
    nodes
}

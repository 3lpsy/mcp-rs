use crate::sandbox::{display, ensure_session_root, reject_symlink, safe};
use crate::server::Config;
use mcp_backend_shared::errors::{tool_internal, tool_invalid};
use mcp_backend_shared::{TenantCtx, json_result};
use rmcp::ErrorData;
use rmcp::model::{CallToolResult, ContentBlock};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReadFileArgs {
    pub session_id: String,
    pub path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReadMultipleArgs {
    pub session_id: String,
    pub paths: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct FileInfoArgs {
    pub session_id: String,
    pub path: String,
}

pub async fn read_file(
    cfg: &Arc<Config>,
    t: &TenantCtx,
    args: ReadFileArgs,
) -> Result<CallToolResult, ErrorData> {
    let p = safe(cfg, t, &args.session_id, &args.path, true)?;
    reject_symlink(&p)?;
    let md = std::fs::metadata(&p).map_err(|e| tool_internal(format!("stat: {e}")))?;
    if md.len() as usize > cfg.max_file_bytes {
        return Err(tool_invalid(format!(
            "file exceeds max_file_bytes ({} > {})",
            md.len(),
            cfg.max_file_bytes
        )));
    }
    let body = std::fs::read_to_string(&p).map_err(|e| tool_invalid(format!("read: {e}")))?;
    text_ok(body)
}

pub async fn read_multiple_files(
    cfg: &Arc<Config>,
    t: &TenantCtx,
    args: ReadMultipleArgs,
) -> Result<CallToolResult, ErrorData> {
    if args.paths.len() > cfg.max_read_batch {
        return Err(tool_invalid(format!(
            "too many paths ({} > max_read_batch={})",
            args.paths.len(),
            cfg.max_read_batch
        )));
    }
    let (cfg, t) = (cfg.clone(), t.clone());
    let out = tokio::task::spawn_blocking(move || read_batch(&cfg, &t, &args))
        .await
        .map_err(|e| tool_internal(format!("read batch: {e}")))?;
    json_result(&serde_json::Value::Object(out))
}

/// Reads at most `max_file_bytes` across the batch, so aliases of one large file cannot
/// multiply it; files past the budget get an error entry.
fn read_batch(
    cfg: &Arc<Config>,
    t: &TenantCtx,
    args: &ReadMultipleArgs,
) -> serde_json::Map<String, serde_json::Value> {
    let mut out = serde_json::Map::new();
    let mut budget = cfg.max_file_bytes;
    for rel in &args.paths {
        let v = match read_one(cfg, t, &args.session_id, rel, budget) {
            Ok(s) => {
                budget -= s.len();
                json!({ "ok": true, "content": s })
            }
            Err(e) => json!({ "ok": false, "error": e }),
        };
        out.insert(rel.clone(), v);
    }
    out
}

fn read_one(
    cfg: &Arc<Config>,
    t: &TenantCtx,
    session_id: &str,
    rel: &str,
    budget: usize,
) -> Result<String, String> {
    let p =
        safe(cfg, t, session_id, rel, true).map_err(|e| format!("ValueError: {}", e.message))?;
    reject_symlink(&p).map_err(|e| format!("PermissionError: {}", e.message))?;
    let md = std::fs::metadata(&p).map_err(|e| format!("OSError: {e}"))?;
    if md.len() as usize > cfg.max_file_bytes {
        return Err(format!(
            "ValueError: file exceeds max_file_bytes ({} > {})",
            md.len(),
            cfg.max_file_bytes
        ));
    }
    let over =
        || format!("ValueError: batch exceeds max_file_bytes in total ({budget} bytes left)");
    if md.len() as usize > budget {
        return Err(over());
    }
    let s = std::fs::read_to_string(&p).map_err(|e| format!("OSError: {e}"))?;
    // The file may have grown since the stat.
    if s.len() > budget {
        return Err(over());
    }
    Ok(s)
}

pub async fn get_file_info(
    cfg: &Arc<Config>,
    t: &TenantCtx,
    args: FileInfoArgs,
) -> Result<CallToolResult, ErrorData> {
    let p = safe(cfg, t, &args.session_id, &args.path, true)?;
    reject_symlink(&p)?;
    let md = std::fs::metadata(&p).map_err(|e| tool_internal(format!("stat: {e}")))?;
    let root = ensure_session_root(cfg, t, &args.session_id)?;
    let typ = if md.is_dir() { "dir" } else { "file" };
    use std::os::unix::fs::MetadataExt;
    json_result(&json!({
        "path": display(&p, &root),
        "type": typ,
        "size": md.len(),
        "mtime": md.mtime() as f64 + (md.mtime_nsec() as f64 / 1e9),
        "ctime": md.ctime() as f64 + (md.ctime_nsec() as f64 / 1e9),
        "mode": format!("0o{:o}", md.mode()),
    }))
}

pub(super) fn text_ok(s: impl Into<String>) -> Result<CallToolResult, ErrorData> {
    Ok(CallToolResult::success(vec![ContentBlock::text(s.into())]))
}

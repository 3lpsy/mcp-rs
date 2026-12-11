use super::read::text_ok;
use crate::edit::{EditOp, apply_one, normalize_line_endings, unified_diff, validate_edits};
use crate::sandbox::{
    check_quota, create_parents, display, ensure_session_root, missing_parents, reject_symlink,
    replace_file, safe, settle,
};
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
pub struct WriteFileArgs {
    pub session_id: String,
    pub path: String,
    pub content: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct EditFileArgs {
    pub session_id: String,
    pub path: String,
    pub edits: Vec<EditOp>,
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct MoveFileArgs {
    pub session_id: String,
    pub source: String,
    pub destination: String,
    #[serde(default)]
    pub overwrite: bool,
}

pub async fn write_file(
    cfg: &Arc<Config>,
    t: &TenantCtx,
    args: WriteFileArgs,
) -> Result<CallToolResult, ErrorData> {
    let n = args.content.len();
    if n > cfg.max_file_bytes {
        return Err(tool_invalid(format!(
            "content exceeds max_file_bytes ({n} > {})",
            cfg.max_file_bytes
        )));
    }
    let lock = cfg.tenant_lock(&t.lock_id());
    let mut usage = lock.lock().await;
    let p = safe(cfg, t, &args.session_id, &args.path, false)?;
    let is_new = !p.exists();
    let mut replaced = 0usize;
    if !is_new {
        reject_symlink(&p)?;
        if p.is_dir() {
            return Err(tool_invalid(format!("path is a directory: {}", args.path)));
        }
        replaced = std::fs::metadata(&p).map(|m| m.len() as usize).unwrap_or(0);
    }
    let entries = missing_parents(&p) + usize::from(is_new);
    let next = check_quota(cfg, t, &mut usage, n, replaced, entries).await?;
    let written = create_parents(&p).and_then(|()| {
        replace_file(&p, args.content.as_bytes()).map_err(|e| tool_internal(format!("write: {e}")))
    });
    settle(&mut usage, next, written)?;
    let root = ensure_session_root(cfg, t, &args.session_id)?;
    json_result(&json!({ "path": display(&p, &root), "bytes": n }))
}

pub async fn edit_file(
    cfg: &Arc<Config>,
    t: &TenantCtx,
    args: EditFileArgs,
) -> Result<CallToolResult, ErrorData> {
    validate_edits(cfg, &args.edits)?;
    let lock = cfg.tenant_lock(&t.lock_id());
    let mut usage = lock.lock().await;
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
    let raw = std::fs::read_to_string(&p).map_err(|e| tool_invalid(format!("read: {e}")))?;
    let had_crlf = raw.contains("\r\n");
    let original = normalize_line_endings(&raw);
    let mut modified = original.clone();
    for edit in &args.edits {
        match apply_one(&modified, edit) {
            Some(m) => modified = m,
            None => {
                return Err(tool_invalid(format!(
                    "Could not find exact match for edit:\n{}",
                    edit.old_text
                )));
            }
        }
    }
    let root = ensure_session_root(cfg, t, &args.session_id)?;
    let diff = unified_diff(&original, &modified, &display(&p, &root));
    let out = if had_crlf {
        modified.replace('\n', "\r\n")
    } else {
        modified.clone()
    };
    if out.len() > cfg.max_file_bytes {
        return Err(tool_invalid(format!(
            "edited content exceeds max_file_bytes ({} > {})",
            out.len(),
            cfg.max_file_bytes
        )));
    }
    if !args.dry_run {
        let next = check_quota(cfg, t, &mut usage, out.len(), md.len() as usize, 0).await?;
        let written =
            replace_file(&p, out.as_bytes()).map_err(|e| tool_internal(format!("write: {e}")));
        settle(&mut usage, next, written)?;
    }
    let mut fence = String::from("```");
    while diff.contains(&fence) {
        fence.push('`');
    }
    text_ok(format!("{fence}diff\n{diff}{fence}\n\n"))
}

pub async fn move_file(
    cfg: &Arc<Config>,
    t: &TenantCtx,
    args: MoveFileArgs,
) -> Result<CallToolResult, ErrorData> {
    let lock = cfg.tenant_lock(&t.lock_id());
    let mut usage = lock.lock().await;
    let src = safe(cfg, t, &args.session_id, &args.source, true)?;
    reject_symlink(&src)?;
    let dst = safe(cfg, t, &args.session_id, &args.destination, false)?;
    let replaces = dst.exists();
    if replaces {
        reject_symlink(&dst)?;
        if !args.overwrite {
            return Err(tool_invalid(format!(
                "destination exists (pass overwrite=True to replace): {}",
                args.destination
            )));
        }
    }
    let next = check_quota(cfg, t, &mut usage, 0, 0, missing_parents(&dst)).await?;
    let moved = create_parents(&dst).and_then(|()| {
        std::fs::rename(&src, &dst).map_err(|e| tool_internal(format!("rename: {e}")))
    });
    settle(&mut usage, next, moved)?;
    if replaces {
        // The replaced target's size is not tracked, so the next check measures again.
        *usage = None;
    }
    let root = ensure_session_root(cfg, t, &args.session_id)?;
    json_result(&json!({
        "source": display(&src, &root),
        "destination": display(&dst, &root),
    }))
}

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use mcp_backend_shared::TenantCtx;
use mcp_backend_shared::errors::{tool_internal, tool_invalid};
use mcp_backend_shared::sha256_hex;
use rmcp::ErrorData;

use super::sessions::{SessionEntry, update_sessions};
use crate::server::Config;

pub fn validate_session_id(cfg: &Arc<Config>, session_id: &str) -> Result<(), ErrorData> {
    let s = session_id.trim();
    if s.is_empty() {
        return Err(tool_invalid("session_id required"));
    }
    if s.len() > cfg.max_session_id_chars {
        return Err(tool_invalid(format!(
            "session_id too long ({} > max_session_id_chars={})",
            s.len(),
            cfg.max_session_id_chars
        )));
    }
    if !s
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err(tool_invalid(
            "session_id must match [A-Za-z0-9._-]+ (no spaces or other chars)",
        ));
    }
    Ok(())
}

pub fn tenant_dir(cfg: &Arc<Config>, tenant: &TenantCtx) -> PathBuf {
    tenant.directory(&cfg.data_root, "filesystem")
}

pub fn sessions_file(cfg: &Arc<Config>, tenant: &TenantCtx) -> PathBuf {
    tenant_dir(cfg, tenant).join("sessions.json")
}

pub fn session_root_path(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
    session_id: &str,
) -> Result<PathBuf, ErrorData> {
    validate_session_id(cfg, session_id)?;
    let session_hash = sha256_hex(session_id);
    Ok(tenant_dir(cfg, tenant).join(session_hash.as_str()))
}

pub fn ensure_session_root(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
    session_id: &str,
) -> Result<PathBuf, ErrorData> {
    let root = session_root_path(cfg, tenant, session_id)?;
    if !root.exists() {
        // The count check, the directory and its entry change together under the index lock.
        update_sessions(cfg, tenant, |sessions| {
            let is_known = sessions.iter().any(|s| s.session_id == session_id);
            if !is_known && sessions.len() >= cfg.max_sessions {
                return Err(tool_invalid(format!(
                    "session count exceeded: {} >= max_sessions={}",
                    sessions.len(),
                    cfg.max_sessions
                )));
            }
            std::fs::create_dir_all(&root).map_err(|e| tool_internal(format!("mkdir: {e}")))?;
            if !is_known {
                sessions.push(SessionEntry {
                    session_id: session_id.to_string(),
                    description: String::new(),
                });
            }
            Ok(())
        })?;
    }
    std::fs::canonicalize(&root).map_err(|e| tool_internal(format!("canonicalize: {e}")))
}

/// A new path's missing parents are left for the caller to create once the quota allows them.
pub fn safe(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
    session_id: &str,
    user_path: &str,
    must_exist: bool,
) -> Result<PathBuf, ErrorData> {
    let root = ensure_session_root(cfg, tenant, session_id)?;
    let real = resolve_in_session(&root, Path::new(user_path.trim_start_matches('/')))?;
    if must_exist && !real.exists() {
        return Err(tool_invalid(format!("file not found: {user_path}")));
    }
    Ok(real)
}

/// Directories that creating `path` would add above it.
pub fn missing_parents(path: &Path) -> usize {
    path.ancestors().skip(1).take_while(|d| !d.exists()).count()
}

pub fn create_parents(path: &Path) -> Result<(), ErrorData> {
    match path.parent() {
        Some(parent) => {
            std::fs::create_dir_all(parent).map_err(|e| tool_internal(format!("mkdir parent: {e}")))
        }
        None => Ok(()),
    }
}

pub fn reject_symlink(p: &Path) -> Result<(), ErrorData> {
    match std::fs::symlink_metadata(p) {
        Ok(md) if md.file_type().is_symlink() => Err(tool_invalid(format!(
            "refusing to operate on symlink: {}",
            p.file_name().and_then(|s| s.to_str()).unwrap_or("?")
        ))),
        _ => Ok(()),
    }
}

pub fn display(p: &Path, root: &Path) -> String {
    match p.strip_prefix(root) {
        Ok(rel) => {
            let s = rel.to_string_lossy().to_string();
            if s.is_empty() || s == "." {
                "/".into()
            } else {
                format!("/{s}")
            }
        }
        Err(_) => p.to_string_lossy().to_string(),
    }
}

// Resolve links before interpreting the next component, including when the leaf is new.
pub(super) fn resolve_in_session(root: &Path, relative: &Path) -> Result<PathBuf, ErrorData> {
    let mut path = root.to_path_buf();
    for part in relative.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if path != root => {
                path.pop();
            }
            Component::Normal(name) => {
                path.push(name);
                match std::fs::symlink_metadata(&path) {
                    Ok(metadata) if metadata.is_symlink() => {
                        path = std::fs::canonicalize(&path)
                            .map_err(|_| tool_invalid("cannot resolve session link"))?;
                        if !path.starts_with(root) {
                            return Err(tool_invalid("path escapes session root"));
                        }
                    }
                    Ok(_) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(tool_internal(format!("stat session path: {e}"))),
                }
            }
            _ => return Err(tool_invalid("path escapes session root")),
        }
    }
    Ok(path)
}

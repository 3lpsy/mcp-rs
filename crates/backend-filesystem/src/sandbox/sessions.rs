use super::paths::sessions_file;
use super::replace::replace_file;
use crate::server::Config;
use mcp_backend_shared::TenantCtx;
use mcp_backend_shared::errors::tool_internal;
use rmcp::ErrorData;
use std::sync::Arc;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SessionEntry {
    pub session_id: String,
    #[serde(default)]
    pub description: String,
}

/// Saves replace the index atomically, so a read without the lock sees a whole version.
pub fn load_sessions(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
) -> Result<Vec<SessionEntry>, ErrorData> {
    let path = sessions_file(cfg, tenant);
    match std::fs::read_to_string(&path) {
        Ok(body) => serde_json::from_str(&body)
            .map_err(|_| tool_internal("session index is unreadable; repair sessions.json")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(tool_internal(format!("read session index: {e}"))),
    }
}

/// Runs `change` on the index under the workspace's index lock and saves the result, so
/// parallel calls cannot drop each other's entries.
pub fn update_sessions<R>(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
    change: impl FnOnce(&mut Vec<SessionEntry>) -> Result<R, ErrorData>,
) -> Result<R, ErrorData> {
    let lock = cfg.index_lock(&tenant.lock_id());
    let _held = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut sessions = load_sessions(cfg, tenant)?;
    let result = change(&mut sessions)?;
    let path = sessions_file(cfg, tenant);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| tool_internal(format!("mkdir: {e}")))?;
    }
    let body = serde_json::to_vec_pretty(&sessions)
        .map_err(|e| tool_internal(format!("encode session index: {e}")))?;
    replace_file(&path, &body).map_err(|e| tool_internal(format!("save session index: {e}")))?;
    Ok(result)
}

pub fn upsert_session(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
    session_id: &str,
    description: Option<String>,
) -> Result<(), ErrorData> {
    update_sessions(cfg, tenant, |sessions| {
        if let Some(s) = sessions.iter_mut().find(|s| s.session_id == session_id) {
            if let Some(d) = description {
                s.description = d;
            }
        } else {
            sessions.push(SessionEntry {
                session_id: session_id.to_string(),
                description: description.unwrap_or_default(),
            });
        }
        Ok(())
    })
}

pub fn remove_session(
    cfg: &Arc<Config>,
    tenant: &TenantCtx,
    session_id: &str,
) -> Result<(), ErrorData> {
    update_sessions(cfg, tenant, |sessions| {
        sessions.retain(|s| s.session_id != session_id);
        Ok(())
    })
}

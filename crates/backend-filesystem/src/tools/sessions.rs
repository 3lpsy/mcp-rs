use crate::sandbox::{
    ensure_session_root, load_sessions, remove_session, session_root_path, upsert_session,
};
use crate::server::Config;
use mcp_backend_shared::errors::{tool_internal, tool_invalid};
use mcp_backend_shared::{TenantCtx, json_result};
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListAllowedArgs {
    pub session_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DestroySessionArgs {
    pub session_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DescribeSessionArgs {
    pub session_id: String,
    pub description: String,
}

pub async fn list_allowed_directories(
    cfg: &Arc<Config>,
    t: &TenantCtx,
    args: ListAllowedArgs,
) -> Result<CallToolResult, ErrorData> {
    // Validate session_id shape without creating the dir.
    let _ = session_root_path(cfg, t, &args.session_id)?;
    json_result(&vec!["/".to_string()])
}

pub async fn destroy_session(
    cfg: &Arc<Config>,
    t: &TenantCtx,
    args: DestroySessionArgs,
) -> Result<CallToolResult, ErrorData> {
    let lock = cfg.tenant_lock(&t.lock_id());
    let mut usage = lock.lock().await;
    let root: PathBuf = session_root_path(cfg, t, &args.session_id)?;
    if !root.exists() {
        remove_session(cfg, t, &args.session_id)?;
        return json_result(&json!({ "session_id": args.session_id, "removed": false }));
    }
    let removed = std::fs::remove_dir_all(&root);
    // Even a partial removal changes the usage, so the next check measures it.
    *usage = None;
    removed.map_err(|e| tool_internal(format!("rmdir: {e}")))?;
    remove_session(cfg, t, &args.session_id)?;
    json_result(&json!({ "session_id": args.session_id, "removed": true }))
}

pub async fn list_sessions(cfg: &Arc<Config>, t: &TenantCtx) -> Result<CallToolResult, ErrorData> {
    let sessions = load_sessions(cfg, t)?;
    json_result(&sessions)
}

pub async fn describe_session(
    cfg: &Arc<Config>,
    t: &TenantCtx,
    args: DescribeSessionArgs,
) -> Result<CallToolResult, ErrorData> {
    if args.description.len() > cfg.max_description {
        return Err(tool_invalid(format!(
            "description exceeds {} chars (got {})",
            cfg.max_description,
            args.description.len()
        )));
    }
    ensure_session_root(cfg, t, &args.session_id)?;
    upsert_session(cfg, t, &args.session_id, Some(args.description.clone()))?;
    json_result(&json!({
        "session_id": args.session_id,
        "description": args.description,
    }))
}

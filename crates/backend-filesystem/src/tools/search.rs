use super::directory::dot;
use crate::sandbox::{display, ensure_session_root, safe};
use crate::server::Config;
use glob::Pattern;
use mcp_backend_shared::errors::tool_invalid;
use mcp_backend_shared::{TenantCtx, json_result};
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use std::sync::Arc;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SearchFilesArgs {
    pub session_id: String,
    pub pattern: String,
    #[serde(default = "dot")]
    pub path: String,
    #[serde(default)]
    pub exclude_patterns: Option<Vec<String>>,
}

pub async fn search_files(
    cfg: &Arc<Config>,
    t: &TenantCtx,
    args: SearchFilesArgs,
) -> Result<CallToolResult, ErrorData> {
    let root_path = safe(cfg, t, &args.session_id, &args.path, true)?;
    if !root_path.is_dir() {
        return Err(tool_invalid(format!("not a directory: {}", args.path)));
    }
    let pat = Pattern::new(&args.pattern).map_err(|e| tool_invalid(format!("bad pattern: {e}")))?;
    let excludes: Vec<Pattern> = args
        .exclude_patterns
        .unwrap_or_default()
        .iter()
        .filter_map(|p| Pattern::new(p).ok())
        .collect();
    let session_root = ensure_session_root(cfg, t, &args.session_id)?;
    let mut hits: Vec<String> = Vec::new();
    let mut truncated = false;
    // `filter_entry` prunes recursion: walkdir never descends into an excluded
    // directory rejected here.
    let walker = walkdir::WalkDir::new(&root_path)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            if e.file_type().is_symlink() {
                return false;
            }
            let name = e.file_name().to_string_lossy();
            !excludes.iter().any(|g| g.matches(&name))
        });
    for entry in walker {
        let Ok(e) = entry else { continue };
        if e.file_type().is_symlink() {
            continue;
        }
        let name_os = e.file_name();
        let name = name_os.to_string_lossy();
        if pat.matches(&name) {
            hits.push(display(e.path(), &session_root));
            if hits.len() >= cfg.max_search_hits {
                truncated = true;
                break;
            }
        }
    }
    hits.sort();
    if truncated {
        hits.push(format!("... (truncated at {})", cfg.max_search_hits));
    }
    json_result(&hits)
}

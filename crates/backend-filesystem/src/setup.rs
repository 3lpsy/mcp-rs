use crate::server;
use mcp_backend_shared::Backend;
use std::sync::Arc;

pub fn backend(opts: &mcp_config::Filesystem, root: &std::path::Path) -> Backend {
    let config = server::Config {
        data_root: root.to_owned(),
        max_file_bytes: opts.max_file_bytes,
        max_read_batch: opts.max_read_batch,
        max_edits: opts.max_edits,
        max_edit_bytes: opts.max_edit_bytes,
        max_description: opts.max_description_chars,
        max_tenant_bytes: opts.max_workspace_bytes,
        max_tenant_entries: opts.max_workspace_entries,
        max_sessions: opts.max_sessions,
        max_dir_entries: opts.max_dir_entries,
        max_tree_depth: opts.max_tree_depth,
        max_tree_nodes: opts.max_tree_nodes,
        max_search_hits: opts.max_search_hits,
        max_session_id_chars: opts.max_session_id_chars,
        locks: Default::default(),
        index_locks: Default::default(),
    };
    Backend::new(
        "filesystem",
        server::definitions(),
        server::FsServer::new(Arc::new(config)),
    )
}

use serde::Deserialize;

#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Filesystem {
    pub enabled: bool,
    pub max_file_bytes: usize,
    pub max_read_batch: usize,
    pub max_edits: usize,
    pub max_edit_bytes: usize,
    pub max_description_chars: usize,
    pub max_workspace_bytes: usize,
    pub max_workspace_entries: usize,
    pub max_sessions: usize,
    pub max_dir_entries: usize,
    pub max_tree_depth: usize,
    pub max_tree_nodes: usize,
    pub max_search_hits: usize,
    pub max_session_id_chars: usize,
}

impl Default for Filesystem {
    fn default() -> Self {
        Self {
            enabled: false,
            max_file_bytes: 10485760,
            max_read_batch: 32,
            max_edits: 64,
            max_edit_bytes: 262144,
            max_description_chars: 1024,
            max_workspace_bytes: 1073741824,
            max_workspace_entries: 100000,
            max_sessions: 256,
            max_dir_entries: 2000,
            max_tree_depth: 32,
            max_tree_nodes: 5000,
            max_search_hits: 2000,
            max_session_id_chars: 128,
        }
    }
}

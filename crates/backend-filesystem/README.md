# filesystem

Read, write, edit, search and list files. Each owner/workspace pair has a distinct
root under `storage.workspace_root`. Within it, tools take a session ID and a relative path.

Set `enabled = true` in `[backends.filesystem]` to register its tools on `/mcp` and
`/mcp-filesystem/`. The caller needs the `filesystem` scope.

| TOML field | Default | Purpose |
| --- | --- | --- |
| `max_file_bytes` | 10485760 | Maximum file read or write, and total per batch read |
| `max_edit_bytes` | 262144 | Maximum edit payload |
| `max_edits` | 64 | Edits per call |
| `max_read_batch` | 32 | Paths per batch read |
| `max_dir_entries` | 2000 | Entries per listing |
| `max_tree_depth` | 32 | Directory tree depth |
| `max_tree_nodes` | 5000 | Nodes in a directory tree |
| `max_search_hits` | 2000 | Results per search |
| `max_workspace_bytes` | 1073741824 | Filesystem quota per workspace |
| `max_workspace_entries` | 100000 | Files, directories and links per workspace |
| `max_sessions` | 256 | Session directories per workspace |
| `max_session_id_chars` | 128 | Session ID length |
| `max_description_chars` | 1024 | Write description length |

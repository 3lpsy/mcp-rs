# mcp-filesystem

File read/write/edit/search tools, sandboxed on disk per API key (plus an optional
per-session subdirectory). Common variables (`MCP_HOST`, `MCP_PORT`, `MCP_API_KEYS`,
`RUST_LOG`) are in the root README.

| Variable | Default | Purpose |
| --- | --- | --- |
| `MCP_DATA_ROOT` | `/data` | Root under which every tenant sandbox lives |
| `MCP_PATH_SALT` | (required) | Salt for hashing API keys into sandbox directory names |
| `MCP_MAX_FILE_BYTES` | `10485760` | Max bytes for a single read/write |
| `MCP_MAX_EDIT_BYTES` | `262144` | Max bytes for an edit payload |
| `MCP_MAX_EDITS` | `64` | Max edits per call |
| `MCP_MAX_READ_BATCH` | `32` | Max paths per batch read |
| `MCP_MAX_DIR_ENTRIES` | `2000` | Max entries returned by a directory listing |
| `MCP_MAX_TREE_DEPTH` / `MCP_MAX_TREE_NODES` | `32` / `5000` | Tree tool limits |
| `MCP_MAX_SEARCH_HITS` | `2000` | Max search results |
| `MCP_MAX_TENANT_BYTES` | `1073741824` | Disk quota per tenant sandbox |
| `MCP_MAX_SESSIONS_PER_TENANT` | `256` | Max session subdirectories per tenant |
| `MCP_MAX_SESSION_ID_CHARS` | `128` | Max session id length |
| `MCP_MAX_DESCRIPTION_CHARS` | `1024` | Max description length on writes |

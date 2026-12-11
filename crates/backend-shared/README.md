# mcp-backend-shared

What every backend crate shares with the gateway.

- `Backend`: a backend's scope, tool list, instructions and handler, plus a `Linker` when each
  credential links an upstream account. `mcp-routes-mcp` calls `invoke` after it has filtered
  the tool by the credential's scopes.
- `TenantCtx`: the owner, workspace, scopes and resource grants of the calling credential.
  It refuses malformed owner and workspace IDs, and `directory` gives the workspace's own
  storage path, so files and memory never cross workspaces.
- `McpError` and the `tool_invalid`/`tool_internal` helpers, and `json_result`, the text JSON
  result every backend returns.

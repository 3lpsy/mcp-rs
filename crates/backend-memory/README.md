# memory

Store knowledge graphs as NDJSON under `storage.workspace_root`. Entities, relations and
observations are shared by credentials bound to the same owner and workspace.

Set `enabled = true` in `[backends.memory]` to register its tools on `/mcp` and
`/mcp-memory/`. The caller needs the `memory` scope.

| TOML field | Default | Purpose |
| --- | --- | --- |
| `max_graph_bytes` | 33554432 | On-disk graph size per workspace |
| `max_entities` | 256 | Entities per call |
| `max_relations` | 256 | Relations per call |
| `max_observations` | 256 | Observations per call |
| `max_names` | 256 | Names per lookup |
| `max_query_chars` | 512 | Search query length |
| `max_string_chars` | 4096 | Length of a stored string |

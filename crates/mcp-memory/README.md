# mcp-memory

Knowledge-graph memory (entities, relations, observations) on an NDJSON store,
isolated on disk per API key. Common variables (`MCP_HOST`, `MCP_PORT`,
`MCP_API_KEYS`, `RUST_LOG`) are in the root README.

| Variable | Default | Purpose |
| --- | --- | --- |
| `MCP_DATA_ROOT` | `/data` | Root under which every tenant store lives |
| `MCP_PATH_SALT` | (required) | Salt for hashing API keys into store directory names |
| `MCP_MAX_GRAPH_BYTES` | `33554432` | Max on-disk graph size per tenant |
| `MCP_MAX_ENTITIES_PER_CALL` | `256` | Max entities per call |
| `MCP_MAX_RELATIONS_PER_CALL` | `256` | Max relations per call |
| `MCP_MAX_OBSERVATIONS_PER_CALL` | `256` | Max observations per call |
| `MCP_MAX_NAMES_PER_CALL` | `256` | Max names per lookup call |
| `MCP_MAX_QUERY_CHARS` | `512` | Max search query length |
| `MCP_MAX_STRING_CHARS` | `4096` | Max length of any stored string |

# mcp-litellm

Tools over a [LiteLLM](https://github.com/BerriAI/litellm) proxy's admin API: models,
spend, key info, logs. Common variables (`MCP_HOST`, `MCP_PORT`, `MCP_API_KEYS`,
`RUST_LOG`) are in the root README.

| Variable | Default | Purpose |
| --- | --- | --- |
| `LITELLM_BASE_URL` | (required) | LiteLLM proxy base URL |
| `LITELLM_MASTER_KEY` | (required) | Master key the MCP uses upstream |
| `LITELLM_TLS_SKIP_VERIFY` | `false` | Skip TLS verification to the proxy |
| `MCP_KEY_HASH_MAP` | (empty) | JSON scoping map — see below |
| `MCP_UPSTREAM_TIMEOUT` | `60` | Upstream request timeout (seconds) |
| `MCP_MAX_LOGS` | `2000` | Max log rows per call |

Call-out — **the MCP holds the master key, so scoping is mandatory**:
`MCP_KEY_HASH_MAP` is a JSON object mapping each MCP bearer key to the LiteLLM key
hashes (64-char hex) it may query, e.g. `{"<bearer>": ["<key-hash>", …]}`. Spend/log
tools only accept a `key_hash` present in the calling bearer's allowlist; a bearer
with no entry can query nothing. Hashes are compared in constant time.

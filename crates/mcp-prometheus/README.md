# mcp-prometheus

Prometheus queries, range queries, series/label discovery, rules, alerts, and server
metadata. Common variables (`MCP_HOST`, `MCP_PORT`, `MCP_API_KEYS`, `RUST_LOG`) are in
the root README.

| Variable | Default | Purpose |
| --- | --- | --- |
| `PROMETHEUS_URL` | (required) | Prometheus base URL |
| `PROMETHEUS_TOKEN` | (unset) | Bearer token auth upstream |
| `PROMETHEUS_USERNAME` / `PROMETHEUS_PASSWORD` | (unset) | Basic auth upstream |
| `PROMETHEUS_ORGID` | (unset) | `X-Scope-OrgID` header (Cortex/Mimir/Thanos) |
| `PROMETHEUS_TLS_CA_CERT` | (unset) | Path to a custom CA certificate |
| `PROMETHEUS_TLS_SKIP_VERIFY` | `false` | Skip TLS verification upstream |
| `PROMETHEUS_TIMEOUT` | `30` | Upstream request timeout (seconds) |
| `MCP_QUERY_TIMEOUT` | `30s` | Server-side PromQL timeout (Prom duration) |
| `MCP_MAX_SERIES` | `10000` | Cap on list-style results (`truncated` flag set) |
| `MCP_ALLOW_CONFIG` | `false` | Expose the config/flags endpoints |

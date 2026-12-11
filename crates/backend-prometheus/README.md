# prometheus

Run instant and range PromQL queries and inspect series, labels, rules, alerts and
server metadata.

Set `enabled = true` in `[backends.prometheus]` to register its tools on `/mcp` and
`/mcp-prometheus/`. The caller needs the `prometheus` scope.

| TOML field | Default | Purpose |
| --- | --- | --- |
| `url` | required | Prometheus base URL |
| `token_file` | unset | Bearer token for upstream requests |
| `username` | unset | Username for upstream basic authentication |
| `password_file` | unset | Private file paired with the basic-auth username |
| `organization` | unset | Value of the X-Scope-OrgID header |
| `ca_file` | unset | Additional trusted upstream certificate authority |
| `timeout_seconds` | 30 | Upstream HTTP deadline |
| `query_timeout` | `"30s"` | PromQL query timeout |
| `max_series` | 10000 | Maximum list size; larger results carry a truncation flag |
| `max_response_bytes` | 8388608 | Maximum upstream response size, from 65536 to 67108864 |
| `allow_config` | `false` | Allow reading the upstream config and flags |

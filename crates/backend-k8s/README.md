# k8s

Read pods, logs, events and resource usage within a configured set of namespaces.

Set `enabled = true` in `[backends.k8s]` to register its tools on `/mcp` and
`/mcp-k8s/`. The caller needs the `k8s` scope.

| TOML field | Default | Purpose |
| --- | --- | --- |
| `kubeconfig_file` | unset | Absolute path to a kubeconfig, otherwise use the in-cluster identity |
| `allowed_namespaces` | `[]` | Namespaces available to the tools; an empty list permits none |
| `reveal_env` | `false` | Include container environment values in pod output |
| `timeout_seconds` | 30 | Deadline per upstream call |
| `max_pods` | 100 | Pods per list |
| `max_events` | 200 | Events per list |
| `max_log_tail_lines` | 2000 | Tail lines per request |
| `max_log_bytes` | 65536 | Bytes per log response |

Give the upstream ServiceAccount read-only access to the same namespaces. The backend checks the namespace before contacting the API. With `reveal_env = false`, responses redact environment values and secret references.

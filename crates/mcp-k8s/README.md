# mcp-k8s

Read-only Kubernetes access: list/get pods, logs, events, resource usage. Common
variables (`MCP_HOST`, `MCP_PORT`, `MCP_API_KEYS`, `RUST_LOG`) are in the root README.

| Variable | Default | Purpose |
| --- | --- | --- |
| `MCP_K8S_ALLOWED_NAMESPACES` | (empty) | Comma-separated namespace allowlist |
| `MCP_K8S_REVEAL_ENV` | `false` | Include container env values in pod output |
| `MCP_K8S_LOCAL` | `false` | Use local kubeconfig instead of in-cluster config |
| `MCP_K8S_API_TIMEOUT` | `30` | Hard deadline (seconds) on every kube API call |
| `MCP_MAX_PODS` | `100` | Max pods per list |
| `MCP_MAX_EVENTS` | `200` | Max events per list |
| `MCP_MAX_LOG_TAIL_LINES` | `2000` | Max log tail lines |
| `MCP_MAX_LOG_BYTES` | `65536` | Max log bytes per call |

Call-outs:

- **Namespace allowlist is enforced before the API call.** A request for a namespace
  outside `MCP_K8S_ALLOWED_NAMESPACES` is rejected without touching the cluster; an
  empty allowlist means every request is rejected, so set it.
- **Secrets are redacted by default.** Container `env` values and secret refs are
  stripped from responses unless `MCP_K8S_REVEAL_ENV=true`. Only read verbs are
  exposed regardless; pair it with a read-only ServiceAccount all the same.

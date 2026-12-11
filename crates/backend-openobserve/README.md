# openobserve

Read OpenObserve data through a dedicated upstream account, including SQL, metrics,
traces and operational metadata.

Set `enabled = true` in `[backends.openobserve]` to register its tools on `/mcp` and
`/mcp-openobserve/`. The caller needs the `openobserve` scope.

| TOML field | Default | Purpose |
| --- | --- | --- |
| `url` | required | HTTPS base URL with optional deployment prefix |
| `username` | required | Dedicated upstream account name |
| `password_file` | required | Private password file read at startup |
| `organization` | `"default"` | Default organization; tools can select another accessible org |
| `ca_file` | unset | Additional trusted PEM certificate authority |
| `timeout_seconds` | 60 | Upstream request and query deadline |
| `max_rows` | 1000 | Maximum requested page size |
| `max_response_bytes` | 8388608 | Maximum complete JSON response size |

## Tools and coverage

| Tool | Reads |
| --- | --- |
| `list_streams` | Stream discovery and statistics, with upstream stream type, keyword and pagination |
| `get_stream_schema` | Fields, types and stream settings |
| `search_sql` | SQL queries, joins, CTEs, windows and aggregates over any stored stream |
| `field_values` | Distinct field values over an explicit time range |
| `search_around` | Context around a log/event timestamp |
| `query_metrics`, `query_metrics_range` | Instant/range PromQL over metrics stored in OpenObserve |
| `metric_metadata` | Labels, label values, series, metadata, exemplars and PromQL formatting |
| `read_traces` | Recent traces, span details/DAGs, LLM sessions, session details, users and time ranges |
| `read_metadata` | Organizations, settings, users, service accounts, alerts/history/groups, destinations/templates, dashboards/folders, functions/pipelines, saved views, reports, existing search jobs/results, sourcemaps, KV and stream relationships |

Browser RUM views, actions, errors and session/user metadata are all queryable through
`search_sql` on `_rumdata`. Logs/errors, audit records, Kubernetes events, builds, access logs,
journals and alert evaluations are ordinary streams. Traces remain SQL-queryable in addition
to the trace helpers. No stream, service, organization or lookback allowlist is imposed.
Metrics not ingested into OpenObserve remain available from their own metric store.

SQL and trace windows use epoch **microseconds**; PromQL uses **seconds**. Preserve and inspect
upstream partial-result and pagination fields. The gateway never silently truncates a response.
Metadata support depends on the upstream edition/version; unavailable APIs return an explicit
HTTP error. The route inventory follows OpenObserve v1.1.2.

## Read-only boundary

Tools map to fixed, reviewed GET operations or the SQL search POST. There is no arbitrary HTTP,
native MCP forwarding, user-supplied method/path, ingestion, mutation, alert trigger, token
minting or asynchronous search-job submission. SQL uses the upstream PostgreSQL grammar;
AST validation rejects writes, nested mutations, `SELECT INTO`, locking and statement batches.
Credential fields in configuration metadata and the backend's own credential values are
redacted. Upstream error bodies are withheld, redirects are refused and TLS cannot be disabled.
Ingestion-token listing is deliberately excluded: OpenObserve v1.1.2 creates a default token
when its GET list finds none. Credential values in named system-setting records are redacted
by the setting name as well as by ordinary JSON field names.
The legacy organization-settings GET is also excluded because it persists defaults when
absent. The modern system-settings read APIs remain available, including user-level resolution.

All credentials with this backend scope share the upstream account’s read access.
Rotate its password by updating the private file and restarting the server.

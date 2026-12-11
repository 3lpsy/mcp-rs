# Backend tracing

One exporter serves every route and backend in the running `mcp-server` process. Configure it
in `[telemetry.tracing]` in the server TOML; each key has an `MCP_TRACING_*` override, which
wins when set and not blank. JSON logging runs whether export is on or off.

| Key | Variable | Default | Purpose |
| --- | --- | --- | --- |
| `enabled` | `MCP_TRACING_ENABLED` | `false` | Enable OTLP export |
| `endpoint` | `MCP_TRACING_ENDPOINT` | unset | Complete HTTPS OTLP traces URL |
| `headers_file` | `MCP_TRACING_HEADERS_FILE` | unset | Private JSON object of export headers |
| `sample_rate` | `MCP_TRACING_SAMPLE_RATE` | `0.1` | Sampling ratio from 0 through 1 |
| `service_name` | `MCP_TRACING_SERVICE_NAME` | `mcp-rs` | Bounded service identifier |
| `environment` | `MCP_TRACING_ENVIRONMENT` | `production` | Bounded deployment identifier |

`[server]` also sets `slow_query_ms` (default `200`, `MCP_LOG_SLOW_QUERY_MS`) and
`slow_outbound_ms` (default `30000`, `MCP_LOG_SLOW_OUTBOUND_MS`):
a database statement or an outbound call at least that slow is logged as a warning, with no
statement, query or URL in it. `0` turns a warning off. A build may set
`MCP_SOURCE_REVISION` at compile time; a 40-character commit becomes `vcs.ref.head.revision`.

With tracing disabled, the other keys and the header file are not read and no thread starts.
With it enabled, invalid settings fail before the listener starts and name the rule, never the
value. Endpoint credentials, query strings and fragments are refused. Credentials belong in the
header file, which must be a regular file of at most 8192 bytes with no access for other users
(`0600`, or group-readable `0440`); it admits at most 16 unique headers and no transport,
cookie or proxy header. Unix opens are nonblocking and check the opened descriptor, so a FIFO
cannot stall startup; secret-volume symlinks work.

## What is spanned

Every span has scope `mcp.explicit` and a name from a closed list:

- `http.request.handle`: one server span per request except `/healthz`, with method, route
  template (`/mcp`, one literal `/mcp-<scope>` per configured backend, `/manage/{area}`, `/oauth/token`,
  ...), status and the count of database statements the request ran. MCP answers are JSON, so the
  span ends with the body. An event-stream answer, which rmcp sends only when a handler emits a
  message before its result (none here does), ends the span with its head; the `mcp.*` unit
  still times the handler to its end.
- MCP methods: `mcp.discover`, `mcp.tools_list`, `mcp.tools_call`, continued across rmcp's task
  boundary through the request's extensions. `tool.call` around the backend's work, with
  `gen_ai.tool.name` (a name the catalog registered) and `mcp.backend` (the scope).
- Authentication: `auth.credential` (API key or OAuth access token on an MCP route),
  `auth.session` (the operator's browser session), `oauth.exchange`, `oauth.grant`,
  `oauth.revoke`.
- Operator writes: `manage.key_create`, `manage.key_revoke`, `manage.grant_revoke`,
  `manage.workspace_create`, `manage.workspace_rename`, `manage.workspace_archive`, and the
  account link a key may carry, `link.begin` and `link.poll`.
- Outbound client spans with `mcp.destination`: `oidc.discovery`, `oidc.token`, `oidc.jwks`,
  `oidc.userinfo` (`openid`), `kubernetes.request`, `prometheus.request`,
  `openobserve.request`, `litellm.request`, `searxng.search`, `web.fetch` (`web`),
  `caldav.request` (`caldav`). A span covers the call and the bounded read of its body
  (each backend's configured response limit, a fetched page's byte cap, 256 KiB for the OpenID
  provider); a Kubernetes span covers the API future under its deadline and records the status
  of every answer. A transport error, a timeout or the caller's refusal of the answer fails the
  span. A status outside 2xx (`Operation::is_answer`) is recorded and warned about, and fails
  the span only through the caller: a CalDAV status is judged after the span ends.
- `database.query`: every statement on the identity database, timing only, under the unit that
  ran it. `startup.migrations` and `startup.seeds` at start.

The server runs no background worker or timer, so there is no worker span.

No tool argument, prompt, SQL, metric query, path, URL, tenant identifier, header, request id,
response content, error message or stack trace becomes a span attribute: the exporter keeps only
an allow-list of keys and values and drops every event and link.

## Logs

Each unit opens a `tracing` span, so a line logged inside carries `op` and, when known,
`tool` and `backend`; with export on, every line inside a trace carries `trace_id`, `span_id`
and `trace_flags` from the active context, which an event's own fields cannot forge. A unit
inside the process logs `operation finished` at debug. An outbound call logs one line: `outbound
call finished` at debug, or a warning: `outbound call failed` for a failure or a status outside
2xx, `outbound call cancelled`, or `slow outbound call`. It names the destination kind, peer
host (and path for a fixed API path), status, `attempts`, the upstream's machine code
(`upstream_code`, such as a Kubernetes `NotFound`) and `elapsed_ms`. A failure's `error` is the transport's own text with no URL, or a fixed
phrase; never a namespace, resource, query, path, tenant or token.

## Propagation

An incoming request from the TLS front on loopback continues exactly one lower-case W3C
version-00 `traceparent` with nonzero ids; any other peer starts a root, so no client picks its
trace or forces sampling. Baggage and tracestate are ignored. Every traced response returns its own `traceparent`.
Outbound, `traceparent` goes only to operator-run peers that continue it: Kubernetes,
Prometheus, OpenObserve and LiteLLM. Pages the web tool fetches, SearXNG, the CalDAV server and
the OpenID provider never receive it.

## Delivery

The queue holds at most 256 finished spans and exports batches of at most 32 every second; a
full queue drops and counts spans and never blocks a request. Exports are OTLP protobuf over
HTTPS with certificate checks, no redirects and no ambient proxy, two seconds each. The
exporter's runtime keeps one worker thread, so a pooled connection the collector closes while
idle is noticed and replaced before the next export. A collector that stops taking batches is
one `Telemetry export failed` warning at the 1st, 2nd, 4th, ... failed batch, naming its host
and the reason, and one `Telemetry export recovered` line when it takes one again. Local
sampling cannot be overridden by a remote sampled bit. At shutdown the HTTP owner drains for
five seconds, cancels what remains, and the exporter flushes within five more. Counters
describe local delivery attempts, not what the collector stored; telemetry failures never
change tool results.

The stateless endpoint accepts MCP `2026-07-28` over POST on the aggregate and individual
backend routes. Incoming requests are bounded to 16 MiB before JSON parsing, whether or not
tracing is on.

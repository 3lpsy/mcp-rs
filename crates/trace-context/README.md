# mcp-trace-context

Names the units of work worth a span and carries their trace context across asynchronous work.
It installs no provider, exporter, worker or network client: until `mcp-telemetry` does, every
span here is a no-op and only the `tracing` side remains.

- `Operation`: the fixed vocabulary (`mcp.tools_call`, `tool.call`, `auth.credential`,
  `oauth.exchange`, `manage.key_create`, `link.begin`, `kubernetes.request`, ...). A span's
  name is always one of these, never text from a request, a tool argument or an upstream.
- `operation(name, future)` and `operation_result(name, future)`: one span around a unit. The
  second marks the span failed when the unit returns `Err`; `Unit::run_judged` lets the unit
  judge its own output, such as a tool result flagged as an error. A unit that is dropped
  before it ends is marked cancelled.
- `Unit::new(name).with_tool(..).with_backend(..)`: the same with the attributes a span may
  carry. Values are checked: a plain id, never free text. Pass only a tool name the catalog
  resolved.
- An outbound unit (`Operation::destination`: `openid`, `kubernetes`, `prometheus`,
  `openobserve`, `litellm`, `searxng`, `web`, `caldav`) is a client span that names its
  destination's kind, never its host. Inside it `note_status(code)` and `note_peer(host, path)`
  (with `note_resends` and `note_upstream_code`) record what its one closing line says:
  `outbound call finished` at debug, or a warning when it failed, got a status
  `Operation::is_answer` does not expect, was dropped or took longer than
  `set_slow_outbound_threshold`. Only the unit's `Err` fails the span. `traceparent()` is the
  header that continues the trace at a peer `Operation::is_propagated` names.
- Each unit also opens a `tracing` span with `op` and, when known, `trace_id`, `tool` and
  `backend`, so every line logged inside carries them. Work inside the process logs one
  `debug` line with its `elapsed_ms` when it ends.
- `parent(headers)`: the validated W3C `traceparent` of a request, without baggage.
  `Carried`: the current context and `tracing` span (`Carried::current()`), run later with
  `run()`; a request keeps one in its extensions for the MCP handlers rmcp polls in other
  tasks. `in_current_context(future)` does the same for a future spawned now.
- `current_identity()`: the trace and span ids of the current context, for log lines.
- `database_query(elapsed)`: a `database.query` span under the current one, and a warning with
  no statement in it when the query took longer than `set_slow_query_threshold`.
- `count_statements(future)`: how many statements a unit ran and how long they took, carried in
  the trace context; a scope adds its totals to the one around it.

Never pass a credential, a tool argument, a result, a path or a query to anything here.

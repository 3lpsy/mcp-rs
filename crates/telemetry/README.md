# mcp-telemetry

Optional export of traces to an OTLP/HTTP collector, in the shape the sibling projects use.
With `telemetry.tracing.enabled = false` (the default) nothing here runs: no provider, no
thread, no client, and the header file is never opened.

- `TracingRuntime::new(settings, version, revision)`: validates the settings, reads the private
  header file, starts the exporter thread and installs the global provider. `shutdown()`
  flushes within five seconds; dropping it does the same.
- `trace_request`: the axum middleware. One `http.request.handle` server span per request with
  the route template, continued from a valid `traceparent` only when the peer is the loopback
  front (`ConnectInfo`), answered with the span's own
  `traceparent` header, and holding the count of database statements the request ran. It puts
  the request's `Carried` in its extensions for the MCP handlers rmcp polls elsewhere. An
  event-stream answer ends its span with the response head.
- `processor`: a queue of 256 spans sent in batches of 32. A full queue drops spans and counts
  them (`TracingRuntime::statistics`); it never blocks a request.
- `transport`: HTTPS only, protobuf, no redirects, no proxy, two-second timeouts.
- `outage`: a collector that stops taking batches is one `Telemetry export failed` warning at
  the 1st, 2nd, 4th... failed batch, with the collector's host and the reason, and one
  `Telemetry export recovered` line when it takes one again.
- `policy`: the allow-list. A span leaves only if its scope is `mcp.explicit`, its name is
  `http.request.handle`, `database.query` or an `Operation`'s, and every attribute is one of:
  method, route template, status, `error.type`, `db.system.name`, the statement count, the tool
  name, the backend scope and the kind of destination of an outbound call. Events and links
  are dropped. A credential, a tool argument, a result, a query or a URL has no attribute to
  travel in.

Settings are `[telemetry.tracing]` in `config.example.toml`; [backend tracing](../../docs/TRACING.md)
says what a deployment sets.

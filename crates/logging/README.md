# mcp-logging

`init_tracing` installs the process's JSON log format at the configured level (an `EnvFilter`
expression). `JsonContext` adds the fields of the spans an event runs in, so a line logged
inside a traced unit carries its `op`, `tool` and `backend`, and `trace_id`, `span_id` and
`trace_flags` from the active trace context, so logs and exported spans correlate. An event's
own fields cannot supply the trace ids.

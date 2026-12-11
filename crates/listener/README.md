# mcp-listener

Serves the axum router over HTTP/1 and HTTP/2 and stops it in order. `run` accepts
connections until the shutdown future resolves, then asks each connection to finish
gracefully within `ShutdownBudget::drain` and cancels what is left after
`ShutdownBudget::cancellation`. `Lifecycle` tracks the spawned connection and request tasks,
so in-flight MCP calls see the cancellation instead of being dropped.
Each request carries its peer address as `ConnectInfo<SocketAddr>`, which tracing reads to
trust a `traceparent` from the loopback front only.

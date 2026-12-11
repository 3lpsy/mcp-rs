# mcp-routes-mcp

The MCP transport. `RpcRoutes` serves stateless Streamable HTTP at `/mcp` and each
`/mcp-<scope>/`, plus `/healthz`. `Catalog` holds the enabled backends, lists only the tools
the caller's scopes allow and routes a call to its backend. `RequestAudit` writes each call's
audit row. Every call runs under the listener's `Lifecycle`, records its trace span and sees
the cancellation when the server stops.

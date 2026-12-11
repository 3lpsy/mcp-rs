# mcp-config

The server's TOML configuration: `[server]`, `[storage]`, `[auth]`, `[backends.*]`,
`[telemetry.tracing]` and `[telemetry.rum]`. `Config::read` loads one file and validates it;
every table denies unknown fields, so a misspelled key fails at startup. The crate parses no
command line.

The environment overrides trace export and the slow-log thresholds only: `MCP_TRACING_ENABLED`,
`_ENDPOINT`, `_HEADERS_FILE`, `_SAMPLE_RATE`, `_SERVICE_NAME` and `_ENVIRONMENT` win over the
matching `[telemetry.tracing]` key, and `MCP_LOG_SLOW_QUERY_MS` and `MCP_LOG_SLOW_OUTBOUND_MS`
over `[server]`'s `slow_*_ms`; a blank variable counts as unset. A value that does not parse is
refused by name, never echoed.

Secrets are never inline: `secret` reads an absolute file path a key names, up to 64 KiB.
`upstream` accepts only an `http` or `https` URL with a host and no credentials, query or
fragment. `config.example.toml` at the repository root shows every table.

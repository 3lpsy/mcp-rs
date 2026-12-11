# mcp-server

The `mcp-server` executable: `mcp-server [--config PATH]`, default `/etc/mcp/config.toml`.
It reads the configuration, starts logging and trace export, opens each enabled backend,
opens the identity store (with the link key when a linked backend is enabled), seeds the
configured keys, and serves until SIGTERM or SIGINT.

Tests in `tests/` start the real server with upstream fakes and call every backend through
the MCP protocol.

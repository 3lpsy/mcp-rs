# mcp-rs

A Rust workspace of small, single-binary [MCP](https://modelcontextprotocol.io) servers
speaking streamable HTTP, built on [rmcp](https://github.com/modelcontextprotocol/rust-sdk).
All servers ship together in one distroless container image; `MCP_BIN` picks which one runs.

| Server | Purpose |
| --- | --- |
| `mcp-filesystem` | File read/write/edit tools, sandboxed on disk per API key |
| `mcp-k8s` | Read-only Kubernetes access (pods, logs, events, top) with secret redaction |
| `mcp-litellm` | LiteLLM proxy tools (models, spend, keys), scoped per API key |
| `mcp-memory` | Knowledge-graph memory on an NDJSON store, isolated per API key |
| `mcp-prometheus` | Prometheus queries, series discovery, rules, alerts, server metadata |
| `mcp-searxng` | SearXNG web search plus SSRF-guarded page fetch |
| `mcp-time` | Timezone-aware time and conversion tools |

`crates/mcp-common` is the shared library: streamable-HTTP server boot, bearer-token auth
middleware (`Authorization: Bearer`, with an `?api_key=` query fallback), per-tenant key
hashing, NDJSON store, structured logging, and the error envelope. `crates/mcp-launcher`
is the container entrypoint — it execs the sibling binary named by `MCP_BIN`.

**Warning:** built for a trusted LAN/VPN behind your own TLS termination. It has not been
reviewed for exposure to the open internet. If you use the public images, pin a tagged
version or digest — breaking changes are to be expected.

## Build

```
cargo build --release            # all binaries
cargo test --workspace           # everything, including black-box server tests
just                             # list task-runner recipes
```

Every server reads `MCP_HOST` (default `0.0.0.0`), `MCP_PORT` (default `8000`),
`MCP_API_KEYS` (comma-separated accepted bearer keys), and `RUST_LOG`.

## Container image

One image carries every server under `/usr/local/bin/`; the `mcp-launcher` entrypoint
execs the one named by `MCP_BIN`:

```
docker build -t mcp-rs .
docker run --rm -e MCP_BIN=mcp-time -e MCP_API_KEYS=dev -p 8000:8000 mcp-rs
```

Alternatively skip the launcher and set the container entrypoint/command to
`/usr/local/bin/mcp-<name>` directly.

`CRATES_REGISTRY` is an optional build arg pointing at a sparse-index crates.io mirror
(e.g. a caching or cooldown proxy such as
[chilled-proxy](https://github.com/3lpsy/chilled-proxy)); unset, the build fetches from
crates.io directly. CI publishes `ghcr.io/3lpsy/mcp-rs` — semver tags on tagged releases,
`latest` from `main`.

## License

MIT.

## MCP Specific Variables

Each server documents its own variables (and any behavior worth knowing) in its crate
README:

- [mcp-filesystem](crates/mcp-filesystem/README.md)
- [mcp-k8s](crates/mcp-k8s/README.md)
- [mcp-litellm](crates/mcp-litellm/README.md)
- [mcp-memory](crates/mcp-memory/README.md)
- [mcp-prometheus](crates/mcp-prometheus/README.md)
- [mcp-searxng](crates/mcp-searxng/README.md)
- [mcp-time](crates/mcp-time/README.md)

`/healthz` answers unauthenticated; everything else requires a key.

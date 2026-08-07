# mcp-searxng

Web search through a [SearXNG](https://github.com/searxng/searxng) instance, plus an
SSRF-guarded page fetch. Common variables (`MCP_HOST`, `MCP_PORT`, `MCP_API_KEYS`,
`RUST_LOG`) are in the root README.

| Variable | Default | Purpose |
| --- | --- | --- |
| `MCP_SEARXNG_URL` | `http://localhost:8080` | SearXNG base URL |
| `MCP_SEARXNG_CATEGORIES` | `general,images,…` | Accepted search categories |
| `MCP_SEARCH_TIMEOUT` | `15` | Search timeout (seconds) |
| `MCP_FETCH_TIMEOUT` | `15` | Page-fetch timeout (seconds) |
| `MCP_FETCH_MAX_BYTES` | `10485760` | Max fetched body size |
| `MCP_FETCH_MAX_REDIRECTS` | `5` | Max redirects on fetch |
| `MCP_ALLOWED_PRIVATE_CIDRS` | (empty) | CIDRs exempted from the fetch SSRF guard |

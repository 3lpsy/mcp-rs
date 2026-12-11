# searxng

Search a SearXNG instance or fetch a page with destination checks across redirects. A fetch
checks the addresses it connects to, at connect time, and ignores proxy settings.

Set `enabled = true` in `[backends.searxng]` to register its tools on `/mcp` and
`/mcp-searxng/`. The caller needs the `searxng` scope.

| TOML field | Default | Purpose |
| --- | --- | --- |
| `url` | `"http://localhost:8080"` | SearXNG base URL |
| `categories` | general, images, videos, news, map, music, it, science, files, social media | Array of permitted search categories |
| `search_timeout_seconds` | 15 | Deadline for a search |
| `fetch_timeout_seconds` | 15 | Deadline for a page fetch |
| `fetch_max_bytes` | 10485760 | Maximum fetched body size |
| `fetch_max_redirects` | 5 | Maximum redirect hops |
| `allowed_private_cidrs` | `[]` | Explicit network ranges allowed by the page-fetch policy |

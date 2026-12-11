# mcp-router

`application` composes the server's router: the unauthenticated health route, the MCP
endpoints behind `mcp-routes::protect`, and, when OIDC is configured, the operator, OAuth and
consent routes. Tests in `tests/` drive the composed router in process on a temporary
database.

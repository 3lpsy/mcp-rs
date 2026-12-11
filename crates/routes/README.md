# mcp-routes

HTTP registration around the handlers.

- `protect` puts every MCP endpoint behind `Access`: one credential, as a Bearer header or an
  `api_key` query value (never both), checked against the store and the endpoint's resource,
  with the OAuth challenge on refusal.
- `management` registers the operator, OAuth metadata, authorization, token and consent routes
  of `mcp-handlers`.
- `LiteLlmGrants` maps seeded keys and credentials to the LiteLLM keys they may read.

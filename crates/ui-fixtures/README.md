# mcp-ui-fixtures

Emits deterministic `uishot` JSON fixture bundles built directly from `mcp-wire` and
`mcp-wire-meta` types, so local web UI previews and screenshot captures run against the compiled
WASM bundle without a running server or database.

## CLI

```text
mcp-ui-fixtures --list              # print scenario names, one per line
mcp-ui-fixtures --scenario <name>   # print one scenario as JSON
mcp-ui-fixtures [--all]             # print the full schema v1 fixture bundle
```

## Scenarios

- `default`: signed-in operator with populated API keys (seeded, linked-scope, revoked, paged and
  workspace-filtered), OAuth grants (active, expired, paged and workspace-filtered), workspaces
  (default, active-blocked and archivable), audit logs (paged), pending consent, one-time key
  creation and completed upstream account linking.
- `empty`: signed-in operator with empty keys, grants, workspaces, logs and ineligible consent.
- `no-default-workspace`: eligible workspaces with none marked default, empty keys list with key
  creation enabled, and an unnamed OAuth consent client falling back to `client_id`.
- `custom-default-workspace`: default workspace named `Personal` so selectors append `(default)`.
- `link-pending`: populated state where upstream account linking stays waiting for approval.
- `expired`: expired consent request and upstream link polling returning 410 Gone.
- `action-error`: populated state where all form submissions and upstream linking return API errors.
- `signed-out`: every management and consent API endpoint returns 401 (`ErrorCode::Unauthorized`).
- `forbidden`: every management and consent API endpoint returns 403 (`ErrorCode::Forbidden`).
- `error`: every management and consent API endpoint returns 503 (`ErrorCode::Unavailable`).

## Callers

- `forge-ci uishot` (`webui/shots.toml`) and local preview tooling.
- Unit tests verifying every scenario serializes cleanly from `mcp-wire` envelopes.

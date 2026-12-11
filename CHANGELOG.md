# Changelog

## 0.6.0

- Breaking configuration change: the trace export keys moved from `[telemetry]` to
  `[telemetry.tracing]` (`enabled`, `endpoint`, `headers_file`, `sample_rate`, `service_name`,
  `environment`). A config that still sets them under `[telemetry]` is refused at startup, so a
  deployment must change its config in the same rollout as this image. Each key now has an
  `MCP_TRACING_*` environment override; `[server]` gains `slow_query_ms` and `slow_outbound_ms`
  (`MCP_LOG_SLOW_QUERY_MS`, `MCP_LOG_SLOW_OUTBOUND_MS`).
- Tracing covers every route (by route template), each MCP method and tool call (tool name
  only), credential, session and OAuth checks, each `/manage` write and account link step, every
  outbound call as a client span naming its destination kind (its bounded body read included),
  every database statement and startup. A transport error or the caller's error fails an
  outbound span; a status outside 2xx alone is a warning line, not a failed span. Log lines
  carry the unit's `op`, `tool` and `backend` and the trace ids. An incoming `traceparent` is
  continued only from the loopback front. See `docs/TRACING.md`.
- The trace exporter no longer drops the first batch after an idle period: a pooled
  connection the collector closed is now noticed and replaced.

## 0.5.8

- Public OAuth clients (`[[auth.clients]]`) accept `rotate_refresh_tokens = false` (default
  `true`) so multi-process clients sharing one credential cache reuse their active refresh token
  without triggering `grant/replay` revocation, while authorization codes stay single-use.
- Aligned the web UI API client, router, and fixtures and added full `uishot` coverage.

## 0.5.7

- Browser monitoring, still off unless `[telemetry.rum]` enables it, now sends what identifies
  a bug: request failures with method, status, URL, route template and the server's error
  body, panics with message and location, and views, requests and clicks on every management
  page. Only credentials and session tokens are redacted, by the new `mcp-redact` crate.

## 0.5.6

- LiteLLM grants can name configured authentication seeds. Changing a seed bearer takes effect on restart with the same grant file.

## 0.5.5

- No change in behaviour or configuration. CI moves to forge-ci 0.8.46, folder modules keep
  their code out of the module root, and comments drop the history of the earlier server.

## 0.5.4

- No change in behaviour or configuration. The libraries return their own typed errors in
  place of `anyhow`, with the same messages; only the server binary and the tests keep
  `anyhow`. The filesystem and memory backends can no longer fail to start.

## 0.5.3

- No change in behaviour or configuration. The source follows the layout the sibling
  projects share: workspace dependencies and lints, `view-*` web UI screens, `tests/e2e` for the
  browser journeys, re-export-only `lib.rs` files and one README per crate.

## 0.5.2

- Keep a revoked seeded key revoked. A configured seed no longer restores it at the next start;
  give the seed a new secret to issue a new key.
- Check `fetch` addresses when the connection opens, so a host that resolves to a blocked
  address after the check is refused. Fetches ignore proxy settings, resolve under the fetch
  timeout, and no longer panic on an untyped page with a multibyte character at byte 1024.
- Refuse Prometheus `get_flags` unless `allow_config` is set, as the README says, and fail a
  response larger than the new `max_response_bytes` (default 8 MiB) instead of buffering it.
- Count files, directories and links against the new filesystem `max_workspace_entries`
  (default 100000), check both quotas before creating a directory, share one
  `max_file_bytes` budget across a batch read, refuse writes onto directories, keep the
  session index under a lock, and match whitespace-tolerant edits in linear time.
- Answer token failures with their own OAuth codes: only a dead code or refresh token is
  `invalid_grant`, and a storage failure is 503 `temporarily_unavailable`.
- Check the consent form before taking its request and redirect the client on a later
  failure. Each pending authorization has its own cookie, so parallel authorizations in one
  browser no longer displace each other.
- Audit refresh-token replay (`grant/replay`) and client revocations (`grant/client-revoke`).
  Requests without a credential write one audit row a minute with a logged count, and a full
  table of pending sign-ins or consents drops its oldest entry instead of refusing new ones.
- Delete grant tokens that can never authenticate again, sync the database at checkpoints
  rather than every commit, and open concurrent fresh databases in WAL without
  "database is locked".
- Read every page of Kubernetes events before sorting, and say `truncated` when pages remain.
- Let browsers revalidate management assets with an ETag, keep `mcp.method` on exported
  `server/discover` spans, and keep search queries and fetched URLs out of SearXNG logs.
- A handler panic now ends its own request, not the process. Workspace packages are named
  `mcp-backend-*` and `mcp-webui-routes`.

## 0.5.1

- Fix the consent and key-creation layout. Every cell of the calendar grid spans its row and
  sits on the calendar name's first line, the owner moves under the name so names keep their
  width on a phone, and each linked-account state keeps one line height. Form sections share
  one 1rem gap, checkboxes align with the form's edge, and a disabled button looks disabled.

## 0.5.0

- Add the `rustical` backend: events and tasks in the calendars a credential was granted,
  recurrences expanded by a CalDAV time-range report.
- Add resource scopes. A linked backend asks the operator to connect an upstream account at
  consent or key creation and to choose its resources and levels; the server seals the
  upstream app token with `auth.link_key_file`, names it per link and deletes the sealed
  copy on revocation or expiry.

## 0.4.1

- Fix OAuth consent in browsers. The consent page asked for `no-referrer`, so browsers
  posted its form with `Origin: null` and the server refused every decision.
- State the cause on each 403 page and log it with a stable `cause` field.
- Return an `error_description` naming the failed check from `/oauth/authorize`.
- Serve `/authorize` and `/token` for clients that fall back to the default OAuth paths.

## 0.4.0

- Run eight backends in one server with typed TOML and MCP 2026-07-28 at
  `/mcp` and each enabled backend URL. Clients need support for that protocol.
- Authorize clients with scoped OAuth grants or API keys, bind each credential
  to a workspace, and manage access with the Zitadel operator role.
- Store filesystem and memory data under authenticated user and workspace IDs.
  Existing installations can import configured startup keys into a fresh workspace.

## 0.3.2

- No server behavior changes.
- Rename the configured development recipes by what they run: `cargo-fmt`, `cargo-clippy`,
  `cargo-test`, `cargo-build` and `cargo-check` replace `fmt`, `lint`, `test`, `build` and
  `check-all`. The `public-*` recipes are unchanged.
- One generated internal CI workflow builds, tests and publishes the release image.

## 0.3.0

- Add opt-in backend tracing across all eight servers, with bounded OTLP export,
  HTTP/MCP/upstream timings and trace-correlated JSON logs. Tracing defaults to off.
- Own HTTP connections and MCP workers through shutdown, cancelling disconnected or
  pending requests before closing the exporter.
- Limit streamed request bodies to 16 MiB before JSON parsing and return HTTP 413
  for oversized requests. Per-tool input and storage limits remain in effect.

## 0.2.0

- Add `mcp-openobserve`: read-only SQL, RUM, logs/errors, metrics, traces, alerts,
  dashboards and configuration discovery across accessible organizations.
- Keep OpenObserve credentials in the backend. Existing MCP tenant keys authenticate clients;
  fixed read operations, SQL AST validation and credential redaction enforce the boundary.
- Include the OpenObserve backend in the launcher and container binary inventory.

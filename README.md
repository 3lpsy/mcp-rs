# mcp-rs

`mcp-server` serves nine configurable backends over stateless MCP Streamable HTTP.
Clients connect to `/mcp` to discover the tools their credential can use. A client that
only needs one backend can use its `/mcp-<scope>/` endpoint on the same server.

| Scope | Tools |
| --- | --- |
| [filesystem](crates/backend-filesystem/README.md) | Read, write, edit and search files within a workspace and session |
| [k8s](crates/backend-k8s/README.md) | Read pods, logs, events and resource usage in permitted namespaces |
| [litellm](crates/backend-litellm/README.md) | Read key information and spend for the calling credential’s assigned LiteLLM keys |
| [memory](crates/backend-memory/README.md) | Store entities, relations and observations in the selected workspace |
| [openobserve](crates/backend-openobserve/README.md) | Query streams, traces, metrics and metadata |
| [prometheus](crates/backend-prometheus/README.md) | Query PromQL, series, rules, alerts and server metadata |
| [rustical](crates/backend-rustical/README.md) | Read and change events and tasks in the calendars each credential was granted |
| [searxng](crates/backend-searxng/README.md) | Search the web and fetch pages with address and redirect checks |
| [time](crates/backend-time/README.md) | Read and convert time across IANA time zones |

## Run the server

Start with [config.example.toml](config.example.toml). Set `server.public_origin` to the external
HTTPS origin and put the listener behind your TLS reverse proxy on a trusted LAN or VPN.
Enable the backends you need. The example enables `time` and `memory`. Configure upstream authentication using the backend’s file references. Give the server a private, writable data directory
for its SQLite database and workspace files. Back up both together.

```sh
mcp-server --config /etc/mcp/config.toml
```

The default path is `/etc/mcp/config.toml`. The container runs as UID/GID 777. To run the
public image locally, place your configuration and referenced files in a directory mounted
as `/etc/mcp`, and prepare a persistent data directory writable by that identity.

```sh
just public-image-build
just public-image-run ./configuration ./data
```

The recipe publishes port 8000 on host loopback. Forward your HTTPS origin to that listener.
`GET /healthz` is unauthenticated. Configure clients for protocol `2026-07-28`; discovery,
tool listing and tool calls are independent POST requests. An operator can enable bounded
OTLP export in the same configuration. [Tracing settings](docs/TRACING.md)

The standalone executable includes the Dioxus management UI. Its authenticated HTTP API uses
the same wire types as the browser. Startup runs versioned SQLite migrations, including an
upgrade of the 0.4.0 database that retains credential IDs, scopes, audit records and workspaces.

Browser monitoring is disabled by default. To enable it, provision a same-origin `/rum/`
ingestion endpoint and configure `[telemetry.rum]` with its organization, environment and
a file containing a browser ingestion token. The browser receives this token on an
operator-authenticated request. Keep the server's OTLP authorization headers in their
separate file. Once enabled, the management UI sends what identifies a bug (error messages,
HTTP status and method, URLs, route templates, server error bodies, panic locations, views,
requests and clicks, the operator's opaque account id) and redacts only the values of
credentials, session tokens and GPS coordinates; no event is dropped for holding one.

## Client compatibility

| Client tested | Behavior |
| --- | --- |
| Claude Code 2.1.310 | Used `server/discover` and `tools/list` with protocol `2026-07-28` by default |
| Codex CLI 0.164.0 | Listed tools after enabling the experimental `mcp_2026_07_28 = true` setting under `[features]` in its configuration |
| OpenCode 1.19.4 and 1.19.5 | Sent legacy `initialize` with the default configuration and with explicit protocol settings. |
| OpenCode 2.2.7 | With `mcp.servers.<name>.protocol = "2026-07-28"` and a scoped bearer key, listed tools and called SearXNG using its real CLI. [OpenCode MCP configuration](https://opencode.ai/docs/mcp-servers/#protocol-version) |

## Operator login and client access

Register the server as a confidential Zitadel web application with the callback
`https://mcp.example.org/auth/oidc/callback` under your own origin. Mount its project ID,
client ID and secret at the paths in `[auth.oidc]`. Assign the configured operator role in
that project to the people permitted to manage access or authorize an OAuth client.

- Open `/manage` to issue or revoke API keys, review OAuth grants, manage workspaces and inspect audit events. Copy a newly issued key when it appears. Send it in `Authorization: Bearer <key>`.
- Use `/mcp` to request access to multiple backends, or `/mcp-time/` and the other backend URLs for a single scope. OAuth discovery, consent and tokens use the exact configured URL, including its trailing slash. Scoped API keys also work on these routes.
- Register each public MCP client in `[[auth.clients]]` using its client ID and exact redirect URI. The client discovers authorization metadata at `/.well-known/oauth-authorization-server` and protected-resource metadata at the URL in the endpoint’s `WWW-Authenticate` challenge. It uses the authorization-code flow with S256 PKCE. A requested `offline_access` grant can issue a refresh token.
- On consent, the operator chooses the workspace, the permitted subset of requested backend scopes and a duration. Keys and grants offer 1 day, 7 days, 90 days or no expiry. Revocation ends access early. Each owner has a default workspace. Files and memory belong to the owner and workspace, so credentials bound to that pair can share them. A workspace can be archived after its active credentials are revoked. Its stored data is retained.
- A linked backend such as `rustical` also asks the operator to connect their upstream account and choose its resources: each calendar with none, read or write for events and for tasks. The server seals the upstream app token with the key in `auth.link_key_file` and deletes it when the credential is revoked or expires. The token stays valid upstream until it is deleted there; its name, shown with the credential, finds it. Seeded keys cannot hold a linked scope.

To bring existing API keys into an OIDC deployment, set `auth.seed_owner_subject_file` to
a private file containing the owner's Zitadel `sub`. The server binds that subject to the
configured issuer. Declare a separate `[[auth.seeds]]` label, secret environment variable
and list of scopes for each credential. When starting the process or container, provide each named environment variable through your secret manager. The credentials share that user's default workspace. Seeded
keys have no expiry and can be revoked. Revocation takes effect immediately and is final: a configured seed never restores a revoked key. Give the seed a new secret to issue a new key.

For a key-only deployment, omit `[auth.oidc]`, `auth.seed_owner_subject_file` and the public
OAuth client entries. Give each seed a `user` that identifies its service owner. Keys with
the same owner use the same default workspace. The operator and OAuth routes require the
OIDC configuration.

## Build and release

```sh
just public-build
just public-test
just public-check
just public-dist LABEL
```

Configured development builds fetch crates through the HTTPS dependency proxy at
`DEPENDENCY_INDEX`. The public image and archive contain the same static Linux x86-64
server. CI exercises the eight unlinked backends in one process and checks the packaged image.
Public tagged builds publish an unsigned image and a release archive with `SHA256SUMS`.
[Build commands](ci/public/README.md) · [License](LICENSE)

# mcp-webui-logging

Browser diagnostics and opt-in monitoring (RUM) for the management UI, service `mcp-management`.
`init` installs the console logger and a panic hook that reports the panic's message and
`file:line:column`. `start` runs the shared RUM contract v3 loader (`src/rum.js`) only when the
server's settings enable it for the signed-in operator; it is off by default and no build carries
a deployment value. `report_error` sends a `ClientError` (kind, target, message, HTTP method and
status, URL, server error body, source location) through the loader, which derives the route
template and fingerprint.

When enabled, monitoring sends what identifies a bug. Only credentials, session tokens and GPS
coordinates are redacted, by value: the key, event and trace stay, and an error whose causes hold
one is re-sent redacted with `context.causes`. Replay and trace propagation stay off.

`src/rum.js` and `tests/rum.test.mjs` are the shared contract's files; the loader adds one line
for this server's key prefixes, and `src/tests.rs` pins both. `tests/rum-mcp.test.mjs` covers this
server's keys and routes. `fetch-rum-sdk.sh` fetches the SDK that `rum-sdk.toml` pins for the
public build; forge-ci's bundle pins the same bytes in `ci/internal/web-bundle.toml`.

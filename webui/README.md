# webui

The management UI: a Dioxus single-page app compiled to wasm and appended to the server binary
as a verified archive; the image ships the same binary. One crate per job, package
`mcp-webui-<dir>`. Built with plain cargo and the `wasm-bindgen` CLI (`just cargo-ui-build`); no
`dx`, no Node tooling.

Crate names follow liftfg's: `view-*` is a routed screen, `component-*` is shared. Every screen
reads the operator-authenticated JSON API; a mutation carries the session's CSRF token, and key
and workspace creation also a single-use request ID. Consent submits a native form, so the
server validates the choice and redirects to the registered client.

| Crate | Job |
|---|---|
| `app` | Entry point, `index.html`, `bootstrap.js`, `assets/management.css`, `dioxus::Router::<Route>` and the one-time key display |
| `routes` | Validates management and consent routes and query fields (`PageRoute`); guards IDs before they enter a URL |
| `provider-api` | `ApiProvider` / `use_api()` wrapping `mcp-apiclient` over `WebTransport` with RUM failure reporting |
| `logging` | Browser diagnostics and opt-in monitoring (RUM), off unless the server says so; credentials, sessions and GPS redacted |
| `component-kit` | Header, errors, paging, form fields, action forms, credential rows, linked scopes |
| `view-keys` | `/manage/keys`: API keys, creating one, the one-time display |
| `view-grants` | `/manage/grants`: OAuth grants and revocation |
| `view-workspaces` | `/manage/workspaces`: create, rename, archive |
| `view-logs` | `/manage/logs`: the audit log |
| `view-consent` | `/oauth/consent`: the decision on a pending authorization |

Monitoring never loads for key creation or consent. It skips filtered URLs, captures no
interaction text, and disables replay, resource tracing and propagation headers.
`tests/e2e` drives this production bundle in Chrome against synthetic operator data on
loopback.

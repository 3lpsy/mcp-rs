# Packaged server check

The unprivileged, gate-only check for the standalone server and its published image. It
reads the forge-ci bundle-harness request and starts the exact `bin/mcp-server` in two isolated configurations.
The first enables the eight unlinked tool backends with two synthetic seed credentials;
`rustical` needs a linked account per credential, which its own crate tests cover.

The fixture checks anonymous requests, stateless MCP discovery and all eight backend
routes. The canonical catalog is filtered by the credential's scopes. Each dedicated
route gets a real tool call. Kubernetes, Prometheus and SearXNG use loopback fixtures;
the OpenObserve call exercises its limit validator without an external TLS service.
The two workspace owners cannot see one another's files or graph entries.

Temporary state and bounded child output stay in the private work directory. The
checker shuts down the process group, removes the temporary state and reports the
eight case results through the forge-ci request. It never ships with the release.

The second enables OIDC with a loopback fixture issuer. It checks the operator API returns
a typed authorization error to an anonymous request and fetches the embedded bootstrap over
HTTP. The check also verifies the original HTML, WASM, stylesheet, JavaScript and monitoring
SDK from the executable.

# mcp-apiclient

The typed client of the MCP management and consent API, dual-target for the browser (`wasm32`) and
native callers.

- `ApiClient<T: Transport>`: builds validated requests, decodes `mcp_wire_meta::Response<T>`
  envelopes, submits form actions and polls upstream account links.
- `Transport`: carries one `ApiRequest` and returns its `ApiResponse`, and hears every failed call
  once through `report(&ApiFailure)` so browser monitoring can log redacted causes while unit tests
  can plug in an in-memory mock.
- `HttpTransport`: `reqwest` natively, browser `fetch` on `wasm32` (`HttpTransport::same_origin()`)
  preserving `SameOrigin` credentials, `Error` redirect mode, `Accept: application/json` and a
  20-second deadline.
- `ApiClientError`: captures structured `ErrorResponse` payloads and HTTP/transport/decode causes
  for monitoring, while `user_message()` returns fixed safe copy for the UI.

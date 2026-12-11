# mcp-webui-provider-api

Provides the typed [`mcp-apiclient`](../../crates/apiclient/README.md) client to the Dioxus tree via
context (`ApiProvider` and `use_api()`).

- `ApiProvider`: mount above `Router::<Route> {}` so every page and shared component shares one
  `ApiClient<WebTransport>`.
- `WebTransport`: sends same-origin browser requests through `mcp_apiclient::HttpTransport` on
  `wasm32` (and refuses requests on host builds used for unit tests), forwarding every failed call
  to `mcp_webui_logging::report_error`.

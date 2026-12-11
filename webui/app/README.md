# mcp-webui-app

The wasm entry point: `index.html`, `bootstrap.js`, `assets/management.css`, `main.rs`, `route.rs`
and `management.rs`. It mounts `ApiProvider` above `Router::<Route> {}` at `/`, validates query
fields, loads the active page's data through `use_api()`, renders the header and view, and owns
the one-time display of a newly issued key (cleared on `pagehide`). The production bundle build
(`ci/internal/web-bundle.toml`) adds the bindgen output and pinned monitoring SDK; local previews
use `just cargo-ui-build-preview`.

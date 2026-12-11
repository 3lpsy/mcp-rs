//! Management and OAuth consent single-page app mounted at `/`.

#![allow(non_snake_case)]
// Dioxus components are named like types in RSX.

mod management;
mod route;

use dioxus::prelude::*;
use mcp_webui_provider_api::{ApiProvider, use_api};
use route::Route;

fn main() {
    #[cfg(target_arch = "wasm32")]
    {
        mcp_webui_logging::init();
        dioxus::launch(App);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[component]
fn App() -> Element {
    use_effect(|| {
        if let Some(boot) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("boot"))
        {
            boot.remove();
        }
    });
    rsx! {
        ApiProvider {
            Rum {}
            Router::<Route> {}
        }
    }
}

/// Starts monitoring on every page when the server enables it; the settings answer is off by default.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[component]
fn Rum() -> Element {
    let api = use_api();
    use_future(move || {
        let client = api.client();
        async move {
            if let Ok(config) = client.rum().await {
                mcp_webui_logging::start(&config);
            }
        }
    });
    rsx! {}
}

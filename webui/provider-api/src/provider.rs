use dioxus::prelude::*;

use crate::context::ApiContext;

/// Mount above `Router::<Route> {}` so every page and control shares one typed API client.
#[component]
pub fn ApiProvider(children: Element) -> Element {
    let _ = use_context_provider(ApiContext::new);
    rsx! {
        {children}
    }
}

pub fn use_api() -> ApiContext {
    use_context::<ApiContext>()
}

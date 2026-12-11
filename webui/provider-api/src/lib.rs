//! Typed API client context for the Dioxus management and consent UI.

#![allow(non_snake_case)]
// Dioxus components are named like types in RSX.

mod context;
mod provider;
mod transport;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

pub use context::{ApiContext, WebApiClient};
pub use provider::{ApiProvider, use_api};
pub use transport::WebTransport;

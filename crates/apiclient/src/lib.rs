//! Typed client of the MCP management and consent API, for the browser and native callers.

mod client;
mod error;
mod failure;
mod http;
mod request;
mod transport;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

pub use client::{Action, ApiClient};
pub use error::ApiClientError;
pub use failure::ApiFailure;
pub use http::HttpTransport;
pub use mcp_wire as wire;
pub use mcp_wire_meta as wire_meta;
pub use request::{ApiRequest, ApiResponse, Method, is_valid_cursor, is_valid_id};
pub use transport::Transport;

//! OAuth, browser sign-in and workspace management for the configured MCP endpoints.

pub mod api;
pub mod browser;
mod config;
mod denial;
mod error;
mod forms;
pub mod http;
pub mod links;
pub mod manage;
mod oidc;
pub mod protocol;
mod state;
mod verify;
pub use config::{Config, PublicClient};
pub use error::HandlerError;
pub use state::App;

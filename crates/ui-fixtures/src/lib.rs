//! Typed `uishot` fixture bundles for the `mcp-rs` management and consent web UI.

mod data;
mod scenarios;
mod schema;

#[cfg(test)]
mod tests;

pub use scenarios::{
    AUTOMATION_WORKSPACE_ID, CLOCK_EPOCH_MS, CONSENT_REQUEST_ID, DEFAULT_WORKSPACE_ID,
    LINK_ID_CONNECTED, LINK_ID_EXPIRED, LINK_ID_PENDING, bundle, scenario, scenario_names,
};
pub use schema::{FixtureBundle, Route, SCHEMA_VERSION, Scenario, SseEvent};

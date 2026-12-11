//! Named preview scenario catalog and base read/write route builders.

use std::collections::BTreeMap;

use mcp_wire_meta::ErrorCode;
use serde_json::json;

pub use crate::data::{
    AUTOMATION_WORKSPACE_ID, CLOCK_EPOCH_MS, CONSENT_REQUEST_ID, DEFAULT_WORKSPACE_ID,
    LINK_ID_CONNECTED, LINK_ID_EXPIRED, LINK_ID_PENDING,
};
use crate::data::{
    consent_data, empty_consent_data, empty_grants_data, empty_keys_data, empty_logs_data,
    empty_workspaces_data, grants_data, grants_filtered_data, grants_page2_data, issued_key_data,
    keys_data, keys_filtered_data, keys_page2_data, link_connected_data, link_started_data,
    logs_data, logs_older_data, rum_disabled, workspaces_data,
};
use crate::schema::{FixtureBundle, Route, SCHEMA_VERSION, Scenario};

use super::states::{
    action_error_scenario, custom_default_workspace_scenario, error_scenario, expired_scenario,
    link_pending_scenario, no_default_workspace_scenario,
};

const NAMES: &[&str] = &[
    "default",
    "empty",
    "no-default-workspace",
    "custom-default-workspace",
    "link-pending",
    "expired",
    "action-error",
    "signed-out",
    "forbidden",
    "error",
];

/// Returns all available scenario names in stable order.
pub fn scenario_names() -> &'static [&'static str] {
    NAMES
}

/// Builds a single named scenario, or `None` when `name` is unknown.
pub fn scenario(name: &str) -> Option<Scenario> {
    match name {
        "default" => Some(default_scenario()),
        "empty" => Some(empty_scenario()),
        "no-default-workspace" => Some(no_default_workspace_scenario()),
        "custom-default-workspace" => Some(custom_default_workspace_scenario()),
        "link-pending" => Some(link_pending_scenario()),
        "expired" => Some(expired_scenario()),
        "action-error" => Some(action_error_scenario()),
        "signed-out" => Some(error_scenario(
            "Operator session missing or expired; management API returns 401 unauthorized",
            401,
            ErrorCode::Unauthorized,
            "Sign in to continue.",
        )),
        "forbidden" => Some(error_scenario(
            "Signed-in user lacks permission; management API returns 403 forbidden",
            403,
            ErrorCode::Forbidden,
            "You do not have access to this action.",
        )),
        "error" => Some(error_scenario(
            "Management API returns 503 service unavailable across all endpoints",
            503,
            ErrorCode::Unavailable,
            "The service is unavailable.",
        )),
        _ => None,
    }
}

/// Builds the full schema v1 fixture bundle containing every scenario.
pub fn bundle() -> FixtureBundle {
    let mut scenarios = BTreeMap::new();
    for name in NAMES {
        if let Some(entry) = scenario(name) {
            scenarios.insert((*name).to_owned(), entry);
        }
    }
    FixtureBundle {
        schema_version: SCHEMA_VERSION,
        base_path: "/".to_owned(),
        scenarios,
    }
}

pub(super) fn consent_path() -> String {
    format!("/api/manage/consent?request_id={CONSENT_REQUEST_ID}")
}

pub(super) fn populated_read_routes() -> Vec<Route> {
    vec![
        Route::get_paged("/api/manage/keys", keys_data(), Some("k-page-2".to_owned())),
        Route::get_ok("/api/manage/keys?cursor=k-page-2", keys_page2_data()),
        Route::get_ok(
            format!("/api/manage/keys?workspace_id={DEFAULT_WORKSPACE_ID}"),
            keys_filtered_data(),
        ),
        Route::get_paged(
            "/api/manage/grants",
            grants_data(),
            Some("g-page-2".to_owned()),
        ),
        Route::get_ok("/api/manage/grants?cursor=g-page-2", grants_page2_data()),
        Route::get_ok(
            format!("/api/manage/grants?workspace_id={DEFAULT_WORKSPACE_ID}"),
            grants_filtered_data(),
        ),
        Route::get_ok("/api/manage/workspaces", workspaces_data()),
        Route::get_paged("/api/manage/logs", logs_data(), Some("100".to_owned())),
        Route::get_ok("/api/manage/logs?cursor=100", logs_older_data()),
        Route::get_ok(consent_path(), consent_data()),
        Route::get_ok("/api/manage/consent", consent_data()),
        Route::get_ok("/api/manage/rum", rum_disabled()),
    ]
}

pub(super) fn build_scenario(description: &str, routes: Vec<Route>) -> Scenario {
    Scenario {
        description: description.to_owned(),
        cookies: BTreeMap::new(),
        local_storage: BTreeMap::new(),
        clock_epoch_ms: CLOCK_EPOCH_MS,
        routes,
        sse: Vec::new(),
    }
}

fn default_scenario() -> Scenario {
    let mut routes = populated_read_routes();
    routes.extend([
        Route::post_ok("/manage/keys", issued_key_data()),
        Route::post_ok("/manage/keys/key-seeded-01/revoke", json!({})),
        Route::post_ok("/manage/grants/grant-desktop-01/revoke", json!({})),
        Route::post_ok("/manage/workspaces", json!({})),
        Route::post_ok(
            format!("/manage/workspaces/{DEFAULT_WORKSPACE_ID}/rename"),
            json!({}),
        ),
        Route::post_ok(
            format!("/manage/workspaces/{AUTOMATION_WORKSPACE_ID}/archive"),
            json!({}),
        ),
        Route::post_ok(
            "/manage/links/rustical",
            link_started_data(LINK_ID_CONNECTED),
        ),
        Route::get_ok(
            format!("/api/manage/link?id={LINK_ID_CONNECTED}"),
            link_connected_data(),
        ),
    ]);
    build_scenario(
        "Signed-in operator with keys, grants, workspaces, logs, linked backend and consent",
        routes,
    )
}

fn empty_scenario() -> Scenario {
    build_scenario(
        "Signed-in operator with no keys, grants, workspaces or audit events",
        vec![
            Route::get_ok("/api/manage/keys", empty_keys_data()),
            Route::get_ok("/api/manage/grants", empty_grants_data()),
            Route::get_ok("/api/manage/workspaces", empty_workspaces_data()),
            Route::get_ok("/api/manage/logs", empty_logs_data()),
            Route::get_ok(consent_path(), empty_consent_data()),
            Route::get_ok("/api/manage/consent", empty_consent_data()),
            Route::get_ok("/api/manage/rum", rum_disabled()),
            Route::post_ok("/manage/workspaces", json!({})),
        ],
    )
}

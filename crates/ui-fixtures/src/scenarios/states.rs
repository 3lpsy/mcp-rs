//! Interactive, alternate-variant and error preview scenarios for `mcp-ui-fixtures`.

use mcp_wire_meta::ErrorCode;

use crate::data::{
    AUTOMATION_WORKSPACE_ID, DEFAULT_WORKSPACE_ID, LINK_ID_EXPIRED, LINK_ID_PENDING,
    consent_custom_default_data, consent_no_client_name_data, grants_data,
    keys_custom_default_data, keys_empty_no_default_data, link_pending_data, link_started_data,
    logs_data, rum_disabled, workspaces_data,
};
use crate::schema::{Route, Scenario};

use super::catalog::{build_scenario, consent_path, populated_read_routes};

pub(super) fn no_default_workspace_scenario() -> Scenario {
    build_scenario(
        "Signed-in operator with eligible workspaces, no default workspace and unnamed OAuth client",
        vec![
            Route::get_ok("/api/manage/keys", keys_empty_no_default_data()),
            Route::get_ok("/api/manage/grants", grants_data()),
            Route::get_ok("/api/manage/workspaces", workspaces_data()),
            Route::get_ok("/api/manage/logs", logs_data()),
            Route::get_ok(consent_path(), consent_no_client_name_data()),
            Route::get_ok("/api/manage/consent", consent_no_client_name_data()),
            Route::get_ok("/api/manage/rum", rum_disabled()),
        ],
    )
}

pub(super) fn custom_default_workspace_scenario() -> Scenario {
    build_scenario(
        "Signed-in operator whose default workspace has a custom name instead of 'Default'",
        vec![
            Route::get_ok("/api/manage/keys", keys_custom_default_data()),
            Route::get_ok("/api/manage/grants", grants_data()),
            Route::get_ok("/api/manage/workspaces", workspaces_data()),
            Route::get_ok("/api/manage/logs", logs_data()),
            Route::get_ok(consent_path(), consent_custom_default_data()),
            Route::get_ok("/api/manage/consent", consent_custom_default_data()),
            Route::get_ok("/api/manage/rum", rum_disabled()),
        ],
    )
}

pub(super) fn link_pending_scenario() -> Scenario {
    let mut routes = populated_read_routes();
    routes.extend([
        Route::post_ok("/manage/links/rustical", link_started_data(LINK_ID_PENDING)),
        Route::get_ok(
            format!("/api/manage/link?id={LINK_ID_PENDING}"),
            link_pending_data(),
        ),
    ]);
    build_scenario(
        "Populated management state where upstream account linking stays pending approval",
        routes,
    )
}

pub(super) fn expired_scenario() -> Scenario {
    let mut routes: Vec<Route> = populated_read_routes()
        .into_iter()
        .filter(|route| !route.path.starts_with("/api/manage/consent"))
        .collect();
    routes.extend([
        Route::get_error(
            consent_path(),
            410,
            ErrorCode::Conflict,
            "Consent request expired.",
        ),
        Route::get_error(
            "/api/manage/consent",
            410,
            ErrorCode::Conflict,
            "Consent request expired.",
        ),
        Route::post_ok("/manage/links/rustical", link_started_data(LINK_ID_EXPIRED)),
        Route::get_error(
            format!("/api/manage/link?id={LINK_ID_EXPIRED}"),
            410,
            ErrorCode::Conflict,
            "Upstream account link expired.",
        ),
    ]);
    build_scenario(
        "Expired consent request and upstream link polling returning 410 gone",
        routes,
    )
}

pub(super) fn action_error_scenario() -> Scenario {
    let mut routes = populated_read_routes();
    routes.extend([
        Route::post_error(
            "/manage/keys",
            422,
            ErrorCode::InvalidRequest,
            "Key name is invalid.",
        ),
        Route::post_error(
            "/manage/keys/key-seeded-01/revoke",
            409,
            ErrorCode::Conflict,
            "Key already changed.",
        ),
        Route::post_error(
            "/manage/grants/grant-desktop-01/revoke",
            409,
            ErrorCode::Conflict,
            "Grant already changed.",
        ),
        Route::post_error(
            "/manage/workspaces",
            422,
            ErrorCode::InvalidRequest,
            "Workspace name is invalid.",
        ),
        Route::post_error(
            format!("/manage/workspaces/{DEFAULT_WORKSPACE_ID}/rename"),
            409,
            ErrorCode::Conflict,
            "Workspace already changed.",
        ),
        Route::post_error(
            format!("/manage/workspaces/{AUTOMATION_WORKSPACE_ID}/archive"),
            409,
            ErrorCode::Conflict,
            "Workspace still has active credentials.",
        ),
        Route::post_error(
            "/manage/links/rustical",
            503,
            ErrorCode::Unavailable,
            "Upstream account linking is unavailable.",
        ),
    ]);
    build_scenario(
        "Populated management state where mutating form and link actions return API errors",
        routes,
    )
}

pub(super) fn error_scenario(
    description: &str,
    status: u16,
    code: ErrorCode,
    message: &str,
) -> Scenario {
    build_scenario(
        description,
        vec![
            Route::get_error("/api/manage/keys", status, code, message),
            Route::get_error("/api/manage/grants", status, code, message),
            Route::get_error("/api/manage/workspaces", status, code, message),
            Route::get_error("/api/manage/logs", status, code, message),
            Route::get_error(consent_path(), status, code, message),
            Route::get_error("/api/manage/consent", status, code, message),
            Route::get_error("/api/manage/rum", status, code, message),
        ],
    )
}

use mcp_wire::{
    ConsentData, GrantsData, IssuedKey, KeysData, LinkData, LinkStarted, LogsData, RumConfigData,
    WorkspacesData,
};
use mcp_wire_meta::{ErrorCode, ErrorResponse, Response};

use crate::{
    AUTOMATION_WORKSPACE_ID, CONSENT_REQUEST_ID, DEFAULT_WORKSPACE_ID, FixtureBundle,
    LINK_ID_CONNECTED, LINK_ID_EXPIRED, LINK_ID_PENDING, SCHEMA_VERSION, Scenario, bundle,
    scenario, scenario_names,
};

fn find_route<'a>(scenario: &'a Scenario, method: &str, path: &str) -> &'a crate::Route {
    scenario
        .routes
        .iter()
        .find(|route| route.method == method && route.path == path)
        .unwrap_or_else(|| panic!("missing route {method} {path}"))
}

#[test]
fn bundle_serializes_and_round_trips() {
    let built = bundle();
    assert_eq!(built.schema_version, SCHEMA_VERSION);
    assert_eq!(built.base_path, "/");
    assert_eq!(built.scenarios.len(), scenario_names().len());

    let encoded = serde_json::to_string(&built).expect("bundle serializes");
    let decoded: FixtureBundle = serde_json::from_str(&encoded).expect("bundle deserializes");
    assert_eq!(decoded, built);
}

#[test]
fn all_scenarios_cover_management_and_consent_routes() {
    let consent = format!("/api/manage/consent?request_id={CONSENT_REQUEST_ID}");
    let required = [
        "/api/manage/keys",
        "/api/manage/grants",
        "/api/manage/workspaces",
        "/api/manage/logs",
        consent.as_str(),
        "/api/manage/rum",
    ];
    for name in scenario_names() {
        let entry = scenario(name).unwrap_or_else(|| panic!("scenario {name} missing"));
        assert!(!entry.description.is_empty());
        assert!(entry.clock_epoch_ms > 0);
        for route in &entry.routes {
            assert!(
                route.path.starts_with('/'),
                "scenario {name} route '{}' must start with '/'",
                route.path
            );
            assert!(
                matches!(route.method.as_str(), "GET" | "POST"),
                "unexpected method {} in scenario {name}",
                route.method
            );
        }
        for path in required {
            let _ = find_route(&entry, "GET", path);
        }
    }
}

#[test]
fn default_scenario_envelopes_decode_as_wire_types() {
    let entry = scenario("default").expect("default scenario");

    let keys: Response<KeysData> =
        serde_json::from_value(find_route(&entry, "GET", "/api/manage/keys").body.clone())
            .expect("keys envelope");
    assert_eq!(keys.data.keys.len(), 3);
    assert_eq!(keys.meta.next_cursor.as_deref(), Some("k-page-2"));
    assert!(!keys.data.workspaces.is_empty());

    let keys_page2: Response<KeysData> = serde_json::from_value(
        find_route(&entry, "GET", "/api/manage/keys?cursor=k-page-2")
            .body
            .clone(),
    )
    .expect("keys page 2 envelope");
    assert_eq!(keys_page2.data.keys.len(), 2);
    assert!(keys_page2.data.keys[0].credential.label.is_empty());
    assert!(keys_page2.data.keys[0].credential.scopes.is_empty());
    assert_eq!(keys_page2.meta.next_cursor, None);

    let filtered_keys_path = format!("/api/manage/keys?workspace_id={DEFAULT_WORKSPACE_ID}");
    let filtered_keys: Response<KeysData> =
        serde_json::from_value(find_route(&entry, "GET", &filtered_keys_path).body.clone())
            .expect("filtered keys envelope");
    assert_eq!(filtered_keys.data.keys.len(), 2);

    let grants: Response<GrantsData> =
        serde_json::from_value(find_route(&entry, "GET", "/api/manage/grants").body.clone())
            .expect("grants envelope");
    assert_eq!(grants.data.grants.len(), 2);
    assert_eq!(grants.meta.next_cursor.as_deref(), Some("g-page-2"));

    let grants_page2: Response<GrantsData> = serde_json::from_value(
        find_route(&entry, "GET", "/api/manage/grants?cursor=g-page-2")
            .body
            .clone(),
    )
    .expect("grants page 2 envelope");
    assert_eq!(grants_page2.data.grants.len(), 1);
    assert!(grants_page2.data.grants[0].credential.revoked_at.is_some());

    let filtered_grants_path = format!("/api/manage/grants?workspace_id={DEFAULT_WORKSPACE_ID}");
    let filtered_grants: Response<GrantsData> = serde_json::from_value(
        find_route(&entry, "GET", &filtered_grants_path)
            .body
            .clone(),
    )
    .expect("filtered grants envelope");
    assert_eq!(filtered_grants.data.grants.len(), 1);

    let workspaces: Response<WorkspacesData> = serde_json::from_value(
        find_route(&entry, "GET", "/api/manage/workspaces")
            .body
            .clone(),
    )
    .expect("workspaces envelope");
    assert_eq!(workspaces.data.workspaces.len(), 3);

    let logs: Response<LogsData> =
        serde_json::from_value(find_route(&entry, "GET", "/api/manage/logs").body.clone())
            .expect("logs envelope");
    assert_eq!(logs.data.rows.len(), 3);
    assert_eq!(logs.meta.next_cursor.as_deref(), Some("100"));

    let older_logs: Response<LogsData> = serde_json::from_value(
        find_route(&entry, "GET", "/api/manage/logs?cursor=100")
            .body
            .clone(),
    )
    .expect("older logs envelope");
    assert_eq!(older_logs.data.rows.len(), 3);
    assert_eq!(older_logs.data.rows[2].owner, None);
    assert_eq!(older_logs.meta.next_cursor, None);

    let consent_path = format!("/api/manage/consent?request_id={CONSENT_REQUEST_ID}");
    let consent: Response<ConsentData> =
        serde_json::from_value(find_route(&entry, "GET", &consent_path).body.clone())
            .expect("consent envelope");
    assert_eq!(consent.data.token.request_id, CONSENT_REQUEST_ID);

    let rum: Response<RumConfigData> =
        serde_json::from_value(find_route(&entry, "GET", "/api/manage/rum").body.clone())
            .expect("rum envelope");
    assert!(!rum.data.enabled);

    let issued: Response<IssuedKey> =
        serde_json::from_value(find_route(&entry, "POST", "/manage/keys").body.clone())
            .expect("issued key envelope");
    assert!(!issued.data.key.is_empty());

    let started: Response<LinkStarted> = serde_json::from_value(
        find_route(&entry, "POST", "/manage/links/rustical")
            .body
            .clone(),
    )
    .expect("link started envelope");
    assert!(started.data.login_url.starts_with("https://"));
    assert_eq!(started.data.link_id, LINK_ID_CONNECTED);

    let link_path = format!("/api/manage/link?id={LINK_ID_CONNECTED}");
    let linked: Response<LinkData> =
        serde_json::from_value(find_route(&entry, "GET", &link_path).body.clone())
            .expect("linked data envelope");
    assert_eq!(linked.data.account.as_deref(), Some("alex"));
    assert_eq!(linked.data.offers.len(), 3);
}

#[test]
fn interactive_and_error_scenarios_match_contracts() {
    let no_default = scenario("no-default-workspace").expect("no-default-workspace scenario");
    let no_def_keys: Response<KeysData> = serde_json::from_value(
        find_route(&no_default, "GET", "/api/manage/keys")
            .body
            .clone(),
    )
    .expect("no-default keys envelope");
    assert!(no_def_keys.data.keys.is_empty());
    assert!(!no_def_keys.data.workspaces.iter().any(|w| w.is_default));
    let consent_path = format!("/api/manage/consent?request_id={CONSENT_REQUEST_ID}");
    let no_name_consent: Response<ConsentData> =
        serde_json::from_value(find_route(&no_default, "GET", &consent_path).body.clone())
            .expect("no-name consent envelope");
    assert_eq!(no_name_consent.data.client_name, None);

    let custom_default =
        scenario("custom-default-workspace").expect("custom-default-workspace scenario");
    let custom_keys: Response<KeysData> = serde_json::from_value(
        find_route(&custom_default, "GET", "/api/manage/keys")
            .body
            .clone(),
    )
    .expect("custom-default keys envelope");
    assert!(
        custom_keys
            .data
            .workspaces
            .iter()
            .any(|w| w.is_default && !w.name.eq_ignore_ascii_case("default"))
    );

    let pending = scenario("link-pending").expect("link-pending scenario");
    let link_path = format!("/api/manage/link?id={LINK_ID_PENDING}");
    let pending_data: Response<LinkData> =
        serde_json::from_value(find_route(&pending, "GET", &link_path).body.clone())
            .expect("pending link envelope");
    assert_eq!(pending_data.data.account, None);

    let expired = scenario("expired").expect("expired scenario");
    let consent_gone = find_route(&expired, "GET", &consent_path);
    assert_eq!(consent_gone.status, 410);
    let link_gone = find_route(
        &expired,
        "GET",
        &format!("/api/manage/link?id={LINK_ID_EXPIRED}"),
    );
    assert_eq!(link_gone.status, 410);

    let action_error = scenario("action-error").expect("action-error scenario");
    for (path, expected_status) in [
        ("/manage/keys", 422),
        ("/manage/keys/key-seeded-01/revoke", 409),
        ("/manage/grants/grant-desktop-01/revoke", 409),
        ("/manage/workspaces", 422),
        (
            &format!("/manage/workspaces/{DEFAULT_WORKSPACE_ID}/rename"),
            409,
        ),
        (
            &format!("/manage/workspaces/{AUTOMATION_WORKSPACE_ID}/archive"),
            409,
        ),
        ("/manage/links/rustical", 503),
    ] {
        let route = find_route(&action_error, "POST", path);
        assert_eq!(route.status, expected_status, "wrong status for {path}");
        let _: ErrorResponse =
            serde_json::from_value(route.body.clone()).expect("action error envelope");
    }

    let signed_out = scenario("signed-out").expect("signed-out scenario");
    let keys = find_route(&signed_out, "GET", "/api/manage/keys");
    assert_eq!(keys.status, 401);
    let err: ErrorResponse =
        serde_json::from_value(keys.body.clone()).expect("signed-out error envelope");
    assert_eq!(err.error.code, ErrorCode::Unauthorized);

    let forbidden = scenario("forbidden").expect("forbidden scenario");
    let keys = find_route(&forbidden, "GET", "/api/manage/keys");
    assert_eq!(keys.status, 403);
    let err: ErrorResponse =
        serde_json::from_value(keys.body.clone()).expect("forbidden error envelope");
    assert_eq!(err.error.code, ErrorCode::Forbidden);

    let error = scenario("error").expect("error scenario");
    let logs = find_route(&error, "GET", "/api/manage/logs");
    assert_eq!(logs.status, 503);
    let err: ErrorResponse =
        serde_json::from_value(logs.body.clone()).expect("error scenario envelope");
    assert_eq!(err.error.code, ErrorCode::Unavailable);

    assert!(scenario("nonexistent").is_none());
}

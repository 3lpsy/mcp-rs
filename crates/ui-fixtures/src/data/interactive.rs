//! Interactive, filtered, paged and linked-backend payloads for `mcp-ui-fixtures`.

use mcp_wire::{
    AuditOutcome, AuditRow, CredentialRow, GrantRow, GrantsData, IssuedKey, KeyRow, KeysData,
    LinkData, LinkOffer, LinkStarted, LogsData, ResourceLine,
};

use super::populated::{CSRF, NOW_SECS, grants_data, keys_data, scopes, token, workspaces};

/// Linked-backend flow identifier used by the connected default fixture.
pub const LINK_ID_CONNECTED: &str = "link-rustical-01";
/// Linked-backend flow identifier used by the pending approval fixture.
pub const LINK_ID_PENDING: &str = "link-rustical-pending";
/// Linked-backend flow identifier used by the expired-poll fixture.
pub const LINK_ID_EXPIRED: &str = "link-rustical-expired";

/// API keys filtered to the default workspace.
pub fn keys_filtered_data() -> KeysData {
    let mut data = keys_data();
    data.keys
        .retain(|row| row.credential.workspace_name == "Default");
    data
}

/// Second page of API keys covering unnamed fallback, empty scopes, expiry and tokenless resources.
pub fn keys_page2_data() -> KeysData {
    KeysData {
        keys: vec![
            KeyRow {
                credential: CredentialRow {
                    id: "key-unnamed-04".to_owned(),
                    label: String::new(),
                    owner: "operator".to_owned(),
                    workspace_name: "Staging".to_owned(),
                    scopes: Vec::new(),
                    resources: Vec::new(),
                    created_at: None,
                    expires_at: Some(NOW_SECS - 3_600),
                    revoked_at: None,
                },
                is_seeded: false,
            },
            KeyRow {
                credential: CredentialRow {
                    id: "key-tokenless-05".to_owned(),
                    label: "Shared calendar sync".to_owned(),
                    owner: "operator".to_owned(),
                    workspace_name: "Default".to_owned(),
                    scopes: vec!["rustical".to_owned()],
                    resources: vec![ResourceLine {
                        backend: "rustical".to_owned(),
                        account: "alex".to_owned(),
                        credential_name: None,
                        label: "Family".to_owned(),
                        access: vec![("events".to_owned(), "read".to_owned())],
                    }],
                    created_at: Some(NOW_SECS - 86_400 * 5),
                    expires_at: Some(NOW_SECS + 86_400 * 10),
                    revoked_at: None,
                },
                is_seeded: false,
            },
        ],
        scopes: scopes(),
        linked: vec!["rustical".to_owned()],
        workspaces: workspaces(),
        token: token("req-key-page-2"),
        now: NOW_SECS,
    }
}

/// OAuth grants filtered to the default workspace.
pub fn grants_filtered_data() -> GrantsData {
    let mut data = grants_data();
    data.grants
        .retain(|row| row.credential.workspace_name == "Default");
    data
}

/// Second page of OAuth grants covering a revoked grant with linked resources.
pub fn grants_page2_data() -> GrantsData {
    GrantsData {
        grants: vec![GrantRow {
            credential: CredentialRow {
                id: "grant-revoked-03".to_owned(),
                label: "Calendar assistant client".to_owned(),
                owner: "operator".to_owned(),
                workspace_name: "Default".to_owned(),
                scopes: vec!["rustical".to_owned(), "time".to_owned()],
                resources: vec![ResourceLine {
                    backend: "rustical".to_owned(),
                    account: "alex".to_owned(),
                    credential_name: Some("MCP server 9f8e7d6c".to_owned()),
                    label: "Personal".to_owned(),
                    access: vec![("events".to_owned(), "read".to_owned())],
                }],
                created_at: Some(NOW_SECS - 86_400 * 20),
                expires_at: Some(NOW_SECS + 86_400 * 10),
                revoked_at: Some(NOW_SECS - 86_400),
            },
            client_id: "calendar-oauth-client".to_owned(),
        }],
        csrf: CSRF.to_owned(),
        now: NOW_SECS,
    }
}

/// Second page of audit events returned for `cursor=100`, including rows with omitted metadata.
pub fn logs_older_data() -> LogsData {
    LogsData {
        rows: vec![
            AuditRow {
                at: NOW_SECS - 3_600,
                operation: "time.current_time".to_owned(),
                outcome: AuditOutcome::Allowed,
                owner: Some("operator".to_owned()),
                workspace: Some("Staging".to_owned()),
                credential: Some("Startup agent key".to_owned()),
            },
            AuditRow {
                at: NOW_SECS - 7_200,
                operation: "memory.create_entities".to_owned(),
                outcome: AuditOutcome::Allowed,
                owner: Some("operator".to_owned()),
                workspace: Some("Default".to_owned()),
                credential: Some("Desktop client".to_owned()),
            },
            AuditRow {
                at: NOW_SECS - 10_800,
                operation: "oauth.token_exchange".to_owned(),
                outcome: AuditOutcome::Denied,
                owner: None,
                workspace: None,
                credential: None,
            },
        ],
    }
}

/// Synthetic one-time API key returned when submitting the Create API key form.
pub fn issued_key_data() -> IssuedKey {
    IssuedKey {
        label: "CI deploy key".to_owned(),
        key: "mcp_fixture_example_key_0123456789abcdef0123456789abcdef".to_owned(),
    }
}

/// Upstream approval redirect started by `POST /manage/links/rustical`.
pub fn link_started_data(link_id: &str) -> LinkStarted {
    LinkStarted {
        link_id: link_id.to_owned(),
        login_url: format!("https://calendar.example.test/approve/{link_id}"),
    }
}

/// Completed upstream link offering calendars and task lists across read, write and n/a cells.
pub fn link_connected_data() -> LinkData {
    LinkData {
        backend: "rustical".to_owned(),
        credential_name: "MCP server 0a1b2c3d".to_owned(),
        account: Some("alex".to_owned()),
        offers: vec![
            LinkOffer {
                label: "Personal".to_owned(),
                owner: None,
                kinds: vec![
                    ("events".to_owned(), "write".to_owned()),
                    ("tasks".to_owned(), "read".to_owned()),
                ],
            },
            LinkOffer {
                label: "Shared".to_owned(),
                owner: Some("jordan".to_owned()),
                kinds: vec![("events".to_owned(), "read".to_owned())],
            },
            LinkOffer {
                label: "Inbox tasks".to_owned(),
                owner: None,
                kinds: vec![("tasks".to_owned(), "write".to_owned())],
            },
        ],
    }
}

/// Unapproved upstream link returned while waiting for operator confirmation.
pub fn link_pending_data() -> LinkData {
    LinkData {
        backend: "rustical".to_owned(),
        credential_name: "MCP server 0a1b2c3d".to_owned(),
        account: None,
        offers: Vec::new(),
    }
}

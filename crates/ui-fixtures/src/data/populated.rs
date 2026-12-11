//! Populated synthetic management and consent payloads built from `mcp-wire`.

use mcp_wire::{
    AuditOutcome, AuditRow, ConsentData, CredentialRow, FormToken, GrantRow, GrantsData, KeyRow,
    KeysData, LogsData, ResourceLine, RumConfigData, WorkspaceChoice, WorkspaceRow, WorkspacesData,
};

/// Fixed reference timestamp (2026-02-02 10:13:20 UTC) so previews never drift.
pub const CLOCK_EPOCH_MS: i64 = 1_770_027_200_000;
pub(super) const NOW_SECS: i64 = CLOCK_EPOCH_MS / 1_000;

/// Pending OAuth consent request identifier included in the consent fixture route.
pub const CONSENT_REQUEST_ID: &str = "req-consent-01";
/// Default workspace identifier used by workspace-filtered routes and actions.
pub const DEFAULT_WORKSPACE_ID: &str = "0123456789abcdef0123456789abcdef";
/// Non-default workspace with active credentials that cannot yet be archived.
pub(super) const STAGING_WORKSPACE_ID: &str = "11223344556677881122334455667788";
/// Archivable non-default workspace identifier with zero active credentials.
pub const AUTOMATION_WORKSPACE_ID: &str = "fedcba9876543210fedcba9876543210";

pub(super) const CSRF: &str = "fixture-csrf-token";

pub(super) fn token(request_id: &str) -> FormToken {
    FormToken {
        csrf: CSRF.to_owned(),
        request_id: request_id.to_owned(),
    }
}

pub(super) fn workspaces() -> Vec<WorkspaceChoice> {
    vec![
        WorkspaceChoice {
            id: DEFAULT_WORKSPACE_ID.to_owned(),
            name: "Default".to_owned(),
            is_default: true,
        },
        WorkspaceChoice {
            id: STAGING_WORKSPACE_ID.to_owned(),
            name: "Staging".to_owned(),
            is_default: false,
        },
        WorkspaceChoice {
            id: AUTOMATION_WORKSPACE_ID.to_owned(),
            name: "Automation".to_owned(),
            is_default: false,
        },
    ]
}

pub(super) fn scopes() -> Vec<String> {
    vec![
        "filesystem".to_owned(),
        "memory".to_owned(),
        "rustical".to_owned(),
        "time".to_owned(),
    ]
}

pub fn keys_data() -> KeysData {
    KeysData {
        keys: vec![
            KeyRow {
                credential: CredentialRow {
                    id: "key-seeded-01".to_owned(),
                    label: "Startup agent key".to_owned(),
                    owner: "operator".to_owned(),
                    workspace_name: "Default".to_owned(),
                    scopes: vec![
                        "filesystem".to_owned(),
                        "memory".to_owned(),
                        "time".to_owned(),
                    ],
                    resources: Vec::new(),
                    created_at: Some(NOW_SECS - 86_400 * 30),
                    expires_at: None,
                    revoked_at: None,
                },
                is_seeded: true,
            },
            KeyRow {
                credential: CredentialRow {
                    id: "key-calendar-02".to_owned(),
                    label: "Calendar assistant".to_owned(),
                    owner: "operator".to_owned(),
                    workspace_name: "Default".to_owned(),
                    scopes: vec!["rustical".to_owned(), "time".to_owned()],
                    resources: vec![
                        ResourceLine {
                            backend: "rustical".to_owned(),
                            account: "alex".to_owned(),
                            credential_name: Some("MCP server 0a1b2c3d".to_owned()),
                            label: "Personal".to_owned(),
                            access: vec![
                                ("events".to_owned(), "write".to_owned()),
                                ("tasks".to_owned(), "read".to_owned()),
                            ],
                        },
                        ResourceLine {
                            backend: "rustical".to_owned(),
                            account: "alex".to_owned(),
                            credential_name: Some("MCP server 0a1b2c3d".to_owned()),
                            label: "Shared".to_owned(),
                            access: vec![("events".to_owned(), "read".to_owned())],
                        },
                    ],
                    created_at: Some(NOW_SECS - 86_400 * 4),
                    expires_at: Some(NOW_SECS + 86_400 * 3),
                    revoked_at: None,
                },
                is_seeded: false,
            },
            KeyRow {
                credential: CredentialRow {
                    id: "key-revoked-03".to_owned(),
                    label: "Old laptop CLI".to_owned(),
                    owner: "operator".to_owned(),
                    workspace_name: "Automation".to_owned(),
                    scopes: vec!["time".to_owned()],
                    resources: Vec::new(),
                    created_at: Some(NOW_SECS - 86_400 * 14),
                    expires_at: Some(NOW_SECS + 86_400 * 76),
                    revoked_at: Some(NOW_SECS - 3_600 * 6),
                },
                is_seeded: false,
            },
        ],
        scopes: scopes(),
        linked: vec!["rustical".to_owned()],
        workspaces: workspaces(),
        token: token("req-key-01"),
        now: NOW_SECS,
    }
}

pub fn grants_data() -> GrantsData {
    GrantsData {
        grants: vec![
            GrantRow {
                credential: CredentialRow {
                    id: "grant-desktop-01".to_owned(),
                    label: "Desktop client".to_owned(),
                    owner: "operator".to_owned(),
                    workspace_name: "Default".to_owned(),
                    scopes: vec!["memory".to_owned(), "time".to_owned()],
                    resources: Vec::new(),
                    created_at: Some(NOW_SECS - 86_400 * 2),
                    expires_at: Some(NOW_SECS + 86_400 * 5),
                    revoked_at: None,
                },
                client_id: "desktop-mcp-client".to_owned(),
            },
            GrantRow {
                credential: CredentialRow {
                    id: "grant-expired-02".to_owned(),
                    label: "Temporary inspector".to_owned(),
                    owner: "operator".to_owned(),
                    workspace_name: "Automation".to_owned(),
                    scopes: vec!["time".to_owned()],
                    resources: Vec::new(),
                    created_at: Some(NOW_SECS - 86_400 * 9),
                    expires_at: Some(NOW_SECS - 86_400 * 2),
                    revoked_at: None,
                },
                client_id: "inspector-cli".to_owned(),
            },
        ],
        csrf: CSRF.to_owned(),
        now: NOW_SECS,
    }
}

pub fn workspaces_data() -> WorkspacesData {
    let choices = workspaces();
    WorkspacesData {
        workspaces: vec![
            WorkspaceRow {
                choice: choices[0].clone(),
                owner: "operator".to_owned(),
                active_keys: 2,
                active_grants: 1,
            },
            WorkspaceRow {
                choice: choices[1].clone(),
                owner: "operator".to_owned(),
                active_keys: 1,
                active_grants: 0,
            },
            WorkspaceRow {
                choice: choices[2].clone(),
                owner: "operator".to_owned(),
                active_keys: 0,
                active_grants: 0,
            },
        ],
        token: token("req-workspace-01"),
    }
}

pub fn logs_data() -> LogsData {
    LogsData {
        rows: vec![
            AuditRow {
                at: NOW_SECS - 120,
                operation: "memory.search_nodes".to_owned(),
                outcome: AuditOutcome::Allowed,
                owner: Some("operator".to_owned()),
                workspace: Some("Default".to_owned()),
                credential: Some("Desktop client".to_owned()),
            },
            AuditRow {
                at: NOW_SECS - 480,
                operation: "filesystem.write_file".to_owned(),
                outcome: AuditOutcome::Denied,
                owner: Some("operator".to_owned()),
                workspace: Some("Default".to_owned()),
                credential: Some("Calendar assistant".to_owned()),
            },
            AuditRow {
                at: NOW_SECS - 1_500,
                operation: "rustical.list_events".to_owned(),
                outcome: AuditOutcome::Error,
                owner: Some("operator".to_owned()),
                workspace: Some("Default".to_owned()),
                credential: Some("Calendar assistant".to_owned()),
            },
        ],
    }
}

pub fn consent_data() -> ConsentData {
    ConsentData {
        client_id: "example-mcp-client".to_owned(),
        client_name: Some("Example MCP client".to_owned()),
        scopes: vec![
            "memory".to_owned(),
            "rustical".to_owned(),
            "time".to_owned(),
        ],
        linked: vec!["rustical".to_owned()],
        workspaces: workspaces(),
        token: token(CONSENT_REQUEST_ID),
    }
}

pub fn rum_disabled() -> RumConfigData {
    RumConfigData::default()
}

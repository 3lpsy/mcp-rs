//! Alternate workspace and consent payloads exercising default-label and client-name branches.

use mcp_wire::{ConsentData, KeysData, WorkspaceChoice};

use super::populated::{
    AUTOMATION_WORKSPACE_ID, CONSENT_REQUEST_ID, DEFAULT_WORKSPACE_ID, NOW_SECS,
    STAGING_WORKSPACE_ID, consent_data, keys_data, scopes, token,
};

fn no_default_workspaces() -> Vec<WorkspaceChoice> {
    vec![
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

fn custom_default_workspaces() -> Vec<WorkspaceChoice> {
    vec![
        WorkspaceChoice {
            id: DEFAULT_WORKSPACE_ID.to_owned(),
            name: "Personal".to_owned(),
            is_default: true,
        },
        WorkspaceChoice {
            id: AUTOMATION_WORKSPACE_ID.to_owned(),
            name: "Automation".to_owned(),
            is_default: false,
        },
    ]
}

/// Eligible keys page with zero existing keys and no default workspace selected.
pub fn keys_empty_no_default_data() -> KeysData {
    KeysData {
        keys: Vec::new(),
        scopes: scopes(),
        linked: vec!["rustical".to_owned()],
        workspaces: no_default_workspaces(),
        token: token("req-key-no-default"),
        now: NOW_SECS,
    }
}

/// Consent request with no display name (falls back to `client_id`) and no default workspace.
pub fn consent_no_client_name_data() -> ConsentData {
    ConsentData {
        client_id: "cli-headless-client".to_owned(),
        client_name: None,
        scopes: vec![
            "memory".to_owned(),
            "rustical".to_owned(),
            "time".to_owned(),
        ],
        linked: vec!["rustical".to_owned()],
        workspaces: no_default_workspaces(),
        token: token(CONSENT_REQUEST_ID),
    }
}

/// Keys page whose default workspace uses a custom name so `AccessFields` appends ` (default)`.
pub fn keys_custom_default_data() -> KeysData {
    let mut data = keys_data();
    data.workspaces = custom_default_workspaces();
    data
}

/// Consent request whose default workspace uses a custom name so `AccessFields` appends ` (default)`.
pub fn consent_custom_default_data() -> ConsentData {
    let mut data = consent_data();
    data.workspaces = custom_default_workspaces();
    data
}

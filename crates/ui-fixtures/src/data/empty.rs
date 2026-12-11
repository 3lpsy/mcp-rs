//! Empty-state management and consent payloads for the `empty` preview scenario.

use mcp_wire::{ConsentData, GrantsData, KeysData, LogsData, WorkspacesData};

use super::populated::{CONSENT_REQUEST_ID, CSRF, NOW_SECS, token};

pub fn empty_keys_data() -> KeysData {
    KeysData {
        keys: Vec::new(),
        scopes: Vec::new(),
        linked: Vec::new(),
        workspaces: Vec::new(),
        token: token("req-key-empty"),
        now: NOW_SECS,
    }
}

pub fn empty_grants_data() -> GrantsData {
    GrantsData {
        grants: Vec::new(),
        csrf: CSRF.to_owned(),
        now: NOW_SECS,
    }
}

pub fn empty_workspaces_data() -> WorkspacesData {
    WorkspacesData {
        workspaces: Vec::new(),
        token: token("req-workspace-empty"),
    }
}

pub fn empty_logs_data() -> LogsData {
    LogsData { rows: Vec::new() }
}

pub fn empty_consent_data() -> ConsentData {
    ConsentData {
        client_id: "example-mcp-client".to_owned(),
        client_name: Some("Example MCP client".to_owned()),
        scopes: Vec::new(),
        linked: Vec::new(),
        workspaces: Vec::new(),
        token: token(CONSENT_REQUEST_ID),
    }
}

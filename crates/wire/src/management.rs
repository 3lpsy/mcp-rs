use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormToken {
    pub csrf: String,
    pub request_id: String,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceChoice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceRow {
    pub choice: WorkspaceChoice,
    pub owner: String,
    pub active_keys: usize,
    pub active_grants: usize,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialRow {
    pub id: String,
    pub label: String,
    pub owner: String,
    pub workspace_name: String,
    pub scopes: Vec<String>,
    /// Resources chosen for linked backends.
    #[serde(default)]
    pub resources: Vec<ResourceLine>,
    pub created_at: Option<i64>,
    pub expires_at: Option<i64>,
    pub revoked_at: Option<i64>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyRow {
    pub credential: CredentialRow,
    pub is_seeded: bool,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantRow {
    pub credential: CredentialRow,
    pub client_id: String,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditOutcome {
    Allowed,
    Denied,
    Error,
}

/// Fields contain display metadata only. Audit argument and response bodies have no representation.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRow {
    pub at: i64,
    pub operation: String,
    pub outcome: AuditOutcome,
    pub owner: Option<String>,
    pub workspace: Option<String>,
    pub credential: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeysData {
    pub keys: Vec<KeyRow>,
    pub scopes: Vec<String>,
    /// Scopes whose backend links an upstream account and needs resources chosen.
    #[serde(default)]
    pub linked: Vec<String>,
    pub workspaces: Vec<WorkspaceChoice>,
    pub token: FormToken,
    pub now: i64,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantsData {
    pub grants: Vec<GrantRow>,
    pub csrf: String,
    pub now: i64,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspacesData {
    pub workspaces: Vec<WorkspaceRow>,
    pub token: FormToken,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogsData {
    pub rows: Vec<AuditRow>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentData {
    pub client_id: String,
    pub client_name: Option<String>,
    pub scopes: Vec<String>,
    #[serde(default)]
    pub linked: Vec<String>,
    pub workspaces: Vec<WorkspaceChoice>,
    pub token: FormToken,
}

#[derive(PartialEq, Eq, Serialize, Deserialize)]
pub struct IssuedKey {
    pub label: String,
    pub key: String,
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RumConfigData {
    pub enabled: bool,
    pub organization_identifier: Option<String>,
    pub client_token: Option<String>,
    pub env: Option<String>,
    /// The signed-in operator's opaque account id; monitoring collects nothing until one is named.
    #[serde(default)]
    pub user_id: Option<String>,
}

/// One granted resource: its label, owner when shared, and access per kind.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceLine {
    pub backend: String,
    pub account: String,
    /// The upstream credential's name, which stays listed upstream until deleted there.
    #[serde(default)]
    pub credential_name: Option<String>,
    pub label: String,
    pub access: Vec<(String, String)>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkStarted {
    pub link_id: String,
    pub login_url: String,
}

/// A resource the linked account offers, with the most access per kind.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkOffer {
    pub label: String,
    pub owner: Option<String>,
    pub kinds: Vec<(String, String)>,
}

/// A link's progress; `offers` is filled once the user approved it upstream.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkData {
    pub backend: String,
    /// The name the upstream credential will carry.
    #[serde(default)]
    pub credential_name: String,
    pub account: Option<String>,
    pub offers: Vec<LinkOffer>,
}

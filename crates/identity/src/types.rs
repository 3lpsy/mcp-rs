use crate::{IdentityError, error::ensure};
use mcp_grants::{Grant, Scope};
use std::collections::{BTreeMap, BTreeSet};

pub const BACKENDS: [&str; 9] = [
    "filesystem",
    "memory",
    "k8s",
    "litellm",
    "openobserve",
    "prometheus",
    "rustical",
    "searxng",
    "time",
];
pub fn validate_scopes(scopes: &[String]) -> Result<BTreeSet<String>, IdentityError> {
    ensure(
        !scopes.is_empty()
            && scopes.len() <= BACKENDS.len()
            && scopes.iter().all(|s| BACKENDS.contains(&s.as_str())),
        "Invalid backend scope",
    )?;
    Ok(scopes.iter().cloned().collect())
}
#[derive(Clone, Debug)]
pub struct Principal {
    pub is_api_key: bool,
    pub resource: Option<String>,
    pub user_id: String,
    pub workspace_id: String,
    pub credential_id: String,
    pub scopes: BTreeSet<String>,
    /// Resource scopes by backend; a backend that needs one and has none grants nothing.
    pub grants: BTreeMap<String, Grant>,
}
impl Principal {
    pub fn is_accepted_for(&self, resource: Option<&str>, bearer_header: bool) -> bool {
        self.is_api_key
            || (bearer_header && resource.is_some() && self.resource.as_deref() == resource)
    }

    pub fn is_allowed(&self, scope: &str) -> bool {
        self.scopes.contains(scope)
    }
}
pub struct Credential {
    pub owner: String,
    pub id: String,
    pub label: String,
    pub workspace_id: String,
    pub workspace_name: String,
    pub scopes: Vec<String>,
    pub resources: Vec<(String, Scope)>,
    pub created_at: i64,
    pub expires_at: Option<i64>,
    pub revoked_at: Option<i64>,
    pub is_seeded: bool,
    pub client_id: Option<String>,
}
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub active_keys: usize,
    pub active_grants: usize,
}

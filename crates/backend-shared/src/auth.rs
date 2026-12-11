use crate::McpError;
use mcp_grants::Grant;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone)]
pub struct TenantCtx {
    user: Arc<str>,
    workspace: Arc<str>,
    scopes: Arc<BTreeSet<String>>,
    grants: Arc<BTreeMap<String, Grant>>,
    pub litellm_keys: Arc<HashSet<String>>,
}

impl TenantCtx {
    pub fn new(
        user: &str,
        workspace: &str,
        scopes: BTreeSet<String>,
        litellm_keys: HashSet<String>,
    ) -> Result<Self, McpError> {
        let valid = |id: &str| {
            id.len() == 32
                && id
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        if !valid(user) || !valid(workspace) {
            return Err(McpError::Unauthorized);
        }
        Ok(Self {
            user: user.into(),
            workspace: workspace.into(),
            scopes: Arc::new(scopes),
            grants: Arc::default(),
            litellm_keys: Arc::new(litellm_keys),
        })
    }
    /// Attaches the credential's resource scopes; a backend without one gets nothing.
    pub fn with_grants(mut self, grants: BTreeMap<String, Grant>) -> Self {
        self.grants = Arc::new(grants);
        self
    }
    pub fn directory(&self, root: &Path, backend: &str) -> PathBuf {
        root.join(self.user.as_ref())
            .join(self.workspace.as_ref())
            .join(backend)
    }
    pub fn lock_id(&self) -> String {
        format!("{}/{}", self.user, self.workspace)
    }
    pub fn is_allowed(&self, scope: &str) -> bool {
        self.scopes.contains(scope)
    }
    /// The resource scope for `backend`, only when the credential also holds that backend.
    pub fn grant(&self, backend: &str) -> Option<&Grant> {
        self.grants
            .get(backend)
            .filter(|_| self.is_allowed(backend))
    }
}

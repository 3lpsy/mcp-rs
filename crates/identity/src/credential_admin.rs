use crate::{
    AuditOutcome, Credential, CredentialCursor, Store, credentials::split_scopes,
    identifiers::is_valid_id, unix_time, workspaces::visible,
};
use crate::{IdentityError, error::ensure};
use mcp_orm::{CredentialKind, credential as c};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter, Set};

fn parse_kind(s: &str) -> Result<CredentialKind, IdentityError> {
    match s {
        "key" => Ok(CredentialKind::Key),
        "grant" => Ok(CredentialKind::Grant),
        _ => Err(IdentityError::Invalid("Invalid credential kind")),
    }
}
impl From<mcp_queries::CredentialRow> for Credential {
    fn from(c: mcp_queries::CredentialRow) -> Self {
        Self {
            id: c.id,
            owner: c.owner_label.unwrap_or(c.owner),
            label: c.label,
            workspace_id: c.workspace,
            workspace_name: c.workspace_name,
            scopes: split_scopes(c.scopes).into_iter().collect(),
            resources: Vec::new(),
            created_at: c.created,
            expires_at: c.expires,
            revoked_at: c.revoked,
            is_seeded: c.seeded,
            client_id: c.client,
        }
    }
}
impl Store {
    pub async fn revoke(&self, owner: &str, id: &str, kind: &str) -> Result<(), IdentityError> {
        self.revoke_checked(owner, Some(owner), id, parse_kind(kind)?)
            .await
    }
    /// Management has already checked the project operator's role.
    pub async fn operator_revoke(
        &self,
        operator: &str,
        id: &str,
        kind: &str,
    ) -> Result<(), IdentityError> {
        self.revoke_checked(operator, None, id, parse_kind(kind)?)
            .await
    }
    async fn revoke_checked(
        &self,
        actor: &str,
        owner: Option<&str>,
        id: &str,
        kind: CredentialKind,
    ) -> Result<(), IdentityError> {
        let tx = self.begin_write().await?;
        let mut q = c::Entity::find_by_id(id).filter(c::Column::Kind.eq(kind));
        if let Some(owner) = owner {
            q = q.filter(c::Column::Owner.eq(owner));
        }
        let credential = q
            .one(&tx)
            .await?
            .ok_or(IdentityError::Invalid("Credential unavailable"))?;
        if credential.revoked.is_none() {
            let workspace = credential.workspace.clone();
            let mut changes = credential.into_active_model();
            changes.revoked = Set(Some(unix_time()));
            changes.update(&tx).await?;
            crate::scopes::forget(&tx, id).await?;
            let op = match kind {
                CredentialKind::Key => "key/revoke",
                CredentialKind::Grant => "grant/revoke",
            };
            crate::audit::record(
                &tx,
                actor,
                Some(&workspace),
                Some(id),
                op,
                AuditOutcome::Allowed,
            )
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
    pub async fn credentials(
        &self,
        owner: &str,
        kind: &str,
        workspace: Option<&str>,
    ) -> Result<Vec<Credential>, IdentityError> {
        if let Some(ws) = workspace {
            visible(&self.0, owner, ws).await?;
        }
        self.list(Some(owner), kind, workspace, None, None).await
    }
    pub async fn operator_credentials(
        &self,
        kind: &str,
        workspace: Option<&str>,
    ) -> Result<Vec<Credential>, IdentityError> {
        self.list(None, kind, workspace, None, None).await
    }
    pub async fn operator_credentials_page(
        &self,
        kind: &str,
        workspace: Option<&str>,
        after: Option<&CredentialCursor>,
        limit: usize,
    ) -> Result<Vec<Credential>, IdentityError> {
        ensure(
            (1..=100).contains(&limit) && after.is_none_or(|cursor| is_valid_id(&cursor.id)),
            "Invalid credential page",
        )?;
        self.list(None, kind, workspace, after, Some(limit as u64 + 1))
            .await
    }
    async fn list(
        &self,
        owner: Option<&str>,
        kind: &str,
        ws: Option<&str>,
        after: Option<&CredentialCursor>,
        limit: Option<u64>,
    ) -> Result<Vec<Credential>, IdentityError> {
        let mut rows: Vec<Credential> =
            mcp_queries::credential_page(&self.0, owner, parse_kind(kind)?, ws, after, limit)
                .await?
                .into_iter()
                .map(Credential::from)
                .collect();
        let ids = rows.iter().map(|c| c.id.clone()).collect();
        let mut scopes = crate::scopes::summaries(&self.0, ids).await?;
        for row in &mut rows {
            row.resources = scopes.remove(&row.id).unwrap_or_default();
        }
        Ok(rows)
    }
}

use crate::IdentityError;
use crate::{AuditOutcome, Store, secret_hash, unix_time};
use mcp_orm::{CredentialKind, TokenKind, credential as c, token as t};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter, Set};

impl Store {
    pub async fn revoke_token(&self, raw: &str, client: &str) -> Result<(), IdentityError> {
        if raw.len() > 512 {
            return Err(IdentityError::Invalid("Invalid token"));
        }
        let tx = self.begin_write().await?;
        if let Some(token) = t::Entity::find_by_id(secret_hash(raw))
            .filter(t::Column::Kind.is_in([TokenKind::Access, TokenKind::Refresh]))
            .one(&tx)
            .await?
            && let Some(grant) = c::Entity::find_by_id(token.credential)
                .filter(c::Column::Kind.eq(CredentialKind::Grant))
                .filter(c::Column::Client.eq(client))
                .filter(c::Column::Revoked.is_null())
                .one(&tx)
                .await?
        {
            let (id, owner, workspace) = (
                grant.id.clone(),
                grant.owner.clone(),
                grant.workspace.clone(),
            );
            let mut revoked = grant.into_active_model();
            revoked.revoked = Set(Some(unix_time()));
            revoked.update(&tx).await?;
            crate::scopes::forget(&tx, &id).await?;
            let op = "grant/client-revoke";
            crate::audit::record(
                &tx,
                &owner,
                Some(&workspace),
                Some(&id),
                op,
                AuditOutcome::Allowed,
            )
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

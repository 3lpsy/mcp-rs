use crate::{
    AuditOutcome, Store, Workspace,
    identifiers::{is_valid_id, label},
    opaque_id,
    store::take_form,
    unix_time,
};
use crate::{IdentityError, error::ensure};
use mcp_orm::{CredentialKind, credential, workspace as w};
use sea_orm::{
    ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, QuerySelect, SelectExt, Set,
    sea_query::Expr,
};
use std::collections::HashMap;

pub(crate) async fn ensure_default(
    db: &impl ConnectionTrait,
    owner: &str,
) -> Result<String, IdentityError> {
    ensure(is_valid_id(owner), "Invalid user ID")?;
    if let Some(id) = w::Entity::find()
        .filter(w::Column::Owner.eq(owner))
        .filter(w::Column::IsDefault.eq(true))
        .select_only()
        .column(w::Column::Id)
        .into_tuple::<String>()
        .one(db)
        .await?
    {
        return Ok(id);
    }
    insert(db, owner, "Default", true).await
}
async fn insert(
    db: &impl ConnectionTrait,
    owner: &str,
    name: &str,
    is_default: bool,
) -> Result<String, IdentityError> {
    let id = opaque_id()?;
    w::Entity::insert(w::ActiveModel {
        id: Set(id.clone()),
        owner: Set(owner.into()),
        name: Set(name.into()),
        is_default: Set(is_default),
        archived: Set(false),
    })
    .exec(db)
    .await?;
    Ok(id)
}
pub(crate) async fn visible(
    db: &impl ConnectionTrait,
    owner: &str,
    id: &str,
) -> Result<(), IdentityError> {
    ensure(
        mcp_queries::visible_workspace(db, owner, id).await?,
        "Workspace unavailable",
    )?;
    Ok(())
}
impl Store {
    pub async fn workspaces(&self, owner: &str) -> Result<Vec<Workspace>, IdentityError> {
        let tx = self.begin_write().await?;
        ensure_default(&tx, owner).await?;
        let workspaces = w::Entity::find()
            .filter(w::Column::Owner.eq(owner))
            .filter(w::Column::Archived.eq(false))
            .all(&tx)
            .await?;
        let counts = mcp_queries::active_workspace_counts(&tx, owner, unix_time()).await?;
        tx.commit().await?;
        let mut groups = HashMap::<String, (usize, usize)>::new();
        for (id, kind, count) in counts {
            let counts = groups.entry(id).or_default();
            match kind {
                CredentialKind::Key => counts.0 = usize::try_from(count)?,
                CredentialKind::Grant => counts.1 = usize::try_from(count)?,
            };
        }
        let mut rows = workspaces
            .into_iter()
            .map(|w| {
                let (active_keys, active_grants) = groups.remove(&w.id).unwrap_or_default();
                Workspace {
                    id: w.id,
                    name: w.name,
                    is_default: w.is_default,
                    active_keys,
                    active_grants,
                }
            })
            .collect::<Vec<_>>();
        // SQLite NOCASE orders ASCII letters case-insensitively.
        rows.sort_by_cached_key(|w| (!w.is_default, w.name.to_ascii_lowercase()));
        Ok(rows)
    }
    pub async fn create_workspace(
        &self,
        owner: &str,
        name: &str,
        request: &str,
    ) -> Result<String, IdentityError> {
        let name = label(name)?;
        let tx = self.begin_write().await?;
        take_form(&tx, owner, "workspace", request).await?;
        ensure_default(&tx, owner).await?;
        let id = insert(&tx, owner, name, false).await?;
        crate::audit::record(
            &tx,
            owner,
            Some(&id),
            None,
            "workspace/create",
            AuditOutcome::Allowed,
        )
        .await?;
        tx.commit().await?;
        Ok(id)
    }
    pub async fn rename_workspace(
        &self,
        owner: &str,
        id: &str,
        name: &str,
    ) -> Result<(), IdentityError> {
        let name = label(name)?;
        let tx = self.begin_write().await?;
        let result = w::Entity::update_many()
            .col_expr(w::Column::Name, Expr::value(name))
            .filter(w::Column::Id.eq(id))
            .filter(w::Column::Owner.eq(owner))
            .filter(w::Column::Archived.eq(false))
            .exec(&tx)
            .await?;
        ensure(result.rows_affected == 1, "Workspace unavailable")?;
        crate::audit::record(
            &tx,
            owner,
            Some(id),
            None,
            "workspace/rename",
            AuditOutcome::Allowed,
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
    pub async fn archive_workspace(&self, owner: &str, id: &str) -> Result<(), IdentityError> {
        let tx = self.begin_write().await?;
        let active = mcp_queries::active_credentials(owner, unix_time())
            .filter(credential::Column::Workspace.eq(id))
            .exists(&tx)
            .await?;
        ensure(!active, "Workspace has active credentials")?;
        let result = w::Entity::update_many()
            .col_expr(w::Column::Archived, Expr::value(true))
            .filter(w::Column::Id.eq(id))
            .filter(w::Column::Owner.eq(owner))
            .filter(w::Column::IsDefault.eq(false))
            .filter(w::Column::Archived.eq(false))
            .exec(&tx)
            .await?;
        ensure(
            result.rows_affected == 1,
            "Workspace is default or unavailable",
        )?;
        crate::audit::record(
            &tx,
            owner,
            Some(id),
            None,
            "workspace/archive",
            AuditOutcome::Allowed,
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

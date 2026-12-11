use crate::{
    IdentityError,
    error::ensure,
    identifiers::{is_valid_id, label, token},
    secret_hash, unix_time,
};
use mcp_orm::{form_request as f, owner};
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, DatabaseTransaction, EntityTrait,
    QueryFilter, Set, sea_query::OnConflict,
};
use std::path::Path;

#[derive(Clone)]
pub struct Store(
    pub(crate) DatabaseConnection,
    pub(crate) Option<std::sync::Arc<crate::Sealer>>,
    pub(crate) std::sync::Arc<crate::audit::Denials>,
);
impl Store {
    pub async fn open(path: &Path) -> Result<Self, IdentityError> {
        Ok(Self(
            mcp_migrations::connect(path).await?,
            None,
            Default::default(),
        ))
    }
    /// Enables linked backends; without a sealer no resource scope can be stored or used.
    pub fn with_sealer(self, sealer: crate::Sealer) -> Self {
        Self(self.0, Some(std::sync::Arc::new(sealer)), self.2)
    }
    pub(crate) fn sealer(&self) -> Option<&crate::Sealer> {
        self.1.as_deref()
    }
    pub(crate) async fn begin_write(&self) -> Result<DatabaseTransaction, IdentityError> {
        Ok(mcp_orm::begin_write(&self.0).await?)
    }
    pub async fn remember_user(&self, owner_id: &str, name: &str) -> Result<(), IdentityError> {
        ensure(is_valid_id(owner_id), "Invalid user ID")?;
        owner::Entity::insert(owner::ActiveModel {
            id: Set(owner_id.into()),
            label: Set(label(name)?.into()),
        })
        .on_conflict(
            OnConflict::column(owner::Column::Id)
                .update_column(owner::Column::Label)
                .to_owned(),
        )
        .exec_without_returning(&self.0)
        .await?;
        Ok(())
    }
    pub async fn form_token(&self, owner: &str, purpose: &str) -> Result<String, IdentityError> {
        let (value, digest) = token("")?;
        let tx = self.begin_write().await?;
        let now = unix_time();
        f::Entity::delete_many()
            .filter(f::Column::Expires.lte(now))
            .exec(&tx)
            .await?;
        crate::scopes::prune(&tx, now).await?;
        f::Entity::insert(f::ActiveModel {
            digest: Set(digest),
            owner: Set(owner.into()),
            purpose: Set(purpose.into()),
            expires: Set(now + 600),
        })
        .exec(&tx)
        .await?;
        tx.commit().await?;
        Ok(value)
    }
}
pub(crate) async fn take_form(
    db: &impl ConnectionTrait,
    owner: &str,
    purpose: &str,
    request: &str,
) -> Result<(), IdentityError> {
    let deleted = f::Entity::delete_by_id(secret_hash(request))
        .filter(f::Column::Owner.eq(owner))
        .filter(f::Column::Purpose.eq(purpose))
        .filter(f::Column::Expires.gt(unix_time()))
        .exec(db)
        .await?;
    ensure(deleted.rows_affected == 1, "Expired or used form")?;
    Ok(())
}

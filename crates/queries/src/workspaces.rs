use mcp_orm::{CredentialKind, credential as c, workspace as w};
use sea_orm::sea_query::ExprTrait;
use sea_orm::{
    ColumnTrait, ConnectionTrait, DbErr, EntityTrait, QueryFilter, QuerySelect, Select, SelectExt,
};

pub async fn visible_workspace(
    db: &impl ConnectionTrait,
    owner: &str,
    id: &str,
) -> Result<bool, DbErr> {
    w::Entity::find_by_id(id)
        .filter(w::Column::Owner.eq(owner))
        .filter(w::Column::Archived.eq(false))
        .exists(db)
        .await
}
pub fn active_credentials(owner: &str, now: i64) -> Select<c::Entity> {
    c::Entity::find()
        .filter(c::Column::Owner.eq(owner))
        .filter(c::Column::Revoked.is_null())
        .filter(c::Column::Expires.is_null().or(c::Column::Expires.gt(now)))
}
pub async fn active_workspace_counts(
    db: &impl ConnectionTrait,
    owner: &str,
    now: i64,
) -> Result<Vec<(String, CredentialKind, i64)>, DbErr> {
    active_credentials(owner, now)
        .select_only()
        .columns([c::Column::Workspace, c::Column::Kind])
        .column_as(c::Column::Id.count(), "count")
        .group_by(c::Column::Workspace)
        .group_by(c::Column::Kind)
        .into_tuple()
        .all(db)
        .await
}

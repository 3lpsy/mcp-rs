use mcp_orm::{CredentialKind, credential as c, owner, token as t, workspace as w};
use sea_orm::sea_query::ExprTrait;
use sea_orm::{
    ColumnTrait, Condition, ConnectionTrait, DbErr, EntityTrait, FromQueryResult, JoinType,
    QueryFilter, QueryOrder, QuerySelect, RelationTrait,
};

pub async fn seed_credential(
    db: &impl ConnectionTrait,
    digest: &str,
) -> Result<Option<c::Model>, DbErr> {
    Ok(t::Entity::find_by_id(digest)
        .find_also_related(c::Entity)
        .one(db)
        .await?
        .and_then(|(_, credential)| credential))
}

pub async fn active_credential(
    db: &impl ConnectionTrait,
    digest: &str,
    now: i64,
) -> Result<Option<(t::Model, c::Model)>, DbErr> {
    let found = t::Entity::find_by_id(digest)
        .join(JoinType::InnerJoin, t::Relation::Credential.def())
        .join(JoinType::InnerJoin, c::Relation::Workspace.def())
        .filter(w::Column::Archived.eq(false))
        .filter(c::Column::Revoked.is_null())
        .filter(c::Column::Expires.is_null().or(c::Column::Expires.gt(now)))
        .filter(t::Column::Expires.is_null().or(t::Column::Expires.gt(now)))
        .select_also(c::Entity)
        .one(db)
        .await?;
    Ok(found.and_then(|(t, c)| c.map(|c| (t, c))))
}
#[derive(Clone, Debug)]
pub struct CredentialCursor {
    pub created_at: i64,
    pub id: String,
}
#[derive(FromQueryResult)]
pub struct CredentialRow {
    pub id: String,
    pub owner: String,
    pub owner_label: Option<String>,
    pub label: String,
    pub workspace: String,
    pub workspace_name: String,
    pub scopes: String,
    pub created: i64,
    pub expires: Option<i64>,
    pub revoked: Option<i64>,
    pub seeded: bool,
    pub client: Option<String>,
}
pub async fn credential_page(
    db: &impl ConnectionTrait,
    owner_id: Option<&str>,
    kind: CredentialKind,
    workspace: Option<&str>,
    after: Option<&CredentialCursor>,
    limit: Option<u64>,
) -> Result<Vec<CredentialRow>, DbErr> {
    let mut q = c::Entity::find()
        .select_only()
        .columns([
            c::Column::Id,
            c::Column::Owner,
            c::Column::Label,
            c::Column::Workspace,
            c::Column::Scopes,
            c::Column::Created,
            c::Column::Expires,
            c::Column::Revoked,
            c::Column::Seeded,
            c::Column::Client,
        ])
        .column_as(w::Column::Name, "workspace_name")
        .column_as(owner::Column::Label, "owner_label")
        .inner_join(w::Entity)
        .left_join(owner::Entity)
        .filter(c::Column::Kind.eq(kind));
    if let Some(owner) = owner_id {
        q = q.filter(c::Column::Owner.eq(owner));
    }
    if let Some(ws) = workspace {
        q = q.filter(c::Column::Workspace.eq(ws));
    }
    if let Some(cursor) = after {
        q = q.filter(
            Condition::any()
                .add(c::Column::Created.lt(cursor.created_at))
                .add(
                    Condition::all()
                        .add(c::Column::Created.eq(cursor.created_at))
                        .add(c::Column::Id.lt(&cursor.id)),
                ),
        );
    }
    q.order_by_desc(c::Column::Created)
        .order_by_desc(c::Column::Id)
        .limit(limit)
        .into_model()
        .all(db)
        .await
}

use mcp_orm::{audit as a, credential, owner, workspace};
use sea_orm::{
    ColumnTrait, ConnectionTrait, DbErr, EntityTrait, FromQueryResult, QueryFilter, QueryOrder,
    QuerySelect,
};

#[derive(FromQueryResult)]
pub struct AuditRow {
    pub id: i64,
    pub at: i64,
    pub owner: String,
    pub owner_label: Option<String>,
    pub operation: String,
    pub outcome: String,
    pub workspace_name: Option<String>,
    pub credential_label: Option<String>,
}
pub async fn audit_page(
    db: &impl ConnectionTrait,
    owner_id: Option<&str>,
    before: Option<i64>,
) -> Result<Vec<AuditRow>, DbErr> {
    let mut q = a::Entity::find()
        .select_only()
        .columns([
            a::Column::Id,
            a::Column::At,
            a::Column::Owner,
            a::Column::Operation,
            a::Column::Outcome,
        ])
        .column_as(workspace::Column::Name, "workspace_name")
        .column_as(credential::Column::Label, "credential_label")
        .column_as(owner::Column::Label, "owner_label")
        .left_join(workspace::Entity)
        .left_join(credential::Entity)
        .left_join(owner::Entity);
    if let Some(owner) = owner_id {
        q = q.filter(a::Column::Owner.eq(owner));
    }
    if let Some(id) = before {
        q = q.filter(a::Column::Id.lt(id));
    }
    q.order_by_desc(a::Column::Id)
        .limit(51)
        .into_model()
        .all(db)
        .await
}

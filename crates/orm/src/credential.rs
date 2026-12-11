use crate::CredentialKind;
use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "credentials")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: String,
    pub owner: String,
    pub workspace: String,
    pub kind: CredentialKind,
    pub label: String,
    pub seeded: bool,
    pub scopes: String,
    pub client: Option<String>,
    pub resource: Option<String>,
    pub offline: bool,
    pub created: i64,
    pub expires: Option<i64>,
    pub revoked: Option<i64>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::workspace::Entity",
        from = "(Column::Owner, Column::Workspace)",
        to = "(super::workspace::Column::Owner, super::workspace::Column::Id)"
    )]
    Workspace,
    #[sea_orm(
        belongs_to = "super::owner::Entity",
        from = "Column::Owner",
        to = "super::owner::Column::Id"
    )]
    Owner,
}

impl Related<super::workspace::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Workspace.def()
    }
}

impl Related<super::owner::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Owner.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}

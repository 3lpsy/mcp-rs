use mcp_orm::{credential, credential_scope as s};
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(s::Entity)
                    .if_not_exists()
                    .col(ColumnDef::new(s::Column::Credential).text().not_null())
                    .col(ColumnDef::new(s::Column::Backend).text().not_null())
                    .col(ColumnDef::new(s::Column::Document).text().not_null())
                    .col(ColumnDef::new(s::Column::Secret).text().not_null())
                    .primary_key(
                        Index::create()
                            .col(s::Column::Credential)
                            .col(s::Column::Backend),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(s::Entity, s::Column::Credential)
                            .to(credential::Entity, credential::Column::Id),
                    )
                    .to_owned(),
            )
            .await
    }
    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(s::Entity).to_owned())
            .await
    }
}

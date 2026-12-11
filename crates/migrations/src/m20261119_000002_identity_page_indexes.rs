use mcp_orm::credential;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for (name, workspace) in [
            ("credentials_by_kind_created", false),
            ("credentials_by_workspace_created", true),
        ] {
            let mut index = Index::create();
            index
                .name(name)
                .table(credential::Entity)
                .col(credential::Column::Kind);
            if workspace {
                index.col(credential::Column::Workspace);
            }
            index
                .col(credential::Column::Created)
                .col(credential::Column::Id);
            manager.create_index(index.to_owned()).await?;
        }
        Ok(())
    }
    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for name in [
            "credentials_by_kind_created",
            "credentials_by_workspace_created",
        ] {
            manager
                .drop_index(Index::drop().name(name).to_owned())
                .await?;
        }
        Ok(())
    }
}

use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // The released DDL uses partial NOCASE indexes and a composite tenant foreign key.
        // IF NOT EXISTS adopts that exact schema without rewriting deployed credentials.
        manager
            .get_connection()
            .execute_unprepared(include_str!("v0_4_0.sql"))
            .await?;
        Ok(())
    }

    async fn down(&self, _: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Custom(
            "The initial identity schema contains persistent credential records".into(),
        ))
    }
}

use sea_orm_migration::prelude::*;

pub struct Migrator;
#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(crate::m20261119_000001_identity_baseline::Migration),
            Box::new(crate::m20261119_000002_identity_page_indexes::Migration),
            Box::new(crate::m20261124_000003_credential_scopes::Migration),
        ]
    }
}

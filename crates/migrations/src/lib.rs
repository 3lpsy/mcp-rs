//! Versioned SQLite schema and connection settings for the credential store.
mod database;
mod m20261119_000001_identity_baseline;
mod m20261119_000002_identity_page_indexes;
mod m20261124_000003_credential_scopes;
mod migrator;
pub use database::connect;
pub use migrator::Migrator;

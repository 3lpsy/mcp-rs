//! Workspace-bound credentials and audit metadata for the MCP server.

mod audit;
mod credential_admin;
mod credentials;
mod error;
mod identifiers;
mod oauth;
mod resources;
mod retention;
mod scopes;
mod sealer;
mod store;
mod types;
mod workspaces;

pub use audit::{AuditEntry, AuditOutcome};
pub use credentials::SeedCredential;
pub use error::IdentityError;
pub use identifiers::{opaque_id, random_secret, secret_hash, service_id, unix_time, user_id};
pub use mcp_queries::CredentialCursor;
pub use oauth::{CodeRequest, RefreshRotation, Tokens};
pub use resources::{Resource, ResourceRoutes};
pub use scopes::LinkedScope;
pub use sealer::Sealer;
pub use store::Store;
pub use types::{Credential, Principal, Workspace, validate_scopes};

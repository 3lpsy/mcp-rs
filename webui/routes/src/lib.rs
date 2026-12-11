//! Browser routes carry only the validated query fields their typed API accepts.

mod route;

pub use mcp_apiclient::is_valid_id;
pub use route::{Area, MANAGEMENT, PageRoute, workspace_link};

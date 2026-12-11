//! The vocabulary of traced units and the context that carries them. No provider is installed
//! here; `mcp-telemetry` decides at runtime whether spans go anywhere.

mod carried;
mod closing;
mod identity;
mod note;
mod operation;
mod outbound;
mod parent;
mod query;
mod statements;
mod unit;

#[cfg(test)]
mod tests;

pub use carried::Carried;
pub use closing::{set_slow_outbound_threshold, slow_outbound_threshold};
pub use identity::{TraceIdentity, current_identity};
pub use note::is_plain_id;
pub use operation::{Operation, SCOPE};
pub use outbound::{
    DESTINATION_ATTRIBUTE, MAX_RESENDS, RESEND_ATTRIBUTE, STATUS_ATTRIBUTE, note_peer,
    note_resends, note_status, note_upstream_code, traceparent,
};
pub use parent::{parent, parse_parent};
pub use query::{DATABASE_QUERY, database_query, set_slow_query_threshold, slow_query_threshold};
pub use statements::{STATEMENTS_ATTRIBUTE, Statements, count_statements, note_statements};
pub use unit::{
    BACKEND_ATTRIBUTE, TOOL_ATTRIBUTE, Unit, in_current_context, operation, operation_result,
};

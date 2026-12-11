use mcp_identity::{AuditOutcome, Principal, Store};
use rmcp::{RoleServer, service::RequestContext};

#[derive(Clone)]
pub struct RequestAudit {
    store: Store,
    principal: Principal,
}
impl RequestAudit {
    pub fn new(store: Store, principal: Principal) -> Self {
        Self { store, principal }
    }
    pub(crate) fn from_request(ctx: &RequestContext<RoleServer>) -> Option<Self> {
        ctx.extensions
            .get::<http::request::Parts>()?
            .extensions
            .get::<Self>()
            .cloned()
    }
    pub(crate) async fn record(&self, operation: &str, outcome: AuditOutcome) {
        if self
            .store
            .audit(&self.principal, operation, outcome)
            .await
            .is_err()
        {
            tracing::error!("could not persist MCP operation audit");
        }
    }
}

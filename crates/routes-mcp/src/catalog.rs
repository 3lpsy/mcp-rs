use crate::{Backend, McpError, RequestAudit, TenantCtx};
use mcp_identity::AuditOutcome;
use mcp_trace_context::{Operation, Unit};
use rmcp::{
    ErrorData, RoleServer, ServerHandler,
    model::{
        CallToolRequestParams, CallToolResponse, DiscoverResult, Implementation, ListToolsResult,
        PaginatedRequestParams, ProtocolVersion, ServerCapabilities, ServerConfig,
    },
    service::RequestContext,
};
use std::{borrow::Cow, collections::BTreeMap, sync::Arc};

pub struct Catalog {
    backends: BTreeMap<&'static str, Backend>,
    tools: BTreeMap<String, &'static str>,
}
impl Catalog {
    pub fn new(backends: Vec<Backend>) -> Result<Arc<Self>, McpError> {
        let mut catalog = Self {
            backends: BTreeMap::new(),
            tools: BTreeMap::new(),
        };
        for backend in backends {
            for tool in &backend.tools {
                if catalog
                    .tools
                    .insert(tool.name.to_string(), backend.scope)
                    .is_some()
                {
                    return Err(McpError::Boot(format!("duplicate tool name {}", tool.name)));
                }
            }
            if catalog.backends.insert(backend.scope, backend).is_some() {
                return Err(McpError::Boot("duplicate backend".into()));
            }
        }
        Ok(Arc::new(catalog))
    }
    pub fn scopes(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.backends.keys().copied()
    }
    /// The enabled backends whose credentials link an upstream account at consent.
    pub fn linkers(
        &self,
    ) -> std::collections::BTreeMap<String, std::sync::Arc<dyn mcp_grants::Linker>> {
        self.backends
            .values()
            .filter_map(|b| Some((b.scope.to_owned(), b.linker.clone()?)))
            .collect()
    }
}

#[derive(Clone)]
pub(crate) struct Gateway {
    pub catalog: Arc<Catalog>,
    pub scope: Option<&'static str>,
}
impl Gateway {
    fn principal(ctx: &RequestContext<RoleServer>) -> Result<&TenantCtx, ErrorData> {
        ctx.extensions
            .get::<http::request::Parts>()
            .and_then(|parts| parts.extensions.get::<TenantCtx>())
            .ok_or_else(|| ErrorData::invalid_request("access denied", None))
    }
    fn is_visible(&self, principal: &TenantCtx, scope: &str) -> bool {
        self.scope.is_none_or(|route| route == scope) && principal.is_allowed(scope)
    }
}

impl ServerHandler for Gateway {
    fn get_info(&self) -> ServerConfig {
        let mut info = ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("mcp-server", env!("CARGO_PKG_VERSION")));
        if let Some(text) = self
            .scope
            .and_then(|id| self.catalog.backends[id].instructions.as_ref())
        {
            info = info.with_instructions(text.clone());
        }
        info
    }
    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(&[ProtocolVersion::V_2026_07_28])
    }
    async fn discover(&self, ctx: RequestContext<RoleServer>) -> Result<DiscoverResult, ErrorData> {
        Self::principal(&ctx)?;
        if let Some(audit) = RequestAudit::from_request(&ctx) {
            audit.record("server/discover", AuditOutcome::Allowed).await;
        }
        Ok(DiscoverResult::from_server_info(
            self.supported_protocol_versions().into_owned(),
            self.get_info(),
        ))
    }
    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        if request.is_some_and(|r| r.cursor.is_some()) {
            return Err(ErrorData::invalid_params("invalid cursor", None));
        }
        let principal = Self::principal(&ctx)?;
        if let Some(audit) = RequestAudit::from_request(&ctx) {
            audit.record("tools/list", AuditOutcome::Allowed).await;
        }
        let tools = self
            .catalog
            .backends
            .values()
            .filter(|b| self.is_visible(principal, b.scope))
            .flat_map(|b| b.tools.iter().cloned())
            .collect();
        Ok(ListToolsResult::with_all_items(tools))
    }
    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let principal = Self::principal(&ctx)?;
        let backend = self
            .catalog
            .tools
            .get(request.name.as_ref())
            .filter(|scope| self.is_visible(principal, scope))
            .and_then(|scope| self.catalog.backends.get(scope));
        let audit = RequestAudit::from_request(&ctx);
        let Some(backend) = backend else {
            if let Some(audit) = audit {
                audit.record("tools/call", AuditOutcome::Denied).await;
            }
            return Err(ErrorData::invalid_params("unknown tool", None));
        };
        let operation = request.name.clone();
        // The name is one the catalog registered, so it may ride on the span; arguments never do.
        let result = Unit::new(Operation::ToolCall)
            .with_tool(&operation)
            .with_backend(backend.scope)
            .run_judged(backend.invoke(request, ctx), |result| match result {
                Err(_) => true,
                Ok(CallToolResponse::Complete(v)) => v.is_error == Some(true),
                _ => false,
            })
            .await;
        if let Some(audit) = audit {
            let outcome = match &result {
                Err(_) => AuditOutcome::Error,
                Ok(CallToolResponse::Complete(v)) if v.is_error == Some(true) => {
                    AuditOutcome::Error
                }
                _ => AuditOutcome::Allowed,
            };
            audit.record(&operation, outcome).await;
        }
        result
    }
}

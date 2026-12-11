use futures::future::BoxFuture;
use mcp_grants::Linker;
use rmcp::{
    ErrorData, RoleServer, ServerHandler,
    model::{CallToolRequestParams, CallToolResponse, Tool},
    service::RequestContext,
};
use std::sync::Arc;

trait Invoke: Send + Sync {
    fn invoke(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> BoxFuture<'_, Result<CallToolResponse, ErrorData>>;
}
impl<S: ServerHandler> Invoke for S {
    fn invoke(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> BoxFuture<'_, Result<CallToolResponse, ErrorData>> {
        Box::pin(self.call_tool(request, context))
    }
}

pub struct Backend {
    pub scope: &'static str,
    pub tools: Vec<Tool>,
    handler: Arc<dyn Invoke>,
    pub instructions: Option<String>,
    /// Present when each credential must link an upstream account and choose its resources.
    pub linker: Option<Arc<dyn Linker>>,
}
impl Backend {
    pub fn new<S: ServerHandler>(scope: &'static str, tools: Vec<Tool>, handler: S) -> Self {
        let instructions = handler.get_info().instructions;
        Self {
            scope,
            tools,
            handler: Arc::new(handler),
            instructions,
            linker: None,
        }
    }
    pub fn with_linker(mut self, linker: Arc<dyn Linker>) -> Self {
        self.linker = Some(linker);
        self
    }
    pub async fn invoke(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        self.handler.invoke(request, context).await
    }
}

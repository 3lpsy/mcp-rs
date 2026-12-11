use mcp_listener::Lifecycle;
use mcp_trace_context::{Carried, Operation, Unit};
use rmcp::{
    ErrorData, RoleServer, ServerHandler,
    model::{
        CallToolRequestParams, CallToolResponse, DiscoverResult, ListToolsResult,
        PaginatedRequestParams, ProtocolVersion, ServerConfig,
    },
    service::RequestContext,
};
use std::{borrow::Cow, future::Future};
use tokio_util::{sync::CancellationToken, task::task_tracker::TaskTrackerToken};

pub(crate) struct Observed<S> {
    inner: S,
    lifecycle: Lifecycle,
    _service: TaskTrackerToken,
}

impl<S> Observed<S> {
    pub(crate) fn new(inner: S, lifecycle: Lifecycle) -> Result<Self, std::io::Error> {
        let service = lifecycle
            .track()
            .ok_or_else(|| std::io::Error::other("server stopping"))?;
        Ok(Self {
            inner,
            lifecycle,
            _service: service,
        })
    }

    async fn observe<T, F>(
        &self,
        ctx: RequestContext<RoleServer>,
        operation: Operation,
        run: impl FnOnce(RequestContext<RoleServer>) -> F,
        failed: impl FnOnce(&Result<T, ErrorData>) -> bool,
    ) -> Result<T, ErrorData>
    where
        F: Future<Output = Result<T, ErrorData>>,
    {
        let parts = ctx.extensions.get::<http::request::Parts>();
        // rmcp runs this in its own task; the request's context comes with the request.
        let trace = parts
            .and_then(|p| p.extensions.get::<Carried>())
            .cloned()
            .unwrap_or_else(Carried::current);
        let stop = parts
            .and_then(|p| p.extensions.get::<CancellationToken>())
            .cloned()
            .unwrap_or_else(|| ctx.ct.clone());
        self.lifecycle
            .run_with(
                trace.run(Unit::new(operation).run_judged(run(ctx), failed)),
                stop,
            )
            .await
            .unwrap_or_else(|| Err(ErrorData::internal_error("request canceled", None)))
    }
}
impl<S: ServerHandler> ServerHandler for Observed<S> {
    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(&[ProtocolVersion::V_2026_07_28])
    }
    fn get_info(&self) -> ServerConfig {
        self.inner.get_info()
    }
    async fn discover(&self, ctx: RequestContext<RoleServer>) -> Result<DiscoverResult, ErrorData> {
        self.observe(
            ctx,
            Operation::McpDiscover,
            |ctx| self.inner.discover(ctx),
            Result::is_err,
        )
        .await
    }
    async fn list_tools(
        &self,
        r: Option<PaginatedRequestParams>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        self.observe(
            ctx,
            Operation::McpToolsList,
            |ctx| self.inner.list_tools(r, ctx),
            Result::is_err,
        )
        .await
    }
    async fn call_tool(
        &self,
        r: CallToolRequestParams,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        self.observe(
            ctx,
            Operation::McpToolsCall,
            |ctx| self.inner.call_tool(r, ctx),
            |result| match result {
                Err(_) => true,
                Ok(CallToolResponse::Complete(r)) => r.is_error == Some(true),
                _ => false,
            },
        )
        .await
    }
}

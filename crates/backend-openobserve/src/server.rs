use std::sync::Arc;

use rmcp::{
    ErrorData, ServerHandler,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
};

use crate::{config::Config, metadata, tools, traces, types::*};

#[derive(Clone)]
pub struct OpenObserveServer {
    config: Arc<Config>,
    #[allow(dead_code)]
    tool_router: ToolRouter<Self>,
}

impl OpenObserveServer {
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            tool_router: Self::tool_router(),
        }
    }
}

#[tool_router]
impl OpenObserveServer {
    #[tool(
        annotations(read_only_hint = true, destructive_hint = false),
        description = "Discover OpenObserve streams and statistics. Paginate with offset/limit; stream_type supports all upstream types."
    )]
    async fn list_streams(
        &self,
        Parameters(args): Parameters<StreamsArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::streams(&self.config, args).await
    }

    #[tool(
        annotations(read_only_hint = true, destructive_hint = false),
        description = "Read a stream's schema and settings. Works for logs, RUM, metrics, traces and other OpenObserve stream types."
    )]
    async fn get_stream_schema(
        &self,
        Parameters(args): Parameters<SchemaArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::schema(&self.config, args).await
    }

    #[tool(
        annotations(read_only_hint = true, destructive_hint = false),
        description = "Read-only SQL search, aggregation, joins and CTEs across OpenObserve data. Use _rumdata for browser views/actions/errors, triggers for alert evaluations. Times are epoch MICROSECONDS; paginate with offset/limit. No gateway lookback or stream restriction."
    )]
    async fn search_sql(
        &self,
        Parameters(args): Parameters<SearchArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::search(&self.config, args).await
    }

    #[tool(
        annotations(read_only_hint = true, destructive_hint = false),
        description = "Discover field values in a stream over an explicit epoch-microsecond time range."
    )]
    async fn field_values(
        &self,
        Parameters(args): Parameters<ValuesArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::values(&self.config, args).await
    }

    #[tool(
        annotations(read_only_hint = true, destructive_hint = false),
        description = "Read log or event context around one timestamp, in epoch microseconds."
    )]
    async fn search_around(
        &self,
        Parameters(args): Parameters<AroundArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::around(&self.config, args).await
    }

    #[tool(
        annotations(read_only_hint = true, destructive_hint = false),
        description = "Evaluate an instant PromQL query against metrics stored in OpenObserve. Metric timestamps are Unix SECONDS."
    )]
    async fn query_metrics(
        &self,
        Parameters(args): Parameters<MetricsQueryArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::metrics_query(&self.config, args).await
    }

    #[tool(
        annotations(read_only_hint = true, destructive_hint = false),
        description = "Evaluate range PromQL against OpenObserve metrics; start/end/step are in seconds."
    )]
    async fn query_metrics_range(
        &self,
        Parameters(args): Parameters<MetricsRangeArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::metrics_range(&self.config, args).await
    }

    #[tool(
        annotations(read_only_hint = true, destructive_hint = false),
        description = "Read metric labels, label values, series, metadata or exemplars, or format PromQL. Selectors use PromQL match[] syntax."
    )]
    async fn metric_metadata(
        &self,
        Parameters(args): Parameters<MetricsMetadataArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        tools::metrics_metadata(&self.config, args).await
    }

    #[tool(
        annotations(read_only_hint = true, destructive_hint = false),
        description = "Read trace/span details and DAGs, latest traces, LLM sessions/session details/users or trace time ranges. These are trace-stream resources; browser RUM sessions remain queryable through search_sql on _rumdata."
    )]
    async fn read_traces(
        &self,
        Parameters(args): Parameters<traces::Args>,
    ) -> Result<CallToolResult, ErrorData> {
        traces::read(&self.config, args).await
    }

    #[tool(
        annotations(read_only_hint = true, destructive_hint = false),
        description = "Read OpenObserve organizations, alert definitions/history, dashboards/folders, functions/pipelines, settings, users, existing search jobs/results, sourcemaps and KV. Resource is a fixed read operation, never an arbitrary path. Credential fields are redacted; omitted organization uses the configured default."
    )]
    async fn read_metadata(
        &self,
        Parameters(args): Parameters<metadata::Args>,
    ) -> Result<CallToolResult, ErrorData> {
        metadata::read(&self.config, args).await
    }
}

#[tool_handler]
impl ServerHandler for OpenObserveServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "Full read-only OpenObserve access. Start with read_metadata(resource='organizations'), list_streams and get_stream_schema. SQL covers all stored data, including browser RUM, logs/errors, audit, alert evaluation history and traces. Use PromQL only for metrics actually ingested into OpenObserve; other Prometheus data remains at the Prometheus MCP. Supply organization to select any accessible org. SQL time ranges use microseconds; metric queries use seconds. Paginate and respect upstream partial/truncated results. No mutations, alert triggers, token minting, native MCP passthrough or arbitrary HTTP are exposed."
        )
    }
}

pub(crate) fn definitions() -> Vec<rmcp::model::Tool> {
    OpenObserveServer::tool_router().list_all()
}

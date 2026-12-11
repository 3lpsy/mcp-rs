use std::sync::{Arc, Mutex};

use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use mcp_trace_context::{Operation, Unit, note_status};
use opentelemetry::{
    Context, global,
    trace::{Span, Tracer, TracerProvider},
};
use opentelemetry_sdk::{
    error::OTelSdkResult,
    trace::{SdkTracerProvider, SpanData, SpanExporter},
};
use rmcp::{
    ErrorData, RoleServer, ServerHandler,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ServerCapabilities, ServerConfig,
    },
    service::RequestContext,
};
use serde_json::json;
use tower::ServiceExt;

#[derive(Clone, Debug)]
struct Capture(Arc<Mutex<Vec<SpanData>>>);
impl SpanExporter for Capture {
    async fn export(&self, spans: Vec<SpanData>) -> OTelSdkResult {
        self.0.lock().unwrap().extend(spans);
        Ok(())
    }
}

struct Spy;
pub(crate) static TRACE_SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
impl ServerHandler for Spy {
    async fn call_tool(
        &self,
        _: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let _ = Unit::new(Operation::OpenobserveRequest)
            .run_result(async {
                note_status(503);
                Err::<(), _>("the upstream answered 503")
            })
            .await;
        Ok(CallToolResult::error(Vec::new()).into())
    }
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }
}

#[tokio::test]
async fn authenticated_rmcp_spawn_keeps_http_parent_and_never_records_arguments_or_tenant() {
    let _serial = TRACE_SERIAL.lock().await;
    let captured = Arc::new(Mutex::new(Vec::new()));
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(Capture(captured.clone()))
        .build();
    global::set_tracer_provider(provider.clone());
    let app = crate::RpcRoutes::test(Default::default())
        .endpoint(|| Spy)
        .layer(axum::middleware::from_fn_with_state(
            true,
            mcp_telemetry::trace_request,
        ));
    let body = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{
        "_meta":crate::tests::transport::meta(),"name":"search_sql","arguments":{"sql":"private SQL text","organization":"private organization"}}});
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/private-path?api_key=private+tenant")
                .header("host", "localhost")
                .header("mcp-protocol-version", "2026-07-28")
                .header("mcp-method", "tools/call")
                .header("mcp-name", "search_sql")
                .header("content-type", "application/json")
                .header("accept", "application/json, text/event-stream")
                .header(
                    "traceparent",
                    "00-0123456789abcdef0123456789abcdef-0123456789abcdef-01",
                )
                .header("baggage", "secret=private value")
                .header("tracestate", "private=value")
                // The loopback front relays the caller's trace; any other peer starts a root.
                .extension(axum::extract::ConnectInfo(std::net::SocketAddr::from((
                    [127, 0, 0, 1],
                    40_000,
                ))))
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(response.status().is_success());
    assert!(response.headers().contains_key("traceparent"));
    let _ = to_bytes(response.into_body(), 65536).await.unwrap();
    provider.force_flush().unwrap();
    provider.shutdown().unwrap();
    // Other tests' MCP units may land here too; this request is the trace it continued.
    let spans: Vec<SpanData> = captured
        .lock()
        .unwrap()
        .iter()
        .filter(|span| {
            span.span_context.trace_id().to_string() == "0123456789abcdef0123456789abcdef"
        })
        .cloned()
        .collect();
    assert_eq!(spans.len(), 3);
    let http = spans
        .iter()
        .find(|span| span.name == "http.request.handle")
        .unwrap();
    let mcp = spans
        .iter()
        .find(|span| span.name == "mcp.tools_call")
        .unwrap();
    let upstream = spans
        .iter()
        .find(|span| span.name == "openobserve.request")
        .unwrap();
    assert_eq!(http.parent_span_id.to_string(), "0123456789abcdef");
    assert_eq!(mcp.parent_span_id, http.span_context.span_id());
    assert_eq!(upstream.parent_span_id, mcp.span_context.span_id());
    assert!(
        mcp.attributes
            .iter()
            .any(|attribute| attribute.value.to_string() == "operation.failed")
    );
    assert!(
        upstream
            .attributes
            .iter()
            .any(|attribute| attribute.value.to_string() == "operation.failed")
    );
    assert!(
        upstream
            .attributes
            .iter()
            .any(
                |attribute| attribute.key.as_str() == "http.response.status_code"
                    && attribute.value.to_string() == "503"
            )
    );
    for span in spans.iter() {
        assert!(!format!("{span:?}").contains("private"));
        assert!(span.span_context.trace_state().header().is_empty());
    }
}

#[derive(Clone)]
struct LogBuffer(Arc<Mutex<Vec<u8>>>);
impl std::io::Write for LogBuffer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn json_logging_preserves_fields_and_overwrites_forged_trace_identity() {
    use opentelemetry::trace::TraceContextExt;
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let buffer = LogBuffer(bytes.clone());
    let provider = SdkTracerProvider::builder().build();
    let span = provider.tracer("mcp.explicit").start("mcp.tools_call");
    let expected = span.span_context().trace_id().to_string();
    let context = Context::new().with_span(span);
    let subscriber = tracing_subscriber::fmt()
        .json()
        .event_format(mcp_logging::JsonContext)
        .with_writer(move || buffer.clone())
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        let _guard = context.clone().attach();
        tracing::info!(
            trace_id = "forged",
            trace_flags = 255,
            retained = 7,
            "normal message"
        );
    });
    context.span().end();
    provider.shutdown().unwrap();
    let value: serde_json::Value = serde_json::from_slice(&bytes.lock().unwrap()).unwrap();
    assert_eq!(value["trace_id"], expected);
    assert_eq!(value["retained"], 7);
    assert_eq!(value["message"], "normal message");
    assert_ne!(value["trace_flags"], 255);
}

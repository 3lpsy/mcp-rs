use std::{
    future::pending,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use mcp_trace_context::{Operation, Unit};
use opentelemetry::{global, trace::Status};
use opentelemetry_sdk::{
    error::OTelSdkResult,
    trace::{SdkTracerProvider, SpanData, SpanExporter},
};
use rmcp::{
    ErrorData, RoleServer, ServerHandler,
    model::{CallToolRequestParams, CallToolResponse, ServerCapabilities, ServerConfig},
    service::RequestContext,
};
use tokio::sync::Notify;

#[derive(Default)]
struct State {
    entered: Notify,
    completed: Notify,
    dropped: AtomicBool,
    exporter_closed: AtomicBool,
    spans: Mutex<Vec<SpanData>>,
}

#[derive(Debug)]
struct Capture(Arc<State>);
impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("shutdown test state")
    }
}
impl SpanExporter for Capture {
    async fn export(&self, spans: Vec<SpanData>) -> OTelSdkResult {
        assert!(!self.0.exporter_closed.load(Ordering::Acquire));
        self.0.spans.lock().unwrap().extend(spans);
        Ok(())
    }
    fn shutdown_with_timeout(&self, _: Duration) -> OTelSdkResult {
        assert!(self.0.dropped.load(Ordering::Acquire));
        self.0.exporter_closed.store(true, Ordering::Release);
        Ok(())
    }
}

struct Pending(Arc<State>);
struct Scope(Arc<State>);
impl Drop for Scope {
    fn drop(&mut self) {
        self.0.dropped.store(true, Ordering::Release);
        self.0.completed.notify_one();
    }
}
impl ServerHandler for Pending {
    async fn call_tool(
        &self,
        _: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let _scope = Scope(self.0.clone());
        self.0.entered.notify_one();
        Unit::new(Operation::KubernetesRequest)
            .run_result(pending::<Result<CallToolResponse, ErrorData>>())
            .await
    }
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }
}

#[tokio::test]
async fn pending_and_disconnected_rmcp_work_ends_before_exporter_shutdown() {
    let _serial = crate::tests::telemetry::TRACE_SERIAL.lock().await;
    for disconnect in [false, true] {
        let state = Arc::new(State::default());
        let provider = SdkTracerProvider::builder()
            .with_simple_exporter(Capture(state.clone()))
            .build();
        global::set_tracer_provider(provider.clone());
        let lifecycle = mcp_listener::Lifecycle::default();
        let factory_state = state.clone();
        let app = crate::RpcRoutes::test(lifecycle.clone())
            .endpoint(move || Pending(factory_state.clone()))
            .layer(axum::middleware::from_fn_with_state(
                true,
                mcp_telemetry::trace_request,
            ));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let running = tokio::spawn(mcp_listener::run(
            listener,
            app,
            lifecycle.clone(),
            async {
                let _ = stopped.await;
            },
            mcp_listener::ShutdownBudget {
                drain: Duration::from_millis(20),
                cancellation: Duration::from_secs(1),
            },
        ));
        let client = mcp_transport_client::http_client_builder()
            .no_proxy()
            .build()
            .unwrap();
        let request = tokio::spawn(async move {
            client.post(format!("http://{address}/")).header("accept","application/json, text/event-stream")
                .header("mcp-protocol-version","2026-07-28").header("mcp-method","tools/call").header("mcp-name","pods_list")
                .json(&serde_json::json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"pods_list","arguments":{},"_meta":crate::tests::transport::meta()}})).send().await
        });
        tokio::time::timeout(Duration::from_secs(1), state.entered.notified())
            .await
            .unwrap();
        if disconnect {
            request.abort();
            tokio::time::timeout(Duration::from_secs(1), state.completed.notified())
                .await
                .expect("disconnected request kept running");
        }
        stop.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(2), running)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(state.dropped.load(Ordering::Acquire));
        assert_eq!(lifecycle.pending(), 0);
        let _ = tokio::time::timeout(Duration::from_secs(1), request)
            .await
            .expect("request survived shutdown");
        assert!(!state.exporter_closed.load(Ordering::Acquire));
        {
            // Other tests' MCP units may land here too; keep the trace this request began.
            let spans = state.spans.lock().unwrap();
            let trace = spans
                .iter()
                .find(|span| span.name == "http.request.handle")
                .map(|span| span.span_context.trace_id())
                .unwrap();
            let spans: Vec<_> = spans
                .iter()
                .filter(|span| span.span_context.trace_id() == trace)
                .collect();
            assert_eq!(spans.len(), 3);
            for name in ["mcp.tools_call", "kubernetes.request"] {
                assert!(spans.iter().any(|span| span.name == name && matches!(&span.status, Status::Error { description } if description.as_ref() == "operation.cancelled")), "{name} not cancelled");
            }
        }
        provider.shutdown().unwrap();
        assert!(state.exporter_closed.load(Ordering::Acquire));
    }
}

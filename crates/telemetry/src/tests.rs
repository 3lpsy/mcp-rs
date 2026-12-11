use std::sync::{Arc, Mutex};

use mcp_config::TracingSettings;
use opentelemetry::{
    Context, KeyValue,
    trace::{
        Span, SpanContext, SpanId, TraceContextExt, TraceFlags, TraceId, TraceState, Tracer,
        TracerProvider,
    },
};
use opentelemetry_sdk::{
    Resource,
    error::OTelSdkResult,
    trace::{Sampler, SdkTracerProvider, SpanData, SpanExporter},
};

use crate::{
    TracingRuntime, context, headers,
    processor::{Processor, State},
};

// Tests that install the global provider take turns, or one would read the other's spans.
static GLOBAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone, Debug)]
struct Capture(Arc<Mutex<Vec<SpanData>>>);

impl SpanExporter for Capture {
    async fn export(&self, spans: Vec<SpanData>) -> OTelSdkResult {
        self.0.lock().unwrap().extend(spans);
        Ok(())
    }
}

#[test]
fn disabled_runtime_does_not_read_export_credentials_or_create_a_worker() {
    let settings = TracingSettings {
        endpoint: "not a URL".into(),
        headers_file: Some("/does/not/exist".into()),
        sample_rate: f64::NAN,
        ..Default::default()
    };
    let runtime = TracingRuntime::new(&settings, "9.8.7", None).unwrap();
    assert!(!runtime.is_enabled());
    assert_eq!(runtime.statistics().queued, 0);
}

#[test]
fn traceparent_requires_the_exact_supported_format_and_nonzero_ids() {
    let valid = "00-0123456789abcdef0123456789abcdef-0123456789abcdef-01";
    let parent = context::parse_parent(valid).unwrap();
    assert_eq!(
        parent.trace_id().to_string(),
        "0123456789abcdef0123456789abcdef"
    );
    assert!(parent.is_remote());
    for value in [
        "",
        "00-00000000000000000000000000000000-0123456789abcdef-01",
        "00-0123456789abcdef0123456789abcdef-0000000000000000-01",
        "01-0123456789abcdef0123456789abcdef-0123456789abcdef-01",
        "00-0123456789abcdef0123456789abcdef-0123456789abcdef-01,secret",
        "00-0123456789abcdef0123456789abcdeF-0123456789abcdef-01",
    ] {
        assert!(context::parse_parent(value).is_none(), "{value}");
    }
}

#[test]
fn duplicate_parent_headers_and_all_baggage_are_ignored() {
    let value = "00-0123456789abcdef0123456789abcdef-0123456789abcdef-01";
    let mut headers = http::HeaderMap::new();
    headers.append("traceparent", value.parse().unwrap());
    headers.insert("baggage", "email=private@example.invalid".parse().unwrap());
    let context = context::parent(&headers);
    assert!(context.span().span_context().is_valid());
    headers.append("traceparent", value.parse().unwrap());
    assert!(!context::parent(&headers).span().span_context().is_valid());
}

#[test]
fn private_headers_reject_duplicates_controls_transport_fields_and_non_strings() {
    for bytes in [
        br#"{"Authorization":"first","authorization":"second"}"#.as_slice(),
        br#"{"Authorization":"first","Authorization":"second"}"#,
        br#"{"Host":"redirect.example"}"#,
        br#"{"Authorization":"secret\r\nOther: value"}"#,
        br#"{"Authorization":123}"#,
    ] {
        assert!(headers::parse(bytes).is_err());
    }
    let parsed =
        headers::parse(br#"{"Authorization":"Bearer secret","stream-name":"traces"}"#).unwrap();
    assert_eq!(parsed["authorization"], "Bearer secret");
    assert!(parsed["authorization"].is_sensitive());
    assert!(!format!("{parsed:?}").contains("secret"));
}

#[test]
fn explicit_processor_filters_foreign_spans_and_private_attributes() {
    let captured = Arc::new(Mutex::new(Vec::new()));
    let state = Arc::new(State::default());
    let processor = Processor::new(
        Capture(captured.clone()),
        Resource::builder_empty().build(),
        state.clone(),
    )
    .unwrap();
    let provider = SdkTracerProvider::builder()
        .with_sampler(Sampler::AlwaysOn)
        .with_span_processor(processor)
        .build();
    let tracer = provider.tracer("mcp.explicit");
    let mut span = tracer.start("http.request.handle");
    span.set_attribute(KeyValue::new("http.route", "/manage/{area}"));
    span.set_attribute(KeyValue::new(
        "http.request.header.authorization",
        "Bearer secret",
    ));
    // What a call may say of itself: its kind and the tool, never where it went or what it carried.
    span.set_attribute(KeyValue::new("mcp.destination", "prometheus"));
    span.set_attribute(KeyValue::new("mcp.destination", "metrics.example.com"));
    span.set_attribute(KeyValue::new("gen_ai.tool.name", "execute_query"));
    span.set_attribute(KeyValue::new(
        "gen_ai.tool.call.arguments",
        "up{job=\"private\"}",
    ));
    span.set_attribute(KeyValue::new("gen_ai.tool.name", "SELECT secret FROM logs"));
    span.set_attribute(KeyValue::new(
        "url.full",
        "https://metrics.example.com/api/v1/query",
    ));
    span.add_event(
        "private event",
        vec![KeyValue::new("email", "private@example.invalid")],
    );
    span.end();
    provider
        .tracer("foreign.library")
        .start("http.request.handle")
        .end();
    tracer.start("raw https://feed.example/?secret=value").end();
    provider.force_flush().unwrap();
    provider.shutdown().unwrap();
    let captured = captured.lock().unwrap();
    assert_eq!(captured.len(), 1);
    assert_eq!(
        captured[0].attributes,
        vec![
            KeyValue::new("http.route", "/manage/{area}"),
            KeyValue::new("mcp.destination", "prometheus"),
            KeyValue::new("gen_ai.tool.name", "execute_query"),
        ]
    );
    assert!(captured[0].events.events.is_empty());
    assert_eq!(state.statistics.snapshot().exported, 1);
}

#[test]
fn remote_sampled_flag_cannot_override_local_zero_sampling() {
    let captured = Arc::new(Mutex::new(Vec::new()));
    let state = Arc::new(State::default());
    let processor = Processor::new(
        Capture(captured.clone()),
        Resource::builder_empty().build(),
        state,
    )
    .unwrap();
    let provider = SdkTracerProvider::builder()
        .with_sampler(Sampler::TraceIdRatioBased(0.0))
        .with_span_processor(processor)
        .build();
    let parent = SpanContext::new(
        TraceId::from(42),
        SpanId::from(7),
        TraceFlags::SAMPLED,
        true,
        TraceState::default(),
    );
    let context = Context::new().with_remote_span_context(parent);
    provider
        .tracer("mcp.explicit")
        .start_with_context("http.request.handle", &context)
        .end();
    provider.force_flush().unwrap();
    provider.shutdown().unwrap();
    assert!(captured.lock().unwrap().is_empty());
}

#[tokio::test]
async fn explicit_context_tracks_async_polls_without_leaking_afterwards() {
    use opentelemetry::context::FutureExt;
    let provider = SdkTracerProvider::builder().build();
    let span = provider.tracer("mcp.explicit").start("tool.call");
    let context = Context::new().with_span(span);
    let expected = context.span().span_context().trace_id().to_string();
    let identity = async {
        tokio::task::yield_now().await;
        mcp_trace_context::current_identity().unwrap()
    }
    .with_context(context)
    .await;
    assert_eq!(identity.trace_id, expected);
    assert!(mcp_trace_context::current_identity().is_none());
    provider.shutdown().unwrap();
}

#[tokio::test]
async fn disabled_http_middleware_does_not_propagate_remote_context() {
    use tower::ServiceExt;
    let app = axum::Router::new()
        .route("/items/{id}", axum::routing::get(|| async { "ok" }))
        .layer(axum::middleware::from_fn_with_state(
            false,
            crate::trace_request,
        ));
    let response = app
        .oneshot(
            axum::http::Request::builder()
                .uri("/items/42?private=value")
                .header(
                    "traceparent",
                    "00-0123456789abcdef0123456789abcdef-0123456789abcdef-01",
                )
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert!(!response.headers().contains_key("traceparent"));
}

#[tokio::test]
async fn a_request_span_names_its_route_template_and_never_the_path_sent() {
    let _global = GLOBAL.lock().await;
    use opentelemetry::global;
    use tower::ServiceExt;
    let captured = Arc::new(Mutex::new(Vec::new()));
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(Capture(captured.clone()))
        .build();
    global::set_tracer_provider(provider.clone());
    let app = axum::Router::new()
        .route("/manage/{area}", axum::routing::get(|| async { "ok" }))
        .layer(axum::middleware::from_fn_with_state(
            true,
            crate::trace_request,
        ));
    let response = app
        .oneshot(
            axum::http::Request::builder()
                .uri("/manage/private-area?api_key=private")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(response.headers().contains_key("traceparent"));
    let _ = axum::body::to_bytes(response.into_body(), 1024).await;
    provider.force_flush().unwrap();
    let spans = captured.lock().unwrap();
    let [span] = &spans[..] else {
        panic!("one request is one span");
    };
    assert_eq!(span.name, "http.request.handle");
    assert!(
        span.attributes
            .contains(&KeyValue::new("http.route", "/manage/{area}"))
    );
    assert!(!format!("{span:?}").contains("private"));
}

#[tokio::test]
async fn a_status_alone_never_fails_an_outbound_span_and_the_callers_err_does() {
    use mcp_trace_context::{Operation, Unit, note_status};
    use opentelemetry::{global, trace::Status};
    let _global = GLOBAL.lock().await;
    let captured = Arc::new(Mutex::new(Vec::new()));
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(Capture(captured.clone()))
        .build();
    global::set_tracer_provider(provider.clone());
    Unit::new(Operation::PrometheusRequest)
        .run(async { note_status(503) })
        .await;
    let failed: Result<(), &str> = Unit::new(Operation::PrometheusRequest)
        .run_result(async {
            note_status(404);
            Err("the caller could not use the answer")
        })
        .await;
    assert!(failed.is_err());
    provider.force_flush().unwrap();
    let spans = captured.lock().unwrap();
    let [answered, failed] = &spans[..] else {
        panic!("two calls are two spans: {spans:?}");
    };
    let status = |span: &SpanData, code: &str| {
        span.attributes.iter().any(|kv| {
            kv.key.as_str() == "http.response.status_code" && kv.value.to_string() == code
        })
    };
    assert!(status(answered, "503") && status(failed, "404"));
    assert_eq!(answered.status, Status::Unset);
    assert!(matches!(failed.status, Status::Error { .. }));
}

const TRACE: &str = "4bf92f3577b34da6a3ce929d0e0e4736";
const PARENT: &str = "00f067aa0ba902b7";

/// Sends a sampled `traceparent` from `peer`, when one is given, and says which trace the
/// answer belongs to.
async fn answered_trace(app: &axum::Router, peer: Option<[u8; 4]>) -> String {
    use tower::ServiceExt;
    let mut request = axum::http::Request::get("/probe")
        .header("traceparent", format!("00-{TRACE}-{PARENT}-01"))
        .body(axum::body::Body::empty())
        .unwrap();
    if let Some(peer) = peer {
        let peer = std::net::SocketAddr::from((peer, 40_000));
        request
            .extensions_mut()
            .insert(axum::extract::ConnectInfo(peer));
    }
    let response = app.clone().oneshot(request).await.unwrap();
    let parent = response.headers()["traceparent"].to_str().unwrap();
    parent.split('-').nth(1).unwrap().to_owned()
}

#[tokio::test]
async fn only_the_loopback_front_continues_a_trace_and_no_caller_forces_sampling() {
    let _global = GLOBAL.lock().await;
    let captured = Arc::new(Mutex::new(Vec::new()));
    // Unsampled unless a parent says otherwise: a parent that got through would force it.
    let provider = SdkTracerProvider::builder()
        .with_sampler(Sampler::ParentBased(Box::new(Sampler::AlwaysOff)))
        .with_simple_exporter(Capture(captured.clone()))
        .build();
    opentelemetry::global::set_tracer_provider(provider.clone());
    let app = axum::Router::new()
        .route("/probe", axum::routing::get(|| async {}))
        .layer(axum::middleware::from_fn_with_state(
            true,
            crate::trace_request,
        ));

    // A client on the network, and a request with no known peer, start a root.
    assert_ne!(answered_trace(&app, Some([192, 0, 2, 10])).await, TRACE);
    assert_ne!(answered_trace(&app, None).await, TRACE);
    provider.force_flush().unwrap();
    assert!(
        captured.lock().unwrap().is_empty(),
        "a caller forced sampling"
    );

    assert_eq!(answered_trace(&app, Some([127, 0, 0, 1])).await, TRACE);
    provider.force_flush().unwrap();
    let spans = captured.lock().unwrap().clone();
    let [span] = spans.as_slice() else {
        panic!("expected the relayed request's span, got {spans:?}");
    };
    assert_eq!(span.span_context.trace_id().to_string(), TRACE);
    assert_eq!(span.parent_span_id.to_string(), PARENT);
    provider.shutdown().unwrap();
}

#[tokio::test]
async fn an_event_stream_span_ends_with_its_head_and_a_closed_stream_is_no_error() {
    use tower::ServiceExt;
    let _global = GLOBAL.lock().await;
    let captured = Arc::new(Mutex::new(Vec::new()));
    let provider = SdkTracerProvider::builder()
        .with_sampler(Sampler::AlwaysOn)
        .with_simple_exporter(Capture(captured.clone()))
        .build();
    opentelemetry::global::set_tracer_provider(provider.clone());
    let app = axum::Router::new()
        .route(
            "/mcp",
            axum::routing::post(|| async {
                let endless = futures::stream::pending::<Result<Vec<u8>, std::io::Error>>();
                (
                    [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
                    axum::body::Body::from_stream(endless),
                )
            }),
        )
        .layer(axum::middleware::from_fn_with_state(
            true,
            crate::trace_request,
        ));
    let request = axum::http::Request::post("/mcp")
        .body(axum::body::Body::empty())
        .unwrap();
    let stream = app.oneshot(request).await.unwrap();
    provider.force_flush().unwrap();
    assert_eq!(captured.lock().unwrap().len(), 1, "ended with the head");
    // The client closes the stream: still one span, and no error.
    drop(stream);
    provider.force_flush().unwrap();
    let spans = captured.lock().unwrap().clone();
    let [span] = spans.as_slice() else {
        panic!("one stream is one span: {spans:?}");
    };
    assert_eq!(span.status, opentelemetry::trace::Status::Unset);
    provider.shutdown().unwrap();
}

struct PendingBody;

impl http_body::Body for PendingBody {
    type Data = axum::body::Bytes;
    type Error = std::convert::Infallible;

    fn poll_frame(
        self: std::pin::Pin<&mut Self>,
        _context: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        std::task::Poll::Pending
    }
}

#[tokio::test]
async fn request_lifetime_marks_handler_and_body_cancellation_without_marking_success() {
    use axum::{Router, body::Body, http::Request, middleware, routing::get};
    use opentelemetry::trace::Status;
    use tokio::sync::Notify;
    use tower::ServiceExt;
    let _global = GLOBAL.lock().await;
    let request = |path: &str| Request::builder().uri(path).body(Body::empty()).unwrap();
    let spans = Arc::new(Mutex::new(Vec::new()));
    let provider = SdkTracerProvider::builder()
        .with_sampler(Sampler::AlwaysOn)
        .with_simple_exporter(Capture(spans.clone()))
        .build();
    opentelemetry::global::set_tracer_provider(provider.clone());
    let entered = Arc::new(Notify::new());
    let handler_entered = entered.clone();
    let app = Router::new()
        .route(
            "/pending",
            get(move || {
                let entered = handler_entered.clone();
                async move {
                    entered.notify_one();
                    std::future::pending::<&'static str>().await
                }
            }),
        )
        .route("/complete", get(|| async { "ok" }))
        .route("/body", get(|| async { Body::new(PendingBody) }))
        .layer(middleware::from_fn_with_state(true, crate::trace_request));

    let mut pending = Box::pin(app.clone().oneshot(request("/pending?private=value")));
    tokio::select! {
        _ = entered.notified() => {},
        result = &mut pending => panic!("pending handler returned: {}", result.is_ok()),
    }
    drop(pending);

    let complete = app.clone().oneshot(request("/complete")).await.unwrap();
    assert!(complete.headers().contains_key("traceparent"));
    assert_eq!(
        axum::body::to_bytes(complete.into_body(), 16)
            .await
            .unwrap(),
        "ok"
    );
    let body = app.oneshot(request("/body")).await.unwrap();
    assert!(body.headers().contains_key("traceparent"));
    drop(body);

    provider.force_flush().unwrap();
    provider.shutdown().unwrap();
    let spans = spans.lock().unwrap();
    assert_eq!(spans.len(), 3);
    for route in ["/pending", "/complete", "/body"] {
        let selected: Vec<_> = spans
            .iter()
            .filter(|span| {
                span.attributes
                    .contains(&KeyValue::new("http.route", route))
            })
            .collect();
        assert_eq!(selected.len(), 1, "{route}");
        let span = selected[0];
        let cancelled = span
            .attributes
            .contains(&KeyValue::new("error.type", "http.cancelled"));
        assert_eq!(cancelled, route != "/complete", "{route}");
        assert_eq!(
            matches!(span.status, Status::Error { .. }),
            cancelled,
            "{route}"
        );
        assert!(!format!("{:?}", span.attributes).contains("private"));
        let has_status = span
            .attributes
            .iter()
            .any(|attribute| attribute.key.as_str() == "http.response.status_code");
        assert_eq!(has_status, route != "/pending", "{route}");
    }
}

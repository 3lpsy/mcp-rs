//! The one line a unit logs when it ends, read back through the JSON log format.
//! A separate process isolates tracing's callsite cache from tests that run without a subscriber.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;

use mcp_trace_context::{
    Operation, Unit, note_peer, note_resends, note_status, note_upstream_code, operation_result,
    set_slow_outbound_threshold, slow_outbound_threshold, traceparent,
};

// The slow threshold is one setting for the process, so tests that read a line wait in turn.
static LINES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone, Default)]
struct Buffer(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn capture() -> (Buffer, tracing::subscriber::DefaultGuard) {
    let buffer = Buffer::default();
    let writer = buffer.clone();
    let subscriber = tracing_subscriber::fmt()
        .json()
        .with_max_level(tracing::Level::DEBUG)
        .event_format(mcp_logging::JsonContext)
        .with_writer(move || writer.clone())
        .finish();
    (buffer, tracing::subscriber::set_default(subscriber))
}

/// What was logged, oldest first.
fn lines(buffer: &Buffer) -> Vec<Value> {
    String::from_utf8(buffer.0.lock().unwrap().clone())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn said(line: &Value) -> (&str, &str) {
    (
        line["level"].as_str().unwrap(),
        line["message"].as_str().unwrap(),
    )
}

#[tokio::test]
async fn a_failed_outbound_call_is_one_warning_with_what_it_noted() {
    let _turn = LINES.lock().await;
    let (buffer, _guard) = capture();
    let failed: Result<(), &str> = Unit::new(Operation::PrometheusRequest)
        .with_backend("prometheus")
        .run_result(async {
            note_peer("metrics.example:9090", Some("/api/v1/query"));
            note_status(503);
            note_resends(2);
            note_upstream_code("planted free text");
            note_upstream_code("server_error");
            Err("the upstream answered 503")
        })
        .await;
    assert!(failed.is_err());
    let lines = lines(&buffer);
    let [line] = &lines[..] else {
        panic!("one call is one line: {lines:?}");
    };
    assert_eq!(said(line), ("WARN", "outbound call failed"));
    assert_eq!(line["op"], "prometheus.request");
    assert_eq!(line["backend"], "prometheus");
    assert_eq!(line["destination"], "prometheus");
    assert_eq!(line["peer_host"], "metrics.example:9090");
    assert_eq!(line["peer_path"], "/api/v1/query");
    assert_eq!(line["error"], "the upstream answered 503");
    assert_eq!(line["status"], 503);
    assert_eq!(line["attempts"], 3);
    // A machine code is kept; free text never is.
    assert_eq!(line["upstream_code"], "server_error");
    assert!(line["elapsed_ms"].is_u64());
    // No provider is installed, so there is no trace to name.
    assert!(line.get("trace_id").is_none());
}

#[tokio::test]
async fn an_answered_call_is_debug_and_an_unexpected_status_a_warning() {
    let _turn = LINES.lock().await;
    let (buffer, _guard) = capture();
    let answered: Result<u16, &str> = operation_result(Operation::OpenobserveRequest, async {
        note_status(200);
        Ok(200)
    })
    .await;
    assert_eq!(answered, Ok(200));
    let refused: Result<u16, &str> = operation_result(Operation::OpenobserveRequest, async {
        note_status(403);
        Ok(403)
    })
    .await;
    assert_eq!(refused, Ok(403));
    let failed: Result<u16, &str> = operation_result(Operation::OpenobserveRequest, async {
        note_status(502);
        Ok(502)
    })
    .await;
    assert_eq!(failed, Ok(502));
    let lines = lines(&buffer);
    let [fine, refused, failed] = &lines[..] else {
        panic!("three calls are three lines: {lines:?}");
    };
    assert_eq!(said(fine), ("DEBUG", "outbound call finished"));
    assert_eq!(said(refused), ("WARN", "outbound call failed"));
    assert_eq!(refused["attempts"], 1);
    assert_eq!(refused["status"], 403);
    assert_eq!(refused["destination"], "openobserve");
    assert!(refused.get("error").is_none());
    // A status is said on the line; only the caller's `Err` would fail the span.
    assert_eq!(said(failed), ("WARN", "outbound call failed"));
    assert_eq!(failed["status"], 502);
}

#[tokio::test]
async fn a_peer_with_a_credential_or_a_query_is_never_on_the_line() {
    let _turn = LINES.lock().await;
    let (buffer, _guard) = capture();
    Unit::new(Operation::CaldavRequest)
        .run(async {
            // Userinfo is no host, and a query is no path.
            note_peer("planted-user:planted-secret@dav.example", Some("/dav"));
            note_status(207);
        })
        .await;
    Unit::new(Operation::WebFetch)
        .run(async {
            note_peer("page.example", Some("/search?q=planted-secret"));
            note_status(200);
        })
        .await;
    let lines = lines(&buffer);
    let [first, second] = &lines[..] else {
        panic!("two calls are two lines: {lines:?}");
    };
    assert!(first.get("peer_host").is_none());
    assert_eq!(second["peer_host"], "page.example");
    assert!(second.get("peer_path").is_none());
    for line in &lines {
        assert!(!line.to_string().contains("planted"), "logged: {line}");
    }
}

#[tokio::test]
async fn an_outbound_call_dropped_mid_flight_says_it_was_cancelled() {
    let _turn = LINES.lock().await;
    let (buffer, _guard) = capture();
    let call = Unit::new(Operation::KubernetesRequest).run(async {
        note_peer("kubernetes.example", None);
        std::future::pending::<()>().await;
    });
    // The deadline of a request drops its work the same way.
    let waited = tokio::time::timeout(Duration::from_millis(20), call).await;
    assert!(waited.is_err());
    let lines = lines(&buffer);
    let [line] = &lines[..] else {
        panic!("one call is one line: {lines:?}");
    };
    assert_eq!(said(line), ("WARN", "outbound call cancelled"));
    assert_eq!(line["op"], "kubernetes.request");
}

#[tokio::test]
async fn a_slow_outbound_call_is_warned_about_above_the_threshold_only() {
    let _turn = LINES.lock().await;
    let (buffer, _guard) = capture();
    let before = slow_outbound_threshold();
    set_slow_outbound_threshold(Duration::from_millis(5));
    let slow = || {
        Unit::new(Operation::OidcToken).run(async {
            note_status(200);
            tokio::time::sleep(Duration::from_millis(25)).await;
        })
    };
    slow().await;
    set_slow_outbound_threshold(Duration::ZERO);
    slow().await;
    set_slow_outbound_threshold(before);
    let lines = lines(&buffer);
    let [slow, unjudged] = &lines[..] else {
        panic!("two calls are two lines: {lines:?}");
    };
    assert_eq!(said(slow), ("WARN", "slow outbound call"));
    assert_eq!(slow["slow_outbound_ms"], 5);
    assert_eq!(unjudged["message"], "outbound call finished");
}

#[tokio::test]
async fn work_inside_the_process_names_its_tool_on_every_line() {
    let _turn = LINES.lock().await;
    let (buffer, _guard) = capture();
    Unit::new(Operation::ToolCall)
        .with_tool("pods_list")
        .with_backend("k8s")
        .run_judged(
            async {
                tracing::info!(pods = 0_u64, "listed");
                true
            },
            |reported_error| *reported_error,
        )
        .await;
    let lines = lines(&buffer);
    let [inside, closing] = &lines[..] else {
        panic!("the unit's own line follows what it logged: {lines:?}");
    };
    assert_eq!(inside["op"], "tool.call");
    assert_eq!(inside["tool"], "pods_list");
    assert_eq!(inside["backend"], "k8s");
    assert_eq!(said(closing), ("DEBUG", "operation finished"));
    assert_eq!(closing["failed"], true);
    // With no provider there is nothing to hand an upstream either.
    assert_eq!(traceparent(), None);
}

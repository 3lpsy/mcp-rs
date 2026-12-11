use super::events::{MAX_PAGES, event_selector, read_pages};
use super::request::answered;

use std::time::Duration;

// A future that resolves before the deadline passes through unchanged.
#[tokio::test]
async fn fast_future_passes_through() {
    let r = answered(Duration::from_secs(5), async { Ok::<i32, kube::Error>(42) }).await;
    assert_eq!(r.unwrap(), 42);
}

// A future slower than the deadline is aborted with an error — never hangs.
// 10ms real deadline vs a 60s sleep → returns in ~10ms (no test-util needed).
#[tokio::test]
async fn slow_future_times_out() {
    let r = answered(Duration::from_millis(10), async {
        tokio::time::sleep(Duration::from_secs(60)).await;
        Ok::<i32, kube::Error>(1)
    })
    .await;
    assert!(r.is_err(), "a call past the deadline must error, not hang");
}

#[tokio::test]
async fn pages_are_read_to_the_end_or_flagged() {
    let counting = |last: Option<usize>| {
        move |token: Option<String>| async move {
            let n: usize = token.map_or(0, |t| t.parse().unwrap());
            let next = last
                .is_none_or(|last| n < last)
                .then(|| (n + 1).to_string());
            Ok::<_, rmcp::ErrorData>((vec![n], next))
        }
    };
    let (items, more) = read_pages(counting(Some(2))).await.unwrap();
    assert_eq!(items, [0, 1, 2]);
    assert!(!more);
    let (items, more) = read_pages(counting(None)).await.unwrap();
    assert_eq!(items.len(), MAX_PAGES);
    assert!(more);
}

#[test]
fn one_event_type_filters_on_the_server() {
    let warning = ["Warning".to_owned()];
    assert_eq!(event_selector(None, &warning).unwrap(), "type=Warning");
    assert_eq!(
        event_selector(Some("reason=BackOff"), &warning).unwrap(),
        "reason=BackOff,type=Warning"
    );
    let both = ["Normal".to_owned(), "Warning".to_owned()];
    assert_eq!(event_selector(None, &both).unwrap(), "");
    assert!(event_selector(None, &["Warning,reason=x".to_owned()]).is_err());
}

#[derive(Clone, Default)]
struct Buffer(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

// The tool's error names what it asked for; the unit's line, which any log reader sees, does not.
#[tokio::test]
async fn a_failed_kubernetes_line_names_no_namespace_or_resource() {
    let buffer = Buffer::default();
    let writer = buffer.clone();
    let subscriber = tracing_subscriber::fmt()
        .json()
        .with_max_level(tracing::Level::DEBUG)
        .event_format(mcp_logging::JsonContext)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let what = "get pod planted-namespace/planted-name";
    let unreachable = answered(Duration::from_secs(5), async {
        Err::<(), _>(kube::Error::Service(Box::new(std::io::Error::other(
            "connect https://api.example/api/v1/namespaces/planted-namespace/pods/planted-name",
        ))))
    })
    .await;
    let timed_out = answered(Duration::from_millis(10), async {
        tokio::time::sleep(Duration::from_secs(60)).await;
        Ok::<(), kube::Error>(())
    })
    .await;
    let refused = answered(Duration::from_secs(5), async {
        let status = kube::core::Status::failure("pods \"planted-name\" not found", "NotFound");
        Err::<(), _>(kube::Error::Api(status.with_code(404).boxed()))
    })
    .await;
    for result in [unreachable, timed_out, refused] {
        let error = result.unwrap_err().describe(what);
        assert!(error.message.contains("planted-name"), "{error:?}");
    }
    let logged = String::from_utf8(buffer.0.lock().unwrap().clone()).unwrap();
    let lines: Vec<serde_json::Value> = logged
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 3, "{logged}");
    for line in &lines {
        assert_eq!(line["message"], "outbound call failed");
        assert_eq!(line["op"], "kubernetes.request");
    }
    // The reason is a machine code and stays; the message, which names the pod, does not.
    assert_eq!(lines[2]["upstream_code"], "NotFound");
    assert!(!logged.contains("planted"), "{logged}");
}

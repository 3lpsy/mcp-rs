use std::sync::{Arc, Mutex};
use std::time::Duration;

use opentelemetry_sdk::error::OTelSdkError;
use serde_json::Value;

use super::Outage;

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

#[test]
fn an_outage_is_a_few_lines_that_say_where_why_and_how_much() {
    let buffer = Buffer::default();
    let writer = buffer.clone();
    let subscriber = tracing_subscriber::fmt()
        .json()
        .flatten_event(true)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let mut outage = Outage::default();
    // Nothing was lost, so there is nothing to recover from.
    outage.exported("collector.example");
    let refused = OTelSdkError::InternalFailure("the collector answered 503".to_owned());
    for _ in 0..9 {
        outage.failed("collector.example", &refused, 32);
    }
    outage.failed(
        "collector.example",
        &OTelSdkError::Timeout(Duration::from_secs(2)),
        4,
    );
    assert_eq!(outage.failed_batches(), 10);
    outage.exported("collector.example");
    outage.exported("collector.example");
    let lines: Vec<Value> = String::from_utf8(buffer.0.lock().unwrap().clone())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    // Batches 1, 2, 4 and 8 of ten are said, then the recovery, once.
    let said: Vec<(&str, &str, u64)> = lines
        .iter()
        .map(|line| {
            (
                line["level"].as_str().unwrap(),
                line["message"].as_str().unwrap(),
                line["failed_batches"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        said,
        vec![
            ("WARN", "Telemetry export failed", 1),
            ("WARN", "Telemetry export failed", 2),
            ("WARN", "Telemetry export failed", 4),
            ("WARN", "Telemetry export failed", 8),
            ("INFO", "Telemetry export recovered", 10),
        ]
    );
    assert_eq!(lines[0]["endpoint_host"], "collector.example");
    assert_eq!(lines[0]["reason"], "the collector answered 503");
    assert_eq!(lines[0]["dropped_spans"], 32);
    assert_eq!(lines[4]["dropped_spans"], 292);
    assert_eq!(outage.failed_batches(), 0);
}

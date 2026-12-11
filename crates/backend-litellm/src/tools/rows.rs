use serde::Serialize;
use serde_json::{Value, json};

#[derive(Debug, Serialize)]
pub(super) struct DailyRow {
    date: String,
    pub(super) spend: f64,
    pub(super) total_tokens: i64,
    prompt_tokens: i64,
    completion_tokens: i64,
    pub(super) request_count: i64,
    by_model: serde_json::Map<String, Value>,
}

pub(super) fn row_date(row: &Value) -> Option<String> {
    let raw = row
        .get("startTime")
        .or_else(|| row.get("start_time"))
        .or_else(|| row.get("request_time"))
        .and_then(|v| v.as_str())?;
    if raw.is_empty() {
        return None;
    }
    let normalized = raw.replace('Z', "+00:00");
    if let Ok(ts) = normalized.parse::<jiff::Timestamp>() {
        return Some(ts.to_zoned(jiff::tz::TimeZone::UTC).date().to_string());
    }
    // `get` returns None instead of panicking when byte 10 splits a character.
    raw.get(..10).map(str::to_string)
}

pub(super) fn row_spend(row: &Value) -> f64 {
    for k in ["spend", "cost", "response_cost"] {
        if let Some(v) = row.get(k).and_then(|v| v.as_f64()) {
            return v;
        }
    }
    0.0
}

pub(super) fn row_tokens(row: &Value, k: &str) -> i64 {
    row.get(k).and_then(|v| v.as_i64()).unwrap_or(0)
}

pub(super) fn row_model(row: &Value) -> String {
    row.get("model")
        .or_else(|| row.get("model_id"))
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string()
}

pub(super) fn row_session_id(row: &Value) -> Option<String> {
    if let Some(s) = row.get("session_id").and_then(|v| v.as_str())
        && !s.is_empty()
    {
        return Some(s.to_string());
    }
    let meta = row.get("metadata").and_then(|v| v.as_object())?;
    meta.get("session_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(String::from)
}

pub(super) fn aggregate_daily(rows: &[Value]) -> (Vec<DailyRow>, usize) {
    use std::collections::HashMap;
    let mut buckets: HashMap<String, DailyRow> = HashMap::new();
    let mut skipped = 0usize;
    for r in rows {
        let Some(d) = row_date(r) else {
            skipped += 1;
            continue;
        };
        let entry = buckets.entry(d.clone()).or_insert(DailyRow {
            date: d,
            spend: 0.0,
            total_tokens: 0,
            prompt_tokens: 0,
            completion_tokens: 0,
            request_count: 0,
            by_model: serde_json::Map::new(),
        });
        let s = row_spend(r);
        entry.spend += s;
        entry.total_tokens += row_tokens(r, "total_tokens");
        entry.prompt_tokens += row_tokens(r, "prompt_tokens");
        entry.completion_tokens += row_tokens(r, "completion_tokens");
        entry.request_count += 1;
        let model = row_model(r);
        let cur = entry
            .by_model
            .get(&model)
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        entry.by_model.insert(model, json!(round6(cur + s)));
    }
    let mut out: Vec<DailyRow> = buckets.into_values().collect();
    out.sort_by(|a, b| a.date.cmp(&b.date));
    for d in &mut out {
        d.spend = round6(d.spend);
    }
    (out, skipped)
}

pub(super) fn round6(v: f64) -> f64 {
    (v * 1_000_000.0).round() / 1_000_000.0
}

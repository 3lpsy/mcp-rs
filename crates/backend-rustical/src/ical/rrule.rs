use mcp_backend_shared::errors::tool_invalid;
use rmcp::ErrorData;

const KEYS: [&str; 14] = [
    "FREQ",
    "UNTIL",
    "COUNT",
    "INTERVAL",
    "BYSECOND",
    "BYMINUTE",
    "BYHOUR",
    "BYDAY",
    "BYMONTHDAY",
    "BYYEARDAY",
    "BYWEEKNO",
    "BYMONTH",
    "BYSETPOS",
    "WKST",
];
const FREQS: [&str; 5] = ["HOURLY", "DAILY", "WEEKLY", "MONTHLY", "YEARLY"];

/// Checks an RRULE's shape; Rustical validates the semantics. Sub-hourly rules are refused.
pub(crate) fn rrule(value: &str) -> Result<String, ErrorData> {
    let value = value.trim().to_ascii_uppercase();
    let value = value.strip_prefix("RRULE:").unwrap_or(&value).to_owned();
    let bad = |why: &str| tool_invalid(format!("invalid rrule: {why}"));
    if value.is_empty() || value.len() > 512 {
        return Err(bad("expected 1 to 512 characters"));
    }
    let mut freq = None;
    let mut seen = Vec::new();
    for part in value.split(';') {
        let (key, val) = part
            .split_once('=')
            .ok_or_else(|| bad("expected KEY=VALUE parts"))?;
        if !KEYS.contains(&key) || seen.contains(&key) {
            return Err(bad(&format!("unknown or repeated part {key}")));
        }
        seen.push(key);
        if val.is_empty()
            || !val
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b",+-".contains(&b))
        {
            return Err(bad(&format!("invalid value for {key}")));
        }
        if key == "FREQ" {
            freq = Some(val);
        }
    }
    match freq {
        Some(f) if FREQS.contains(&f) => Ok(value),
        Some(_) => Err(bad("FREQ must be HOURLY, DAILY, WEEKLY, MONTHLY or YEARLY")),
        None => Err(bad("FREQ is required")),
    }
}

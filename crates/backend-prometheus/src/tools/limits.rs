use super::client::{PromError, err_validation};
use crate::server::Config;
use crate::validate;
use serde_json::Value;
use std::sync::Arc;

/// Input-length caps checked before dispatch, so one `check_str_len` call covers each
/// tool's caller-supplied strings.
pub(super) const MAX_QUERY_CHARS: usize = 8192;

const MAX_MATCH_SELECTOR_CHARS: usize = 4096;

const MAX_MATCH_LIST_LEN: usize = 32;

pub(super) const MAX_METRIC_CHARS: usize = 512;

pub(super) const MAX_MATCH_TARGET_CHARS: usize = 2048;

pub(super) fn check_str_len(s: &str, label: &str, max: usize) -> Result<(), PromError> {
    if s.len() > max {
        return Err(err_validation(format!(
            "{label} too long: {} > {max}",
            s.len()
        )));
    }
    Ok(())
}

pub(super) fn check_match_selectors(items: &[String]) -> Result<(), PromError> {
    if items.len() > MAX_MATCH_LIST_LEN {
        return Err(err_validation(format!(
            "match list too long: {} > {MAX_MATCH_LIST_LEN}",
            items.len()
        )));
    }
    for (i, m) in items.iter().enumerate() {
        if m.is_empty() {
            return Err(err_validation(format!("match[{i}] must be non-empty")));
        }
        check_str_len(m, &format!("match[{i}]"), MAX_MATCH_SELECTOR_CHARS)?;
    }
    Ok(())
}

const METADATA_DEFAULT: usize = 300;

pub(super) fn capped_query_timeout(cfg: &Arc<Config>, caller: Option<&str>) -> String {
    match caller {
        None => cfg.query_timeout.clone(),
        Some(c) => match validate::duration_seconds(c) {
            Ok(sec) if sec <= cfg.query_timeout_sec => c.to_string(),
            _ => cfg.query_timeout.clone(),
        },
    }
}

pub(super) fn capped_limit(cfg: &Arc<Config>, caller: Option<usize>) -> usize {
    cfg.max_series.min(caller.unwrap_or(cfg.max_series))
}

pub(super) fn capped_metadata_limit(cfg: &Arc<Config>, caller: Option<usize>) -> usize {
    let base = caller.unwrap_or(METADATA_DEFAULT);
    base.min(cfg.max_series)
}

pub(super) fn truncate_list(items: &mut Vec<Value>, cap: usize) -> bool {
    if items.len() > cap {
        items.truncate(cap);
        true
    } else {
        false
    }
}

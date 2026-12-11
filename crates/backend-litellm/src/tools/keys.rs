use super::client::get_json;
use crate::scope::is_member_constant_time;
use crate::server::Config;
use futures::future::join_all;
use mcp_backend_shared::errors::tool_invalid;
use mcp_backend_shared::json_result;
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetKeyInfoArgs {
    #[serde(default)]
    pub key_hash: Option<String>,
}

#[derive(Debug, Serialize)]
struct MyKey {
    key_hash: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    key_alias: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    spend: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_budget: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    models: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Serialize)]
struct KeyInfo {
    key_hash: String,
    key_alias: Option<String>,
    spend: Option<f64>,
    max_budget: Option<f64>,
    models: Option<Vec<String>>,
    tpm_limit: Option<i64>,
    rpm_limit: Option<i64>,
    budget_duration: Option<String>,
    created_at: Option<String>,
    expires: Option<String>,
}

fn validate_hash(allowlist: &HashSet<String>, key_hash: &str) -> Result<String, ErrorData> {
    if allowlist.is_empty() {
        return Err(tool_invalid(
            "No LiteLLM key hashes are bound to this MCP bearer. Ask your admin to add your key's hash to the MCP key-hash map.",
        ));
    }
    let kh = key_hash.trim().to_lowercase();
    if kh.len() != 64 || !kh.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
        return Err(tool_invalid(format!(
            "key_hash must be 64-char lowercase hex, got {key_hash:?}"
        )));
    }
    if !is_member_constant_time(allowlist, &kh) {
        return Err(tool_invalid("key_hash not in this MCP bearer's allowlist"));
    }
    Ok(kh)
}

pub(super) fn resolve_hash(
    allowlist: &HashSet<String>,
    key_hash: Option<&str>,
) -> Result<String, ErrorData> {
    if let Some(h) = key_hash {
        return validate_hash(allowlist, h);
    }
    if allowlist.is_empty() {
        return Err(tool_invalid(
            "No LiteLLM key hashes are bound to this MCP bearer. Ask your admin to add your key's hash to the MCP key-hash map.",
        ));
    }
    if allowlist.len() > 1 {
        return Err(tool_invalid(format!(
            "Multiple key hashes in allowlist ({}). Call `list_my_keys` and pass one as `key_hash`.",
            allowlist.len()
        )));
    }
    Ok(allowlist.iter().next().cloned().unwrap())
}

fn unwrap_info(v: &Value) -> Option<&Value> {
    let obj = v.as_object()?;
    obj.get("info")
        .and_then(|i| i.as_object().map(|_| obj.get("info").unwrap()))
        .or(Some(v))
}

fn key_info_from(kh: &str, info: &Value) -> KeyInfo {
    let pick_str = |k: &str| info.get(k).and_then(|v| v.as_str()).map(String::from);
    let pick_f64 = |k: &str| info.get(k).and_then(|v| v.as_f64());
    let pick_i64 = |k: &str| info.get(k).and_then(|v| v.as_i64());
    let pick_models = || {
        info.get("models").and_then(|v| v.as_array()).map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect::<Vec<_>>()
        })
    };
    KeyInfo {
        key_hash: kh.into(),
        key_alias: pick_str("key_alias"),
        spend: pick_f64("spend"),
        max_budget: pick_f64("max_budget"),
        models: pick_models(),
        tpm_limit: pick_i64("tpm_limit"),
        rpm_limit: pick_i64("rpm_limit"),
        budget_duration: pick_str("budget_duration"),
        created_at: pick_str("created_at"),
        expires: pick_str("expires"),
    }
}

/// The bare message of an rmcp `ErrorData`, the shape of `list_my_keys` per-entry errors.
fn error_message(e: &ErrorData) -> String {
    e.message.to_string()
}

pub async fn list_my_keys(
    cfg: &Arc<Config>,
    allowlist: Arc<HashSet<String>>,
) -> Result<CallToolResult, ErrorData> {
    if allowlist.is_empty() {
        return json_result(&json!({ "keys": [] }));
    }
    let mut hashes: Vec<String> = allowlist.iter().cloned().collect();
    hashes.sort();
    let futs = hashes.into_iter().map(|h| {
        let cfg = cfg.clone();
        async move {
            (
                h.clone(),
                get_json(&cfg, "/key/info", &[("key".into(), h)]).await,
            )
        }
    });
    let results = join_all(futs).await;
    let keys: Vec<MyKey> = results
        .into_iter()
        .map(|(h, r)| match r {
            Ok(data) => {
                let info = match unwrap_info(&data) {
                    Some(i) => i,
                    None => {
                        return MyKey {
                            key_hash: h,
                            key_alias: None,
                            spend: None,
                            max_budget: None,
                            models: None,
                            error: Some("unexpected /key/info shape".into()),
                        };
                    }
                };
                MyKey {
                    key_hash: h,
                    key_alias: info
                        .get("key_alias")
                        .and_then(|v| v.as_str())
                        .map(String::from),
                    spend: info.get("spend").and_then(|v| v.as_f64()),
                    max_budget: info.get("max_budget").and_then(|v| v.as_f64()),
                    models: info.get("models").and_then(|v| v.as_array()).map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect()
                    }),
                    error: None,
                }
            }
            Err(e) => MyKey {
                key_hash: h,
                key_alias: None,
                spend: None,
                max_budget: None,
                models: None,
                error: Some(error_message(&e)),
            },
        })
        .collect();
    json_result(&json!({ "keys": keys }))
}

pub async fn get_key_info(
    cfg: &Arc<Config>,
    allowlist: Arc<HashSet<String>>,
    args: GetKeyInfoArgs,
) -> Result<CallToolResult, ErrorData> {
    let kh = resolve_hash(&allowlist, args.key_hash.as_deref())?;
    let data = get_json(cfg, "/key/info", &[("key".into(), kh.clone())]).await?;
    let info = unwrap_info(&data)
        .ok_or_else(|| tool_invalid("LiteLLM /key/info returned unexpected shape"))?;
    json_result(&key_info_from(&kh, info))
}

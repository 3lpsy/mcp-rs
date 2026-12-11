use super::client::{PromError, err_validation, get_api, json_err};
use crate::server::Config;
use mcp_backend_shared::json_result;
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetRulesArgs {
    #[serde(default)]
    pub rule_type: Option<String>,
}

pub async fn get_rules(cfg: &Arc<Config>, args: GetRulesArgs) -> Result<CallToolResult, ErrorData> {
    let mut params: Vec<(String, String)> = Vec::new();
    if let Some(t) = args.rule_type.as_deref() {
        if !matches!(t, "alert" | "record") {
            return json_err(&err_validation(format!("invalid rule_type: {t:?}")));
        }
        params.push(("type".into(), t.into()));
    }
    let res = get_api(cfg, "/api/v1/rules", &params).await;
    let ok = match res {
        Ok(r) => r,
        Err(e) => return json_err(&e),
    };
    let groups = match ok.data {
        Value::Object(mut o) => o.remove("groups").unwrap_or(Value::Array(Vec::new())),
        _ => {
            return json_err(&PromError {
                error: "unexpected /rules shape".into(),
                error_type: "upstream_json",
                status: None,
                warnings: ok.warnings,
            });
        }
    };
    json_result(&json!({ "groups": groups }))
}

pub async fn get_alerts(cfg: &Arc<Config>) -> Result<CallToolResult, ErrorData> {
    let res = get_api(cfg, "/api/v1/alerts", &[]).await;
    let ok = match res {
        Ok(r) => r,
        Err(e) => return json_err(&e),
    };
    let alerts = match ok.data {
        Value::Object(mut o) => o.remove("alerts").unwrap_or(Value::Array(Vec::new())),
        _ => return json_err(&err_validation("unexpected /alerts shape")),
    };
    json_result(&json!({ "alerts": alerts }))
}

pub async fn get_alertmanagers(cfg: &Arc<Config>) -> Result<CallToolResult, ErrorData> {
    let res = get_api(cfg, "/api/v1/alertmanagers", &[]).await;
    let ok = match res {
        Ok(r) => r,
        Err(e) => return json_err(&e),
    };
    let obj = match ok.data {
        Value::Object(o) => o,
        _ => return json_err(&err_validation("unexpected /alertmanagers shape")),
    };
    json_result(&json!({
        "active": obj.get("activeAlertmanagers").cloned().unwrap_or(Value::Array(Vec::new())),
        "dropped": obj.get("droppedAlertmanagers").cloned().unwrap_or(Value::Array(Vec::new())),
    }))
}

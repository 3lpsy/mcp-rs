use super::events::{event_to_summary, list_events, newest_first};
use super::request::{check_ns, k8s_call};
use super::summary::{pod_summary, pod_to_value};
use crate::redact::redact_pod;
use crate::server::Config;
use k8s_openapi::api::core::v1::Pod;
use kube::api::{Api, ListParams};
use mcp_backend_shared::json_result;
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PodsListArgs {
    pub namespace: String,
    #[serde(default)]
    pub label_selector: Option<String>,
    #[serde(default)]
    pub field_selector: Option<String>,
    #[serde(default = "default_detail")]
    pub detail: String,
}

fn default_detail() -> String {
    "summary".into()
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PodsGetArgs {
    pub name: String,
    pub namespace: String,
    #[serde(default = "default_detail")]
    pub detail: String,
    #[serde(default)]
    pub reveal_env: bool,
}

pub async fn pods_list(cfg: &Arc<Config>, args: PodsListArgs) -> Result<CallToolResult, ErrorData> {
    check_ns(cfg, &args.namespace)?;
    let api: Api<Pod> = Api::namespaced(cfg.client.clone(), &args.namespace);
    let mut params = ListParams::default().limit((cfg.max_pods + 1) as u32);
    if let Some(l) = args.label_selector {
        params = params.labels(&l);
    }
    if let Some(f) = args.field_selector {
        params = params.fields(&f);
    }
    let list = k8s_call(
        cfg,
        &format!("list pods in {}", args.namespace),
        api.list(&params),
    )
    .await?;
    let mut items: Vec<Pod> = list.items;
    let truncated = items.len() > cfg.max_pods;
    items.truncate(cfg.max_pods);

    let want_full = args.detail == "full";
    if want_full {
        let mut out: Vec<Value> = Vec::with_capacity(items.len());
        for p in &items {
            let mut v = pod_to_value(p);
            redact_pod(&mut v, false);
            out.push(v);
        }
        return json_result(&json!({
            "namespace": args.namespace,
            "items": out,
            "item_count": out.len(),
            "truncated": truncated,
        }));
    }
    let summaries: Vec<Value> = items.iter().map(pod_summary).collect();
    json_result(&json!({
        "namespace": args.namespace,
        "items": summaries,
        "item_count": summaries.len(),
        "truncated": truncated,
    }))
}

pub async fn pods_get(cfg: &Arc<Config>, args: PodsGetArgs) -> Result<CallToolResult, ErrorData> {
    check_ns(cfg, &args.namespace)?;
    let api: Api<Pod> = Api::namespaced(cfg.client.clone(), &args.namespace);
    let pod = k8s_call(
        cfg,
        &format!("get pod {}/{}", args.namespace, args.name),
        api.get(&args.name),
    )
    .await?;

    if args.detail == "full" {
        let mut v = pod_to_value(&pod);
        redact_pod(&mut v, args.reveal_env && cfg.allow_reveal_env);
        return json_result(&v);
    }

    let mut summary = pod_summary(&pod);

    // A pod's events list oldest first, so all are read and the newest ten kept.
    let selector = format!("involvedObject.name={}", args.name);
    let mut recent = list_events(cfg, &args.namespace, &selector, "list pod events")
        .await
        .map(|(events, _)| events.iter().map(event_to_summary).collect::<Vec<_>>())
        .unwrap_or_default();
    newest_first(&mut recent);
    recent.truncate(10);

    if let Some(obj) = summary.as_object_mut() {
        obj.insert("events_recent".into(), Value::Array(recent));
        // Add conditions trimmed.
        if let Some(conds) = pod.status.as_ref().and_then(|s| s.conditions.as_ref()) {
            let trimmed: Vec<Value> = conds
                .iter()
                .map(|c| {
                    json!({
                        "type": c.type_,
                        "status": c.status,
                        "reason": c.reason.clone(),
                    })
                })
                .collect();
            obj.insert("conditions".into(), Value::Array(trimmed));
        }
        if let Some(spec) = pod.spec.as_ref() {
            obj.insert(
                "service_account".into(),
                json!(spec.service_account_name.clone()),
            );
            obj.insert(
                "volumes".into(),
                json!(
                    spec.volumes
                        .as_ref()
                        .map(|v| v.iter().map(|x| x.name.clone()).collect::<Vec<_>>())
                        .unwrap_or_default()
                ),
            );
        }
        if let Some(status) = pod.status.as_ref() {
            obj.insert("qos_class".into(), json!(status.qos_class.clone()));
            obj.insert("host_ip".into(), json!(status.host_ip.clone()));
            obj.insert(
                "start_time".into(),
                json!(status.start_time.as_ref().map(|t| t.0.to_string())),
            );
        }
    }

    json_result(&summary)
}

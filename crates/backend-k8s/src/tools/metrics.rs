use super::request::{KubeFailure, answered, check_ns};
use crate::qty::{parse_cpu_millicores, parse_memory_bytes};
use crate::server::Config;
use kube::api::{Api, DynamicObject, GroupVersionKind, ListParams};
use kube::core::{ApiResource, GroupVersionResource};
use mcp_backend_shared::errors::tool_invalid;
use mcp_backend_shared::json_result;
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PodsTopArgs {
    #[serde(default)]
    pub namespace: Option<String>,
    #[serde(default = "default_sort")]
    pub sort_by: String,
    #[serde(default)]
    pub limit: Option<usize>,
}

fn default_sort() -> String {
    "cpu".into()
}

pub async fn pods_top(cfg: &Arc<Config>, args: PodsTopArgs) -> Result<CallToolResult, ErrorData> {
    if let Some(ns) = args.namespace.as_deref() {
        check_ns(cfg, ns)?;
    }
    let gvk = GroupVersionKind::gvk("metrics.k8s.io", "v1beta1", "PodMetrics");
    let gvr = GroupVersionResource::gvr("metrics.k8s.io", "v1beta1", "pods");
    let ar = ApiResource::from_gvk_with_plural(&gvk, "pods");

    let api: Api<DynamicObject> = match args.namespace.as_deref() {
        Some(ns) => Api::namespaced_with(cfg.client.clone(), ns, &ar),
        None => Api::all_with(cfg.client.clone(), &ar),
    };

    let list = match answered(cfg.api_timeout, api.list(&ListParams::default())).await {
        Ok(list) => list,
        Err(KubeFailure::Refused(kube::Error::Api(status)))
            if status.code == 503 || status.code == 404 =>
        {
            return Err(tool_invalid(
                "metrics-server unavailable (metrics.k8s.io API not registered)",
            ));
        }
        Err(failure) => return Err(failure.describe("list pod metrics")),
    };

    let _ = gvr; // suppress unused

    let mut metrics: Vec<Value> = Vec::new();
    for item in list.items {
        let raw = serde_json::to_value(&item).unwrap_or(Value::Null);
        let meta = item.metadata;
        let ns = meta.namespace.clone().unwrap_or_default();
        let name = meta.name.clone().unwrap_or_default();
        if ns.is_empty() || name.is_empty() {
            continue;
        }
        if args.namespace.is_none() && !cfg.allowed_ns.contains(&ns) {
            continue;
        }
        let containers_arr = raw
            .get("containers")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let mut containers_out: Vec<Value> = Vec::new();
        let mut total_cpu = 0i64;
        let mut total_mem = 0i64;
        for c in containers_arr {
            let cname = c
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("?")
                .to_string();
            let usage = c
                .get("usage")
                .and_then(|v| v.as_object())
                .cloned()
                .unwrap_or_default();
            let cpu_str = usage.get("cpu").and_then(|v| v.as_str()).unwrap_or("0");
            let mem_str = usage.get("memory").and_then(|v| v.as_str()).unwrap_or("0");
            let cpu = match parse_cpu_millicores(cpu_str) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let mem = match parse_memory_bytes(mem_str) {
                Ok(v) => v,
                Err(_) => continue,
            };
            containers_out.push(json!({
                "name": cname,
                "cpu_millicores": cpu,
                "memory_bytes": mem,
            }));
            total_cpu += cpu;
            total_mem += mem;
        }
        metrics.push(json!({
            "namespace": ns,
            "name": name,
            "containers": containers_out,
            "total_cpu_millicores": total_cpu,
            "total_memory_bytes": total_mem,
        }));
    }

    metrics.sort_by(|a, b| match args.sort_by.as_str() {
        "memory" => b
            .get("total_memory_bytes")
            .and_then(Value::as_i64)
            .cmp(&a.get("total_memory_bytes").and_then(Value::as_i64)),
        "name" => {
            let an = (
                a.get("namespace").and_then(Value::as_str).unwrap_or(""),
                a.get("name").and_then(Value::as_str).unwrap_or(""),
            );
            let bn = (
                b.get("namespace").and_then(Value::as_str).unwrap_or(""),
                b.get("name").and_then(Value::as_str).unwrap_or(""),
            );
            an.cmp(&bn)
        }
        _ => b
            .get("total_cpu_millicores")
            .and_then(Value::as_i64)
            .cmp(&a.get("total_cpu_millicores").and_then(Value::as_i64)),
    });

    let cap = match args.limit {
        Some(l) => l.min(cfg.max_pods),
        None => cfg.max_pods,
    };
    let truncated = metrics.len() > cap;
    metrics.truncate(cap);

    json_result(&json!({
        "items": metrics,
        "item_count": metrics.len(),
        "truncated": truncated,
    }))
}

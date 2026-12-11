use super::request::{check_ns, k8s_call};
use crate::server::Config;
use k8s_openapi::api::core::v1::Pod;
use kube::api::{Api, LogParams};
use mcp_backend_shared::errors::tool_invalid;
use mcp_backend_shared::json_result;
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PodsLogArgs {
    pub name: String,
    pub namespace: String,
    #[serde(default)]
    pub container: Option<String>,
    #[serde(default = "default_tail_lines")]
    pub tail_lines: i64,
    #[serde(default)]
    pub since_seconds: Option<i64>,
    #[serde(default)]
    pub previous: bool,
}

fn default_tail_lines() -> i64 {
    100
}

pub async fn pods_log(cfg: &Arc<Config>, args: PodsLogArgs) -> Result<CallToolResult, ErrorData> {
    check_ns(cfg, &args.namespace)?;
    let api: Api<Pod> = Api::namespaced(cfg.client.clone(), &args.namespace);
    let capped_tail = args.tail_lines.min(cfg.max_log_tail_lines as i64);

    let container = if let Some(c) = args.container.clone() {
        c
    } else {
        let pod = k8s_call(
            cfg,
            &format!("get pod {}/{}", args.namespace, args.name),
            api.get(&args.name),
        )
        .await?;
        let names: Vec<String> = pod
            .spec
            .as_ref()
            .map(|s| s.containers.iter().map(|c| c.name.clone()).collect())
            .unwrap_or_default();
        if names.len() > 1 {
            return Err(tool_invalid(format!(
                "pod {}/{} has multiple containers; pass container=, choices: {:?}",
                args.namespace, args.name, names
            )));
        }
        names.into_iter().next().unwrap_or_else(|| "?".into())
    };

    let mut lp = LogParams {
        container: Some(container.clone()),
        tail_lines: Some(capped_tail),
        previous: args.previous,
        ..Default::default()
    };
    if let Some(s) = args.since_seconds {
        lp.since_seconds = Some(s);
    }
    // A container that never started has no logs; the API's 400 and its reason pass through
    // `map_kube_err`. `previous` reads a terminated container's last logs.
    let body = k8s_call(
        cfg,
        &format!("logs {}/{}", args.namespace, args.name),
        api.logs(&args.name, &lp),
    )
    .await?;

    let bytes = body.as_bytes();
    let mut truncated_head = false;
    let body = if bytes.len() > cfg.max_log_bytes {
        truncated_head = true;
        let start = bytes.len() - cfg.max_log_bytes;
        let mut s = &bytes[start..];
        // align to newline
        if let Some(pos) = s.iter().position(|b| *b == b'\n') {
            s = &s[pos + 1..];
        }
        String::from_utf8_lossy(s).to_string()
    } else {
        body
    };

    let returned_lines = body.lines().count();

    json_result(&json!({
        "name": args.name,
        "namespace": args.namespace,
        "container": container,
        "tail_lines": capped_tail,
        "returned_lines": returned_lines,
        "truncated_head": truncated_head,
        "log": body,
    }))
}

use k8s_openapi::api::core::v1::Pod;
use serde_json::{Value, json};

pub(super) fn pod_summary(pod: &Pod) -> Value {
    let meta = &pod.metadata;
    let spec = pod.spec.as_ref();
    let status = pod.status.as_ref();
    let cstats: std::collections::HashMap<&str, _> = status
        .and_then(|s| s.container_statuses.as_ref())
        .map(|v| v.iter().map(|s| (s.name.as_str(), s)).collect())
        .unwrap_or_default();
    let istats: std::collections::HashMap<&str, _> = status
        .and_then(|s| s.init_container_statuses.as_ref())
        .map(|v| v.iter().map(|s| (s.name.as_str(), s)).collect())
        .unwrap_or_default();

    let containers: Vec<Value> = spec
        .map(|s| {
            s.containers
                .iter()
                .map(|c| {
                    let st = cstats.get(c.name.as_str());
                    container_summary(c, st.copied())
                })
                .collect()
        })
        .unwrap_or_default();

    let init_containers: Vec<Value> = spec
        .and_then(|s| s.init_containers.as_ref())
        .map(|init| {
            init.iter()
                .map(|c| {
                    let st = istats.get(c.name.as_str());
                    container_summary(c, st.copied())
                })
                .collect()
        })
        .unwrap_or_default();

    let ready_count = containers
        .iter()
        .filter(|c| c.get("ready").and_then(Value::as_bool).unwrap_or(false))
        .count();
    let total = containers.len();
    let restarts: i64 = containers
        .iter()
        .map(|c| c.get("restart_count").and_then(Value::as_i64).unwrap_or(0))
        .sum();

    let age = meta
        .creation_timestamp
        .as_ref()
        .map(format_age)
        .unwrap_or_else(|| "?".into());

    json!({
        "name": meta.name.clone().unwrap_or_else(|| "?".into()),
        "namespace": meta.namespace.clone().unwrap_or_else(|| "?".into()),
        "phase": status.and_then(|s| s.phase.clone()).unwrap_or_else(|| "Unknown".into()),
        "ready": format!("{ready_count}/{total}"),
        "restarts": restarts,
        "node": spec.and_then(|s| s.node_name.clone()),
        "pod_ip": status.and_then(|s| s.pod_ip.clone()),
        "age": age,
        "containers": containers,
        "init_containers": init_containers,
    })
}

fn container_summary(
    c: &k8s_openapi::api::core::v1::Container,
    status: Option<&k8s_openapi::api::core::v1::ContainerStatus>,
) -> Value {
    let env_names: Vec<String> = c
        .env
        .as_ref()
        .map(|e| e.iter().map(|x| x.name.clone()).collect())
        .unwrap_or_default();
    let (state_label, state_reason) = match status.and_then(|s| s.state.as_ref()) {
        Some(s) => {
            if s.running.is_some() {
                ("running", None)
            } else if let Some(w) = &s.waiting {
                ("waiting", w.reason.clone())
            } else if let Some(t) = &s.terminated {
                ("terminated", t.reason.clone())
            } else {
                ("unknown", None)
            }
        }
        None => ("unknown", None),
    };
    json!({
        "name": c.name,
        "image": c.image.clone().unwrap_or_else(|| "?".into()),
        "ready": status.map(|s| s.ready).unwrap_or(false),
        "restart_count": status.map(|s| s.restart_count).unwrap_or(0),
        "state": state_label,
        "state_reason": state_reason,
        "env_names": env_names,
        "env_redacted": true,
    })
}

fn format_age(t: &k8s_openapi::apimachinery::pkg::apis::meta::v1::Time) -> String {
    let secs_ago = (jiff::Timestamp::now().as_second() - t.0.as_second()).max(0);
    if secs_ago < 60 {
        format!("{secs_ago}s")
    } else if secs_ago < 3600 {
        format!("{}m", secs_ago / 60)
    } else if secs_ago < 86400 {
        format!("{}h", secs_ago / 3600)
    } else {
        format!("{}d", secs_ago / 86400)
    }
}

pub(super) fn pod_to_value(pod: &Pod) -> Value {
    serde_json::to_value(pod).unwrap_or(Value::Null)
}

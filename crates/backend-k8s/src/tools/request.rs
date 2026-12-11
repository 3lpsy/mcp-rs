use crate::server::Config;
use mcp_backend_shared::errors::{tool_internal, tool_invalid};
use mcp_trace_context::{Operation, Unit};
use rmcp::ErrorData;
use std::sync::Arc;

pub(super) fn check_ns(cfg: &Arc<Config>, ns: &str) -> Result<(), ErrorData> {
    if !cfg.allowed_ns.contains(ns) {
        Err(tool_invalid(format!("namespace not allowed: {ns:?}")))
    } else {
        Ok(())
    }
}

pub(super) fn map_kube_err(e: kube::Error, what: &str) -> ErrorData {
    match &e {
        kube::Error::Api(api) => match api.code {
            403 => tool_invalid(format!("forbidden: {what}")),
            404 => tool_invalid(format!("not found: {what}")),
            503 => tool_invalid(format!("unavailable: {what}: {}", api.reason)),
            400 | 422 => tool_invalid(format!("bad request: {what}: {}", api.message)),
            _ => tool_internal(format!("k8s error {}: {what}: {}", api.code, api.message)),
        },
        _ => tool_internal(format!("k8s error: {what}: {e}")),
    }
}

/// Why a kube call gave no value. Its text closes the unit's line, so it names no namespace,
/// resource or URL; `describe` adds what the tool asked for outside the unit.
#[derive(Debug)]
pub(super) enum KubeFailure {
    Timeout(std::time::Duration),
    Unreachable(kube::Error),
    Refused(kube::Error),
}

impl std::fmt::Display for KubeFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Timeout(_) => "the API server did not answer within the deadline",
            Self::Unreachable(_) => "the API server could not be reached",
            Self::Refused(_) => "the API server refused the request",
        })
    }
}

impl KubeFailure {
    /// The tool's error, which may name what it asked for.
    pub(super) fn describe(self, what: &str) -> ErrorData {
        match self {
            Self::Timeout(timeout) => tool_internal(format!(
                "k8s API timeout after {}s: {what} — request aborted (API server unreachable or the ServiceAccount token went stale; retry to re-establish)",
                timeout.as_secs()
            )),
            Self::Unreachable(error) | Self::Refused(error) => map_kube_err(error, what),
        }
    }
}

/// One kube call as a `kubernetes.request` unit under a hard deadline: a stalled connection or
/// an expired projected token would otherwise hang the tool. The next call reconnects.
pub(super) async fn answered<F, T>(timeout: std::time::Duration, fut: F) -> Result<T, KubeFailure>
where
    F: std::future::Future<Output = Result<T, kube::Error>>,
{
    let call = async {
        match tokio::time::timeout(timeout, fut).await {
            Err(_elapsed) => Err(KubeFailure::Timeout(timeout)),
            Ok(Err(kube::Error::Api(status))) => {
                // The reason is a machine code (`NotFound`); the message can name the object.
                mcp_trace_context::note_upstream_code(&status.reason);
                Err(KubeFailure::Refused(kube::Error::Api(status)))
            }
            Ok(Err(error)) => Err(KubeFailure::Unreachable(error)),
            Ok(Ok(value)) => Ok(value),
        }
    };
    Unit::new(Operation::KubernetesRequest)
        .with_backend("k8s")
        .run_result(call)
        .await
}

/// `answered` under the configured `api_timeout`, its failure as the tool's error. Wrap every
/// kube call.
pub(super) async fn k8s_call<F, T>(cfg: &Arc<Config>, what: &str, fut: F) -> Result<T, ErrorData>
where
    F: std::future::Future<Output = Result<T, kube::Error>>,
{
    answered(cfg.api_timeout, fut)
        .await
        .map_err(|failure| failure.describe(what))
}

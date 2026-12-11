use crate::server;
use mcp_backend_shared::Backend;
use std::sync::Arc;
use std::time::Duration;

/// Why the Kubernetes backend cannot start; `Invalid` names the broken rule, never the value.
#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    #[error("{0}")]
    Invalid(&'static str),
    #[error(transparent)]
    Kubeconfig(#[from] kube::config::KubeconfigError),
    #[error(transparent)]
    InCluster(#[from] kube::config::InClusterError),
    #[error(transparent)]
    Client(#[from] kube::Error),
}

pub async fn backend(opts: &mcp_config::Kubernetes) -> Result<Backend, SetupError> {
    let kubeconfig = if let Some(path) = &opts.kubeconfig_file {
        if !path.is_absolute() {
            return Err(SetupError::Invalid("kubeconfig_file must be absolute"));
        }
        kube::Config::from_custom_kubeconfig(
            kube::config::Kubeconfig::read_from(path)?,
            &Default::default(),
        )
        .await?
    } else {
        kube::Config::incluster()?
    };
    // The base URI is set deeper in the stack, so the host is read once from the config.
    let host: Arc<str> = kubeconfig
        .cluster_url
        .authority()
        .map_or("", |authority| authority.as_str())
        .into();
    let config = server::Config {
        client: kube::client::ClientBuilder::try_from(kubeconfig)?
            .with_layer(&tower::util::MapRequestLayer::new(
                move |request: http::Request<kube::client::Body>| continue_trace(&host, request),
            ))
            .with_layer(&tower::util::MapResponseLayer::new(note_answer))
            .build(),
        allowed_ns: opts.allowed_namespaces.iter().cloned().collect(),
        allow_reveal_env: opts.reveal_env,
        max_pods: opts.max_pods,
        max_events: opts.max_events,
        max_log_bytes: opts.max_log_bytes,
        max_log_tail_lines: opts.max_log_tail_lines,
        api_timeout: Duration::from_secs(opts.timeout_seconds as u64),
    };
    Ok(Backend::new(
        "k8s",
        server::definitions(),
        server::K8sServer::new(Arc::new(config)),
    ))
}

// The API server is the operator's and reads `traceparent` when its own tracing is on.
fn continue_trace(
    host: &str,
    mut request: http::Request<kube::client::Body>,
) -> http::Request<kube::client::Body> {
    mcp_trace_context::note_peer(host, None);
    if let Some(parent) = mcp_trace_context::traceparent().and_then(|value| value.parse().ok()) {
        request.headers_mut().insert("traceparent", parent);
    }
    request
}

// Every answer's status lands on the unit, a success included; a refusal is mapped later.
fn note_answer(
    response: http::Response<Box<kube::client::DynBody>>,
) -> http::Response<Box<kube::client::DynBody>> {
    mcp_trace_context::note_status(response.status().as_u16());
    response
}

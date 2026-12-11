use serde::Deserialize;

#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Kubernetes {
    pub enabled: bool,
    pub allowed_namespaces: Vec<String>,
    pub reveal_env: bool,
    pub kubeconfig_file: Option<std::path::PathBuf>,
    pub max_pods: usize,
    pub max_events: usize,
    pub max_log_bytes: usize,
    pub max_log_tail_lines: usize,
    pub timeout_seconds: usize,
}

impl Default for Kubernetes {
    fn default() -> Self {
        Self {
            enabled: false,
            allowed_namespaces: Vec::new(),
            reveal_env: false,
            kubeconfig_file: None,
            max_pods: 100,
            max_events: 200,
            max_log_bytes: 65536,
            max_log_tail_lines: 2000,
            timeout_seconds: 30,
        }
    }
}

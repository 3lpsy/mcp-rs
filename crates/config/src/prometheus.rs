use serde::Deserialize;

#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Prometheus {
    pub enabled: bool,
    pub url: String,
    pub username: Option<String>,
    pub password_file: Option<std::path::PathBuf>,
    pub token_file: Option<std::path::PathBuf>,
    pub organization: Option<String>,
    pub ca_file: Option<std::path::PathBuf>,
    pub timeout_seconds: usize,
    pub query_timeout: String,
    pub max_series: usize,
    pub max_response_bytes: usize,
    pub allow_config: bool,
}

impl Default for Prometheus {
    fn default() -> Self {
        Self {
            enabled: false,
            url: "".into(),
            username: None,
            password_file: None,
            token_file: None,
            organization: None,
            ca_file: None,
            timeout_seconds: 30,
            query_timeout: "30s".into(),
            max_series: 10000,
            max_response_bytes: 8388608,
            allow_config: false,
        }
    }
}

use serde::Deserialize;

#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OpenObserve {
    pub enabled: bool,
    pub url: String,
    pub organization: String,
    pub username: String,
    pub password_file: Option<std::path::PathBuf>,
    pub ca_file: Option<std::path::PathBuf>,
    pub timeout_seconds: usize,
    pub max_rows: usize,
    pub max_response_bytes: usize,
}

impl Default for OpenObserve {
    fn default() -> Self {
        Self {
            enabled: false,
            url: "".into(),
            organization: "default".into(),
            username: "".into(),
            password_file: None,
            ca_file: None,
            timeout_seconds: 60,
            max_rows: 1000,
            max_response_bytes: 8388608,
        }
    }
}

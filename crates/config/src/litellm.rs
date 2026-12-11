use serde::Deserialize;

#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LiteLlm {
    pub enabled: bool,
    pub url: String,
    pub master_key_file: Option<std::path::PathBuf>,
    pub timeout_seconds: usize,
    pub max_logs: usize,
    pub named_seed_grants_file: Option<std::path::PathBuf>,
    pub seed_grants_file: Option<std::path::PathBuf>,
    pub credential_grants_file: Option<std::path::PathBuf>,
}

impl Default for LiteLlm {
    fn default() -> Self {
        Self {
            enabled: false,
            url: "".into(),
            master_key_file: None,
            timeout_seconds: 60,
            max_logs: 2000,
            seed_grants_file: None,
            named_seed_grants_file: None,
            credential_grants_file: None,
        }
    }
}

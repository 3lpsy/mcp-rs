use serde::Deserialize;

#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rustical {
    pub enabled: bool,
    /// HTTPS origin users open in a browser; the server calls the same name.
    pub url: String,
    pub default_timezone: String,
    pub timeout_seconds: usize,
    pub max_results: usize,
    pub max_range_days: usize,
    pub max_response_bytes: usize,
}

impl Default for Rustical {
    fn default() -> Self {
        Self {
            enabled: false,
            url: "".into(),
            default_timezone: "UTC".into(),
            timeout_seconds: 30,
            max_results: 200,
            max_range_days: 366,
            max_response_bytes: 8388608,
        }
    }
}

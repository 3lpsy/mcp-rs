use serde::Deserialize;

#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Time {
    pub enabled: bool,
    pub default_timezone: String,
}

impl Default for Time {
    fn default() -> Self {
        Self {
            enabled: false,
            default_timezone: "UTC".into(),
        }
    }
}

use schemars::JsonSchema;
use serde::Deserialize;

pub fn default_limit() -> usize {
    100
}
pub fn default_type() -> String {
    "logs".into()
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StreamsArgs {
    pub organization: Option<String>,
    #[serde(default = "default_type")]
    pub stream_type: String,
    pub keyword: Option<String>,
    #[serde(default)]
    pub offset: u32,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SchemaArgs {
    pub organization: Option<String>,
    pub stream: String,
    #[serde(default = "default_type")]
    pub stream_type: String,
    pub keyword: Option<String>,
    #[serde(default)]
    pub offset: u32,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchArgs {
    pub organization: Option<String>,
    pub sql: String,
    #[serde(default = "default_type")]
    pub stream_type: String,
    /// Epoch microseconds; no gateway lookback restriction.
    pub start_time: i64,
    pub end_time: i64,
    #[serde(default)]
    pub offset: u32,
    #[serde(default = "default_limit")]
    pub limit: usize,
    #[serde(default)]
    pub track_total_hits: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValuesArgs {
    pub organization: Option<String>,
    pub stream: String,
    pub field: String,
    #[serde(default = "default_type")]
    pub stream_type: String,
    pub start_time: i64,
    pub end_time: i64,
    #[serde(default)]
    pub offset: u32,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AroundArgs {
    pub organization: Option<String>,
    pub stream: String,
    #[serde(default = "default_type")]
    pub stream_type: String,
    pub timestamp: i64,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MetricsQueryArgs {
    pub organization: Option<String>,
    pub query: String,
    /// Unix seconds; omit to use OpenObserve's current time.
    pub time: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MetricsRangeArgs {
    pub organization: Option<String>,
    pub query: String,
    /// Unix seconds, including fractional seconds.
    pub start: f64,
    pub end: f64,
    pub step: f64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MetricResource {
    Labels,
    LabelValues,
    Series,
    Metadata,
    FormatQuery,
    Exemplars,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MetricsMetadataArgs {
    pub organization: Option<String>,
    pub resource: MetricResource,
    pub label: Option<String>,
    pub query: Option<String>,
    pub metric: Option<String>,
    #[serde(default)]
    pub selectors: Vec<String>,
    pub start: Option<f64>,
    pub end: Option<f64>,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

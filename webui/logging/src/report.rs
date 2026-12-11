use serde_json::{Map, Value, json};

/// Where a failure came from: the server's answer, the network, this page's code, or a panic.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ErrorKind {
    Server,
    Transport,
    #[default]
    Local,
    Panic,
}

impl ErrorKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::Transport => "transport",
            Self::Local => "local",
            Self::Panic => "panic",
        }
    }
}

/// One failure as the loader's `rum_report_error` takes it; empty fields are left out. The loader
/// derives the route template and the fingerprint from the URL, and redacts before sending.
#[derive(Clone, Debug, Default)]
pub struct ClientError<'a> {
    pub kind: ErrorKind,
    /// The reporting module, such as `mcp_webui_provider_api::transport`.
    pub target: &'a str,
    pub message: &'a str,
    pub http_method: Option<&'a str>,
    pub http_status: Option<u16>,
    pub url: Option<&'a str>,
    /// The server's error body.
    pub server_error: Option<&'a str>,
    pub file: Option<&'a str>,
    pub line: Option<u32>,
    pub column: Option<u32>,
}

impl ClientError<'_> {
    /// The fields beside kind, target and source, as the loader's JSON object.
    pub fn fields(&self) -> Value {
        let mut fields = Map::new();
        let mut text = |name: &str, value: Option<&str>| {
            if let Some(value) = value.filter(|v| !v.is_empty()) {
                fields.insert(name.into(), value.into());
            }
        };
        text("http_method", self.http_method);
        text("url", self.url);
        text("server_error", self.server_error);
        if let Some(status) = self.http_status {
            fields.insert("http_status".into(), json!(status));
        }
        Value::Object(fields)
    }
}

/// Sends one error to monitoring; the loader drops it unless monitoring runs for a signed-in operator.
pub fn report_error(error: &ClientError<'_>) {
    #[cfg(target_arch = "wasm32")]
    crate::rum::rum_report_error(
        error.kind.name(),
        error.target,
        error.message,
        &error.fields().to_string(),
        error.file.unwrap_or_default(),
        error.line.unwrap_or_default(),
        error.column.unwrap_or_default(),
    );
    #[cfg(not(target_arch = "wasm32"))]
    let _ = error;
}

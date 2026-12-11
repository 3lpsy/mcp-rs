use crate::{HandlerError, error::ensure};
use axum::http::{HeaderMap, header};
use std::collections::BTreeMap;
pub(crate) struct Fields(BTreeMap<String, Vec<String>>);
impl Fields {
    pub fn form(headers: &HeaderMap, body: &[u8]) -> Result<Self, HandlerError> {
        ensure(
            headers
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.split(';').next())
                == Some("application/x-www-form-urlencoded"),
            "Expected a form",
        )?;
        Self::parse(body)
    }
    pub fn parse(body: &[u8]) -> Result<Self, HandlerError> {
        ensure(body.len() <= 16_384, "Form too large")?;
        let mut fields = BTreeMap::<String, Vec<String>>::new();
        for (k, v) in url::form_urlencoded::parse(body) {
            fields
                .entry(k.into_owned())
                .or_default()
                .push(v.into_owned());
        }
        Ok(Self(fields))
    }
    pub fn one(&self, name: &str) -> Result<&str, HandlerError> {
        self.optional(name)?
            .ok_or(HandlerError::Invalid("Missing field"))
    }
    pub fn optional(&self, name: &str) -> Result<Option<&str>, HandlerError> {
        match self.0.get(name).map(Vec::as_slice) {
            Some([v]) => Ok(Some(v)),
            None => Ok(None),
            _ => Err(HandlerError::Invalid("Repeated parameter")),
        }
    }
    pub fn repeated(&self, name: &str) -> &[String] {
        self.0.get(name).map(Vec::as_slice).unwrap_or(&[])
    }
}
pub(crate) fn duration(value: &str) -> Result<Option<i64>, HandlerError> {
    let days = match value {
        "1d" => 1,
        "7d" => 7,
        "90d" => 90,
        "forever" => return Ok(None),
        _ => return Err(HandlerError::Invalid("Invalid duration")),
    };
    Ok(Some(mcp_identity::unix_time() + days * 86_400))
}

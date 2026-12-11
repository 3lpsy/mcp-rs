use mcp_wire::RumConfigData;
use serde::Deserialize;
use std::{fs::File, io::Read, path::PathBuf};

#[derive(Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BrowserMonitoring {
    pub enabled: bool,
    pub organization_identifier: String,
    pub client_token_file: Option<PathBuf>,
    pub env: String,
}

/// Why the browser monitoring settings cannot be served; the text names the rule, never the value.
#[derive(Debug, thiserror::Error)]
pub enum RumError {
    #[error("{0}")]
    Invalid(&'static str),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

fn ensure(ok: bool, rule: &'static str) -> Result<(), RumError> {
    if ok {
        Ok(())
    } else {
        Err(RumError::Invalid(rule))
    }
}

impl BrowserMonitoring {
    /// Only the browser ingestion token is public. OTLP credentials remain server-side.
    pub fn public(&self) -> Result<RumConfigData, RumError> {
        if !self.enabled {
            return Ok(RumConfigData::default());
        }
        ensure(
            is_identifier(&self.organization_identifier, 64, b"_-"),
            "Invalid browser monitoring organization",
        )?;
        // The browser loader takes a lowercase name only, so a mixed-case one fails here, not silently there.
        ensure(
            is_identifier(&self.env, 64, b"_.-")
                && !self.env.starts_with(['_', '.', '-'])
                && !self.env.bytes().any(|c| c.is_ascii_uppercase()),
            "Invalid browser monitoring environment",
        )?;
        let path = self
            .client_token_file
            .as_ref()
            .filter(|p| p.is_absolute())
            .ok_or(RumError::Invalid(
                "Browser monitoring requires an absolute client_token_file",
            ))?;
        let mut value = String::new();
        File::open(path)?.take(4097).read_to_string(&mut value)?;
        ensure(value.len() <= 4096, "Browser ingestion token exceeds limit")?;
        let token = value.trim();
        ensure(
            is_identifier(token, 128, b"_-"),
            "Invalid browser ingestion token",
        )?;
        Ok(RumConfigData {
            enabled: true,
            organization_identifier: Some(self.organization_identifier.clone()),
            env: Some(self.env.clone()),
            client_token: Some(token.to_owned()),
            user_id: None,
        })
    }
}

fn is_identifier(value: &str, max: usize, punctuation: &[u8]) -> bool {
    !value.is_empty()
        && value.len() <= max
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || punctuation.contains(&c))
}

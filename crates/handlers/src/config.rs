use crate::{HandlerError, error::ensure};
use mcp_grants::Linker;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Arc,
};
use url::Url;

#[derive(Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicClient {
    pub id: String,
    pub name: String,
    pub redirect_uris: Vec<String>,
    #[serde(default = "default_rotate_refresh_tokens")]
    pub rotate_refresh_tokens: bool,
}

fn default_rotate_refresh_tokens() -> bool {
    true
}

impl PublicClient {
    pub(crate) fn refresh_rotation(&self) -> mcp_identity::RefreshRotation {
        if self.rotate_refresh_tokens {
            mcp_identity::RefreshRotation::Rotate
        } else {
            mcp_identity::RefreshRotation::Reuse
        }
    }
}
pub struct Config {
    pub public_origin: String,
    pub issuer: String,
    pub client_id_file: PathBuf,
    pub project_id_file: PathBuf,
    pub client_secret_file: PathBuf,
    pub operator_role: String,
    pub clients: Vec<PublicClient>,
    pub scopes: Vec<String>,
    /// Backends whose credentials link an upstream account and choose resources at consent.
    pub linkers: BTreeMap<String, Arc<dyn Linker>>,
}
pub(crate) struct Settings {
    pub origin: String,
    pub resources: mcp_identity::ResourceRoutes,
    pub issuer: Url,
    pub client_id: String,
    pub project: String,
    pub secret: String,
    pub role: String,
    pub clients: BTreeMap<String, PublicClient>,
    pub scopes: BTreeSet<String>,
    pub linkers: BTreeMap<String, Arc<dyn Linker>>,
}
impl Settings {
    pub(crate) fn scopes_for(&self, resource: &mcp_identity::Resource) -> BTreeSet<String> {
        match &resource.scope {
            Some(scope) => BTreeSet::from([scope.clone()]),
            None => self.scopes.clone(),
        }
    }
}
fn value(path: &Path) -> Result<String, HandlerError> {
    let file = std::fs::read_to_string(path)?;
    let s = file.trim();
    ensure(
        !s.is_empty() && s.len() <= 8192 && !s.chars().any(char::is_control),
        "Invalid OIDC credential file",
    )?;
    Ok(s.to_owned())
}
pub(crate) fn is_clean_url(url: &Url) -> bool {
    url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && url.host().is_some()
}
impl Config {
    pub(crate) fn validate(self) -> Result<Settings, HandlerError> {
        let origin = Url::parse(&self.public_origin)?;
        let issuer = Url::parse(&self.issuer)?;
        ensure(
            is_clean_url(&origin)
                && origin.scheme() == "https"
                && origin.path() == "/"
                && origin.query().is_none(),
            "Expected HTTPS origin",
        )?;
        ensure(
            is_clean_url(&issuer) && issuer.scheme() == "https" && issuer.query().is_none(),
            "Expected HTTPS issuer",
        )?;
        let project = value(&self.project_id_file)?;
        let client_id = value(&self.client_id_file)?;
        ensure(
            !self.operator_role.is_empty()
                && self.operator_role.len() <= 120
                && !self.operator_role.chars().any(char::is_whitespace),
            "Invalid operator role",
        )?;
        let mut clients = BTreeMap::new();
        for c in self.clients {
            ensure(
                !c.id.is_empty()
                    && c.id.len() <= 256
                    && !c.name.is_empty()
                    && c.name.len() <= 150
                    && !c.redirect_uris.is_empty(),
                "Invalid public client",
            )?;
            for uri in &c.redirect_uris {
                let url = Url::parse(uri)?;
                let loopback = matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"));
                ensure(
                    is_clean_url(&url)
                        && (url.scheme() == "https" || (url.scheme() == "http" && loopback)),
                    "Insecure registered redirect",
                )?;
            }
            ensure(
                clients.insert(c.id.clone(), c).is_none(),
                "Duplicate public client",
            )?;
        }
        let origin = origin.origin().ascii_serialization();
        let scopes = if self.scopes.is_empty() {
            BTreeSet::new()
        } else {
            mcp_identity::validate_scopes(&self.scopes)?
        };
        ensure(
            self.linkers.keys().all(|b| scopes.contains(b)),
            "Linked backend is not enabled",
        )?;
        Ok(Settings {
            linkers: self.linkers,
            resources: mcp_identity::ResourceRoutes::new(origin.clone(), scopes.clone()),
            origin,
            issuer,
            client_id,
            project,
            secret: value(&self.client_secret_file)?,
            role: self.operator_role,
            clients,
            scopes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::PublicClient;
    use mcp_identity::RefreshRotation;

    #[test]
    fn public_client_defaults_to_rotating_refresh_tokens() {
        let default: PublicClient = serde_json::from_str(
            r#"{"id":"cli","name":"CLI","redirect_uris":["http://127.0.0.1:8000/callback"]}"#,
        )
        .unwrap();
        assert!(default.rotate_refresh_tokens);
        assert_eq!(default.refresh_rotation(), RefreshRotation::Rotate);

        let reused: PublicClient = serde_json::from_str(
            r#"{"id":"cli","name":"CLI","redirect_uris":["http://127.0.0.1:8000/callback"],"rotate_refresh_tokens":false}"#,
        )
        .unwrap();
        assert!(!reused.rotate_refresh_tokens);
        assert_eq!(reused.refresh_rotation(), RefreshRotation::Reuse);

        assert!(serde_json::from_str::<PublicClient>(
            r#"{"id":"cli","name":"CLI","redirect_uris":["http://127.0.0.1:8000/callback"],"unknown":true}"#,
        )
        .is_err());
    }
}

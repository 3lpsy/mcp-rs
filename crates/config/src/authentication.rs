use serde::Deserialize;
use std::path::PathBuf;

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Auth {
    pub oidc: Option<Oidc>,
    pub seed_owner_subject_file: Option<PathBuf>,
    /// Secret that seals the upstream credentials linked backends store per key or grant.
    pub link_key_file: Option<PathBuf>,
    pub clients: Vec<PublicClient>,
    pub seeds: Vec<Seed>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Oidc {
    pub issuer: String,
    pub project_id_file: PathBuf,
    pub client_id_file: PathBuf,
    pub client_secret_file: PathBuf,
    pub operator_role: String,
}

#[derive(Deserialize)]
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seed {
    pub user: Option<String>,
    pub label: String,
    pub env: String,
    pub scopes: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::PublicClient;

    #[test]
    fn public_client_rotates_refresh_tokens_by_default_and_rejects_unknown_fields() {
        let default: PublicClient = toml::from_str(
            r#"
id = "cli"
name = "CLI"
redirect_uris = ["http://127.0.0.1:8000/callback"]
"#,
        )
        .unwrap();
        assert!(default.rotate_refresh_tokens);

        let reused: PublicClient = toml::from_str(
            r#"
id = "cli"
name = "CLI"
redirect_uris = ["http://127.0.0.1:8000/callback"]
rotate_refresh_tokens = false
"#,
        )
        .unwrap();
        assert!(!reused.rotate_refresh_tokens);

        let unknown = toml::from_str::<PublicClient>(
            r#"
id = "cli"
name = "CLI"
redirect_uris = ["http://127.0.0.1:8000/callback"]
rotate_refresh = false
"#,
        );
        assert!(unknown.is_err());
    }
}

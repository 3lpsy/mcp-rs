use crate::{
    HandlerError,
    config::{Settings, is_clean_url},
    error::ensure,
    state::Login,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use mcp_trace_context::{Operation, Unit};
use mcp_transport_client::{Exchange, Peer, exchange};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::sync::OnceCell;
use url::Url;

#[derive(Deserialize)]
pub(crate) struct Discovery {
    pub(super) issuer: String,
    pub(super) authorization_endpoint: Url,
    pub(super) token_endpoint: Url,
    pub(super) userinfo_endpoint: Url,
    pub jwks_uri: Url,
}
pub(crate) struct Provider {
    pub http: reqwest::Client,
    pub(super) discovery: OnceCell<Discovery>,
}
#[derive(Deserialize)]
struct TokenReply {
    access_token: String,
    id_token: String,
    token_type: String,
    expires_in: Option<u64>,
}
pub(crate) struct SignedIn {
    pub name: String,
    pub subject: String,
    pub access: String,
    pub expires: i64,
}
pub(crate) fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}
async fn body<T: serde::de::DeserializeOwned>(resp: reqwest::Response) -> Result<T, HandlerError> {
    ensure(
        resp.status().is_success(),
        "Identity provider rejected the request",
    )?;
    let mut resp = resp;
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        ensure(
            bytes.len() + chunk.len() <= 256 * 1024,
            "Identity response too large",
        )?;
        bytes.extend_from_slice(&chunk);
    }
    Ok(serde_json::from_slice(&bytes)?)
}
/// One call to the identity provider as the outbound `unit`, its bounded JSON body read inside it.
pub(crate) async fn fetch<T: serde::de::DeserializeOwned>(
    unit: Unit,
    request: reqwest::RequestBuilder,
) -> Result<T, HandlerError> {
    exchange(unit, request, Peer::HostAndPath, body)
        .await
        .map_err(|error| match error {
            Exchange::Read(error) => error,
            Exchange::Unsent(error) => HandlerError::Http(error),
        })
}
impl Provider {
    pub fn new() -> Result<Self, HandlerError> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        Ok(Self {
            http: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(std::time::Duration::from_secs(12))
                .build()?,
            discovery: OnceCell::new(),
        })
    }
    pub async fn endpoints(&self, cfg: &Settings) -> Result<&Discovery, HandlerError> {
        self.discovery
            .get_or_try_init(|| async {
                let issuer = cfg.issuer.as_str().trim_end_matches('/');
                let doc: Discovery = fetch(
                    Unit::new(Operation::OidcDiscovery),
                    self.http
                        .get(format!("{issuer}/.well-known/openid-configuration")),
                )
                .await?;
                ensure(doc.issuer == issuer, "Unexpected issuer")?;
                for url in [
                    &doc.authorization_endpoint,
                    &doc.token_endpoint,
                    &doc.userinfo_endpoint,
                    &doc.jwks_uri,
                ] {
                    ensure(
                        is_clean_url(url) && url.origin() == cfg.issuer.origin(),
                        "Unexpected identity endpoint",
                    )?;
                }
                Ok(doc)
            })
            .await
    }
    pub async fn login_url(
        &self,
        cfg: &Settings,
        state: &str,
        nonce: &str,
        verifier: &str,
    ) -> Result<Url, HandlerError> {
        let mut url = self.endpoints(cfg).await?.authorization_endpoint.clone();
        let scope = format!(
            "openid profile urn:zitadel:iam:org:projects:roles urn:zitadel:iam:org:project:id:{}:aud urn:zitadel:iam:org:project:role:{}",
            cfg.project, cfg.role
        );
        url.query_pairs_mut().extend_pairs([
            ("response_type", "code"),
            ("client_id", &cfg.client_id),
            (
                "redirect_uri",
                &format!("{}/auth/oidc/callback", cfg.origin),
            ),
            ("scope", &scope),
            ("state", state),
            ("nonce", nonce),
            ("code_challenge", &challenge(verifier)),
            ("code_challenge_method", "S256"),
        ]);
        Ok(url)
    }
    pub async fn exchange(
        &self,
        cfg: &Settings,
        code: &str,
        login: &Login,
    ) -> Result<SignedIn, HandlerError> {
        let ends = self.endpoints(cfg).await?;
        let urlbasic =
            |v: &str| url::form_urlencoded::byte_serialize(v.as_bytes()).collect::<String>();
        let form = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs([
                ("grant_type", "authorization_code"),
                ("code", code),
                (
                    "redirect_uri",
                    &format!("{}/auth/oidc/callback", cfg.origin),
                ),
                ("code_verifier", &login.verifier),
            ])
            .finish();
        let reply: TokenReply = fetch(
            Unit::new(Operation::OidcToken),
            self.http
                .post(ends.token_endpoint.clone())
                .basic_auth(urlbasic(&cfg.client_id), Some(urlbasic(&cfg.secret)))
                .header("content-type", "application/x-www-form-urlencoded")
                .body(form),
        )
        .await?;
        ensure(
            reply.token_type.eq_ignore_ascii_case("bearer")
                && !reply.access_token.is_empty()
                && reply.access_token.len() <= 16_384,
            "Invalid identity token",
        )?;
        let claims = crate::verify::id_token(
            self,
            ends,
            cfg,
            &reply.id_token,
            &login.nonce,
            &reply.access_token,
        )
        .await?;
        let name = self
            .ensure_operator(cfg, &reply.access_token, &claims.subject)
            .await?;
        let now = mcp_identity::unix_time();
        let lifetime = reply.expires_in.unwrap_or(900).min(3600) as i64;
        Ok(SignedIn {
            name,
            subject: claims.subject,
            access: reply.access_token,
            expires: claims.expires.min(now + lifetime),
        })
    }
    pub async fn ensure_operator(
        &self,
        cfg: &Settings,
        access: &str,
        subject: &str,
    ) -> Result<String, HandlerError> {
        let ends = self.endpoints(cfg).await?;
        let profile: Value = fetch(
            Unit::new(Operation::OidcUserInfo),
            self.http
                .get(ends.userinfo_endpoint.clone())
                .bearer_auth(access),
        )
        .await?;
        if !is_operator(&profile, subject, &cfg.project, &cfg.role) {
            return Err(HandlerError::RoleMissing);
        }
        Ok(profile["preferred_username"]
            .as_str()
            .filter(|n| {
                !n.is_empty() && n.chars().count() <= 100 && !n.chars().any(char::is_control)
            })
            .unwrap_or(subject)
            .chars()
            .take(100)
            .collect())
    }
}

pub(super) fn is_operator(profile: &Value, subject: &str, project: &str, role: &str) -> bool {
    let key = format!("urn:zitadel:iam:org:project:{project}:roles");
    profile["sub"].as_str() == Some(subject)
        && profile[&key][role]
            .as_object()
            .is_some_and(|orgs| !orgs.is_empty())
}

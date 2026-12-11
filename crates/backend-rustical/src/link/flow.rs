//! Links an account through Rustical's Nextcloud Login Flow v2: the user approves in Rustical
//! with their own session and Rustical mints an app token bound to that account.
use super::discover;
use crate::server::Config;
use mcp_grants::{Begun, LinkError, Linked, Linker, Offer, Pending};
use rmcp::ErrorData;
use serde::Deserialize;
use std::sync::Arc;

pub(crate) struct RusticalLinker(pub Arc<Config>);

pub(crate) fn upstream(e: ErrorData) -> LinkError {
    LinkError::Upstream(e.message.to_string())
}
fn is_token(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

#[derive(Deserialize)]
struct Started {
    login: String,
    poll: Poll,
}
#[derive(Deserialize)]
struct Poll {
    token: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Approved {
    login_name: String,
    app_password: String,
}

impl RusticalLinker {
    /// Rustical names the app token after the User-Agent of the request that starts the flow.
    async fn start(&self, name: &str) -> Result<Begun, LinkError> {
        if !((1..=128).contains(&name.len()) && name.bytes().all(|b| (0x20..0x7f).contains(&b))) {
            return Err(LinkError::Invalid("Invalid link name"));
        }
        let dav = &self.0.dav;
        let url = dav
            .url(&["index.php", "login", "v2"], false)
            .map_err(upstream)?;
        let reply = dav
            .send(None, "POST", url, &[("User-Agent", name)], None)
            .await
            .map_err(upstream)?;
        if reply.status != 200 {
            return Err(LinkError::Upstream(format!(
                "Rustical refused to start a link (HTTP {})",
                reply.status
            )));
        }
        let started: Started = serde_json::from_str(&reply.body)?;
        // The browser is sent only to this server's own approval page.
        let prefix = dav
            .url(&["index.php", "login", "v2", "flow"], true)
            .map_err(upstream)?;
        let flow = started
            .login
            .strip_prefix(prefix.as_str())
            .filter(|f| is_token(f))
            .ok_or(LinkError::Invalid(
                "Rustical returned an approval page on another origin",
            ))?;
        if !is_token(&started.poll.token) {
            return Err(LinkError::Invalid(
                "Rustical returned an invalid poll token",
            ));
        }
        Ok(Begun {
            login_url: started.login.clone(),
            state: format!("{flow}:{}", started.poll.token),
        })
    }

    async fn check(&self, state: &str) -> Result<Option<Linked>, LinkError> {
        let (flow, token) = state
            .split_once(':')
            .filter(|(f, t)| is_token(f) && is_token(t))
            .ok_or(LinkError::Invalid("Invalid link state"))?;
        let dav = &self.0.dav;
        let url = dav
            .url(&["index.php", "login", "v2", "poll", flow], false)
            .map_err(upstream)?;
        let form = (
            "application/x-www-form-urlencoded",
            format!("token={token}"),
        );
        let reply = dav
            .send(None, "POST", url, &[], Some(form))
            .await
            .map_err(upstream)?;
        match reply.status {
            404 => Ok(None),
            200 => {
                let approved: Approved = serde_json::from_str(&reply.body)?;
                Ok(Some(Linked::new(
                    &approved.login_name,
                    &approved.app_password,
                )?))
            }
            _ => Err(LinkError::Invalid(
                "The Rustical link expired; connect again",
            )),
        }
    }
}

impl Linker for RusticalLinker {
    fn begin<'a>(&'a self, name: &'a str) -> Pending<'a, Begun> {
        Box::pin(self.start(name))
    }
    fn poll<'a>(&'a self, state: &'a str) -> Pending<'a, Option<Linked>> {
        Box::pin(self.check(state))
    }
    fn offers<'a>(&'a self, linked: &'a Linked) -> Pending<'a, Vec<Offer>> {
        Box::pin(discover::offers(&self.0.dav, linked))
    }
}

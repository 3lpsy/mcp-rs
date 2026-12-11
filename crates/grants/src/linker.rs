use crate::{GrantError, LinkError, Offer, error::ensure};
use std::{fmt, future::Future, pin::Pin};

pub type Pending<'a, T> = Pin<Box<dyn Future<Output = Result<T, LinkError>> + Send + 'a>>;

/// The upstream login step: the browser opens `login_url`; `state` stays on the server.
pub struct Begun {
    pub login_url: String,
    pub state: String,
}

/// An upstream account the operator approved, with the credential the backend acts as.
#[derive(Clone)]
pub struct Linked {
    pub account: String,
    secret: String,
}
impl Linked {
    pub fn new(account: &str, secret: &str) -> Result<Self, GrantError> {
        ensure(
            !account.is_empty()
                && account.len() <= 256
                && !account.chars().any(|c| c.is_control() || c == ':'),
            "Invalid linked account",
        )?;
        ensure(
            !secret.is_empty() && secret.len() <= 1024 && !secret.chars().any(char::is_control),
            "Invalid linked secret",
        )?;
        Ok(Self {
            account: account.into(),
            secret: secret.into(),
        })
    }
    pub fn secret(&self) -> &str {
        &self.secret
    }
}
impl fmt::Debug for Linked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Linked")
            .field("account", &self.account)
            .finish_non_exhaustive()
    }
}

/// A backend whose credentials act as an upstream account the operator links at consent.
pub trait Linker: Send + Sync {
    /// `name` labels the upstream credential, so the user can find and delete it there.
    fn begin<'a>(&'a self, name: &'a str) -> Pending<'a, Begun>;
    /// `None` until the operator approves the login upstream.
    fn poll<'a>(&'a self, state: &'a str) -> Pending<'a, Option<Linked>>;
    /// The resources this account can grant, each with the most access per kind.
    fn offers<'a>(&'a self, linked: &'a Linked) -> Pending<'a, Vec<Offer>>;
}

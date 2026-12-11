use crate::{HandlerError, error::ensure};
use crate::{config::Settings, oidc::Provider};
use mcp_identity::{Store, unix_time};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

#[derive(Clone)]
pub struct App(pub(crate) Arc<Inner>);
pub(crate) struct Inner {
    pub cfg: Settings,
    pub rum: mcp_wire::RumConfigData,
    pub store: Store,
    pub oidc: Provider,
    pub ephemeral: Mutex<BrowserState>,
}
#[derive(Default)]
pub(crate) struct BrowserState {
    pub logins: HashMap<String, Login>,
    pub sessions: HashMap<String, Session>,
    pub consents: HashMap<String, Pending>,
    pub links: HashMap<String, Link>,
}
/// An upstream account link in progress for one operator; it is used by at most one credential.
pub(crate) struct Link {
    pub owner: String,
    pub backend: String,
    /// The name the upstream credential carries.
    pub name: String,
    pub state: String,
    pub linked: Option<mcp_grants::Linked>,
    pub offers: Vec<mcp_grants::Offer>,
    pub expires: i64,
}
pub(crate) struct Login {
    pub handle: String,
    pub verifier: String,
    pub nonce: String,
    pub target: String,
    pub expires: i64,
}
#[derive(Clone)]
pub(crate) struct Session {
    pub owner: String,
    pub subject: String,
    pub csrf: String,
    pub access: String,
    pub expires: i64,
}
#[derive(Clone)]
pub(crate) struct Pending {
    pub resource: String,
    pub browser: String,
    pub client: String,
    pub redirect: String,
    pub state: String,
    pub scopes: Vec<String>,
    pub offline: bool,
    pub challenge: String,
    pub expires: i64,
}
impl App {
    pub fn new(
        store: Store,
        config: crate::Config,
        rum: mcp_wire::RumConfigData,
    ) -> Result<Self, HandlerError> {
        mcp_web_assets::preload();
        Ok(Self(Arc::new(Inner {
            cfg: config.validate()?,
            rum,
            store,
            oidc: Provider::new()?,
            ephemeral: Mutex::default(),
        })))
    }

    pub(crate) fn edit<T>(
        &self,
        edit: impl FnOnce(&mut BrowserState) -> Result<T, HandlerError>,
    ) -> Result<T, HandlerError> {
        let mut state = self
            .0
            .ephemeral
            .lock()
            .map_err(|_| HandlerError::Unavailable("Session unavailable"))?;
        let now = unix_time();
        state.sessions.retain(|_, s| s.expires > now);
        state.logins.retain(|_, l| l.expires > now);
        state.consents.retain(|_, p| p.expires > now);
        state.links.retain(|_, l| l.expires > now);
        edit(&mut state)
    }
}
const MAX_PENDING: usize = 8192;

pub(crate) fn room(len: usize) -> Result<(), HandlerError> {
    ensure(len < MAX_PENDING, "Too many pending sessions")?;
    Ok(())
}

pub(crate) trait Expiring {
    fn expires(&self) -> i64;
}
impl Expiring for Login {
    fn expires(&self) -> i64 {
        self.expires
    }
}
impl Expiring for Pending {
    fn expires(&self) -> i64 {
        self.expires
    }
}

/// Sign-ins and consents start from unauthenticated requests, so a full map drops the entry
/// closest to expiry instead of refusing every new one.
pub(crate) fn insert_evicting<V: Expiring>(map: &mut HashMap<String, V>, key: String, value: V) {
    if map.len() >= MAX_PENDING
        && let Some(oldest) = map
            .iter()
            .min_by_key(|(_, v)| v.expires())
            .map(|(k, _)| k.clone())
    {
        map.remove(&oldest);
    }
    map.insert(key, value);
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Entry(i64);
    impl Expiring for Entry {
        fn expires(&self) -> i64 {
            self.0
        }
    }

    #[test]
    fn a_full_map_drops_the_entry_closest_to_expiry() {
        let mut map = HashMap::new();
        for i in 0..MAX_PENDING {
            insert_evicting(&mut map, format!("k{i}"), Entry(1000 + i as i64));
        }
        insert_evicting(&mut map, "new".into(), Entry(5000));
        assert_eq!(map.len(), MAX_PENDING);
        assert!(map.contains_key("new") && !map.contains_key("k0") && map.contains_key("k1"));
    }
}

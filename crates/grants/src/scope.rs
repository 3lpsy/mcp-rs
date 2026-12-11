use crate::{Access, GrantError, Linked, error::ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt};

pub const MAX_OFFERS: usize = 256;

/// A resource the linked account can grant, with the most access each kind of object allows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub owner: Option<String>,
    pub kinds: BTreeMap<String, Access>,
}

/// A granted resource and the access chosen for each kind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub label: String,
    pub access: BTreeMap<String, Access>,
}

/// What a credential may reach in one backend, stored without the linked secret.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scope {
    pub account: String,
    /// The name the upstream credential carries, shown so the user can find it there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential_name: Option<String>,
    pub items: Vec<Item>,
}

/// One operator choice: the offer by its position, the kind and the level.
pub struct Choice {
    pub offer: usize,
    pub kind: String,
    pub access: Access,
}

pub fn is_kind(kind: &str) -> bool {
    (1..=32).contains(&kind.len()) && kind.bytes().all(|b| b.is_ascii_lowercase())
}
fn is_text(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

impl Offer {
    pub fn ensure_valid(&self) -> Result<(), GrantError> {
        ensure(
            is_text(&self.id, 512)
                && is_text(&self.label, 400)
                && self.owner.as_deref().is_none_or(|o| is_text(o, 400))
                && !self.kinds.is_empty()
                && self.kinds.keys().all(|k| is_kind(k)),
            "Invalid resource offer",
        )?;
        Ok(())
    }
}

/// Keeps only choices the offers allow; a request for more than an offer grants is refused.
pub fn select(offers: &[Offer], choices: &[Choice]) -> Result<Vec<Item>, GrantError> {
    ensure(offers.len() <= MAX_OFFERS, "Too many resources")?;
    let mut chosen = BTreeMap::<usize, BTreeMap<String, Access>>::new();
    for choice in choices {
        let offer = offers
            .get(choice.offer)
            .ok_or(GrantError::Invalid("Unknown resource"))?;
        let most = offer
            .kinds
            .get(&choice.kind)
            .ok_or(GrantError::Invalid("Unsupported kind"))?;
        ensure(choice.access <= *most, "Access exceeds the resource")?;
        let kinds = chosen.entry(choice.offer).or_default();
        ensure(
            kinds.insert(choice.kind.clone(), choice.access).is_none(),
            "Repeated choice",
        )?;
    }
    let items = chosen
        .into_iter()
        .map(|(index, access)| Item {
            id: offers[index].id.clone(),
            label: offers[index].label.clone(),
            access,
        })
        .collect::<Vec<_>>();
    ensure(!items.is_empty(), "No resource selected")?;
    Ok(items)
}

impl Scope {
    /// Checks a stored document before it authorizes anything.
    pub fn ensure_valid(&self) -> Result<(), GrantError> {
        ensure(
            Linked::new(&self.account, "-").is_ok()
                && (self.credential_name.as_deref()).is_none_or(|n| is_text(n, 128))
                && !self.items.is_empty()
                && self.items.len() <= MAX_OFFERS
                && self.items.iter().all(|i| {
                    is_text(&i.id, 512)
                        && is_text(&i.label, 400)
                        && !i.access.is_empty()
                        && i.access.keys().all(|k| is_kind(k))
                }),
            "Invalid resource scope",
        )?;
        Ok(())
    }
    pub fn access(&self, id: &str, kind: &str) -> Option<Access> {
        self.items
            .iter()
            .find(|i| i.id == id)
            .and_then(|i| i.access.get(kind).copied())
    }
}

/// A credential's scope in one backend together with the linked secret it acts with.
#[derive(Clone)]
pub struct Grant {
    pub scope: Scope,
    secret: String,
}
impl Grant {
    pub fn new(scope: Scope, secret: String) -> Result<Self, GrantError> {
        scope.ensure_valid()?;
        Linked::new(&scope.account, &secret)?;
        Ok(Self { scope, secret })
    }
    pub fn secret(&self) -> &str {
        &self.secret
    }
    pub fn is_allowed(&self, id: &str, kind: &str, needed: Access) -> bool {
        self.scope.access(id, kind).is_some_and(|a| a >= needed)
    }
}
impl fmt::Debug for Grant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Grant")
            .field("scope", &self.scope)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offers() -> Vec<Offer> {
        vec![
            Offer {
                id: "me/personal".into(),
                label: "Personal".into(),
                owner: None,
                kinds: [
                    ("events".into(), Access::Write),
                    ("tasks".into(), Access::Write),
                ]
                .into(),
            },
            Offer {
                id: "me/birthdays".into(),
                label: "Birthdays".into(),
                owner: None,
                kinds: [("events".into(), Access::Read)].into(),
            },
        ]
    }
    fn choice(offer: usize, kind: &str, access: Access) -> Choice {
        Choice {
            offer,
            kind: kind.into(),
            access,
        }
    }

    #[test]
    fn selection_never_exceeds_the_offer() {
        let offers = offers();
        let items = select(&offers, &[choice(0, "events", Access::Write)]).unwrap();
        assert_eq!(items[0].id, "me/personal");
        assert!(select(&offers, &[choice(1, "events", Access::Write)]).is_err());
        assert!(select(&offers, &[choice(1, "tasks", Access::Read)]).is_err());
        assert!(select(&offers, &[choice(2, "events", Access::Read)]).is_err());
        assert!(select(&offers, &[]).is_err());
        let twice = [
            choice(0, "events", Access::Read),
            choice(0, "events", Access::Write),
        ];
        assert!(select(&offers, &twice).is_err());
    }

    #[test]
    fn grants_check_each_kind_separately_and_redact_the_secret() {
        let items = select(
            &offers(),
            &[
                choice(0, "events", Access::Read),
                choice(0, "tasks", Access::Write),
            ],
        )
        .unwrap();
        let grant = Grant::new(
            Scope {
                account: "me".into(),
                credential_name: Some("MCP server 0a1b2c3d".into()),
                items,
            },
            "app-secret".into(),
        )
        .unwrap();
        assert!(grant.is_allowed("me/personal", "events", Access::Read));
        assert!(!grant.is_allowed("me/personal", "events", Access::Write));
        assert!(grant.is_allowed("me/personal", "tasks", Access::Write));
        assert!(!grant.is_allowed("me/birthdays", "events", Access::Read));
        assert!(!format!("{grant:?}").contains("app-secret"));
    }
}

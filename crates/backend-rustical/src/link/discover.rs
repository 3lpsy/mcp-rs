//! Lists the calendars a linked account can reach and the most each one allows.
use super::flow::upstream;
use crate::dav::{Account, CALENDARS, CalendarRef, Dav, Entry, PRINCIPAL, parse_multistatus};
use crate::scope::Kind;
use mcp_grants::{Access, LinkError, Linked, MAX_OFFERS, Offer};
use std::collections::BTreeMap;

const XML: &str = "application/xml; charset=utf-8";
const MAX_HOMES: usize = 16;

async fn propfind(
    dav: &Dav,
    account: Account<'_>,
    url: url::Url,
    depth: &str,
    body: &str,
) -> Result<Vec<Entry>, LinkError> {
    let reply = dav
        .send(
            Some(account),
            "PROPFIND",
            url,
            &[("Depth", depth)],
            Some((XML, body.into())),
        )
        .await
        .map_err(upstream)?
        .ensure_ok("the linked account")
        .map_err(upstream)?;
    parse_multistatus(&reply.body).map_err(upstream)
}

fn offer(dav: &Dav, linked: &Linked, entry: &Entry, owner: Option<&str>) -> Option<Offer> {
    let cal = CalendarRef::from_href(dav, &entry.href)?;
    let types = &entry.resource_types;
    if !types.iter().any(|t| t == "calendar") || types.iter().any(|t| t == "subscribed") {
        return None;
    }
    let most = if entry.is_writable() {
        Access::Write
    } else {
        Access::Read
    };
    let mut kinds = BTreeMap::new();
    for kind in Kind::ALL {
        if entry.components.iter().any(|c| c == kind.component()) {
            kinds.insert(kind.as_str().to_owned(), most);
        }
    }
    let offer = Offer {
        label: entry
            .displayname
            .clone()
            .unwrap_or_else(|| cal.calendar.clone()),
        owner: (cal.principal != linked.account)
            .then(|| owner.unwrap_or(&cal.principal).to_owned()),
        id: cal.id(),
        kinds,
    };
    offer.ensure_valid().ok().map(|_| offer)
}

/// Follows calendar-home-set (the account's own home and its groups'), on this origin only.
pub(crate) async fn offers(dav: &Dav, linked: &Linked) -> Result<Vec<Offer>, LinkError> {
    let account = Account {
        name: &linked.account,
        secret: linked.secret(),
    };
    let principal = dav
        .url(&["caldav", "principal", &linked.account], true)
        .map_err(upstream)?;
    let found = propfind(dav, account, principal.clone(), "0", PRINCIPAL).await?;
    let mut homes = found.into_iter().flat_map(|e| e.homes).collect::<Vec<_>>();
    if homes.is_empty() {
        homes.push(principal.path().to_owned());
    }
    let mut offers = Vec::new();
    for home in homes.iter().take(MAX_HOMES) {
        let Ok(url) = dav.base().join(home) else {
            continue;
        };
        if url.origin() != dav.base().origin() {
            continue;
        }
        let entries = propfind(dav, account, url.clone(), "1", CALENDARS).await?;
        let owner = entries
            .iter()
            .find(|e| {
                dav.base()
                    .join(&e.href)
                    .is_ok_and(|u| u.path() == url.path())
            })
            .and_then(|e| e.displayname.clone());
        offers.extend(
            entries
                .iter()
                .filter_map(|e| offer(dav, linked, e, owner.as_deref())),
        );
    }
    offers.sort_by(|a, b| (&a.owner, &a.label, &a.id).cmp(&(&b.owner, &b.label, &b.id)));
    offers.dedup_by(|a, b| a.id == b.id);
    offers.truncate(MAX_OFFERS);
    if offers.is_empty() {
        return Err(LinkError::Invalid(
            "The linked Rustical account has no calendars",
        ));
    }
    Ok(offers)
}

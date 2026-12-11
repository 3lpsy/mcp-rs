use dioxus::prelude::*;
use mcp_webui_provider_api::use_api;
use mcp_wire::{LinkData, LinkOffer};
use std::collections::{BTreeMap, BTreeSet};

fn title(kind: &str) -> String {
    let mut chars = kind.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}
fn most<'a>(offer: &'a LinkOffer, kind: &str) -> Option<&'a str> {
    offer
        .kinds
        .iter()
        .find(|(k, _)| k == kind)
        .map(|(_, v)| v.as_str())
}

/// Links an upstream account, then offers a level per resource and kind, none by default.
#[component]
pub fn LinkedScope(backend: String, csrf: String, on_ready: EventHandler<bool>) -> Element {
    let api = use_api();
    let mut approve = use_signal(|| None::<String>);
    let mut data = use_signal(|| None::<(String, LinkData)>);
    let mut failure = use_signal(|| None::<&'static str>);
    let mut picks = use_signal(BTreeMap::<String, String>::new);
    let connect = {
        let backend = backend.clone();
        move |_| {
            let (backend, csrf) = (backend.clone(), csrf.clone());
            let client = api.client();
            data.set(None);
            failure.set(None);
            picks.write().clear();
            on_ready.call(false);
            spawn(async move {
                let result = match client.start_link(&backend, &csrf).await {
                    Ok(started) => {
                        approve.set(Some(started.login_url));
                        client
                            .await_link(&started.link_id)
                            .await
                            .map(|d| (started.link_id, d))
                    }
                    Err(e) => Err(e),
                };
                approve.set(None);
                match result {
                    Ok(linked) => data.set(Some(linked)),
                    Err(e) => failure.set(Some(e.user_message())),
                }
            });
        }
    };
    let snapshot = data.read().clone();
    let Some((id, link)) = snapshot else {
        return rsx! {div {class:"link",
            if let Some(url)=approve() {
                p {class:"account",role:"status",span {"Waiting for approval. "} a {href:url,target:"_blank",rel:"noopener noreferrer","Approve in {backend}"}}
            } else {
                p {class:"account",span {"{backend} not connected"} button {r#type:"button",class:"secondary",onclick:connect,"Connect {backend}"}}
            }
            if let Some(message)=failure() {p {role:"alert","{message}"}}
        }};
    };
    let kinds = link
        .offers
        .iter()
        .flat_map(|o| o.kinds.iter().map(|(k, _)| k.clone()))
        .collect::<BTreeSet<_>>();
    let account = link.account.clone().unwrap_or_default();
    let token = link.credential_name.clone();
    rsx! {div {class:"link",
        input {r#type:"hidden",name:"link.{backend}",value:id}
        p {class:"account",span {"{backend} as " strong {"{account}"}} button {r#type:"button",class:"secondary",onclick:connect,"Reconnect"}}
        table {class:"grid",
            thead {tr {th {"Name"} for kind in kinds.iter() {th {key:"{kind}","{title(kind)}"}}}}
            tbody {for (i, offer) in link.offers.iter().enumerate() {tr {key:"{i}",
                // The owner shares the name's cell so the name keeps its width on a phone.
                td {"{offer.label}" if let Some(owner)=offer.owner.as_ref() {span {class:"note","Owner {owner}"}}}
                for kind in kinds.iter() {td {key:"{kind}",
                    match most(offer, kind) {
                        None => rsx!{span {class:"note","n/a"}},
                        Some(max) => {
                            let slot = format!("{i}.{kind}");
                            let label = format!("{} {kind}", offer.label);
                            rsx!{select {name:"access.{backend}",aria_label:label,onchange:move |e: FormEvent| {
                                let level = e.value().rsplit('.').next().unwrap_or("none").to_owned();
                                picks.write().insert(slot.clone(), level);
                                on_ready.call(picks.read().values().any(|l| l != "none"));
                            },
                                option {value:"{i}.{kind}.none","None"}
                                option {value:"{i}.{kind}.read","Read"}
                                if max == "write" {option {value:"{i}.{kind}.write","Write"}}
                            }}
                        }
                    }
                }}
            }}}
        }
        p {class:"meta","Write includes delete. {backend} keeps the app token \"{token}\" until you delete it there, even after this credential is revoked."}
    }}
}

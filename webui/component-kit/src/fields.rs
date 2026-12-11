use crate::LinkedScope;
use dioxus::prelude::*;
use mcp_wire::{FormToken, WorkspaceChoice};
use std::collections::{BTreeMap, BTreeSet};

#[component]
pub fn Timestamp(seconds: i64) -> Element {
    let Ok(instant) = jiff::Timestamp::from_second(seconds) else {
        return rsx! {"Unknown"};
    };
    let date = instant.to_string();
    let display = date.trim_end_matches('Z').replace('T', " ");
    rsx! {time {datetime:date,"{display} UTC"}}
}
#[component]
pub fn FormTokenFields(token: FormToken) -> Element {
    rsx! {input {r#type:"hidden",name:"csrf",value:token.csrf} input {r#type:"hidden",name:"request_id",value:token.request_id}}
}
/// Workspace, duration and scopes; `ready` turns false while a chosen linked scope has no resources.
#[component]
pub fn AccessFields(
    workspaces: Vec<WorkspaceChoice>,
    scopes: Vec<String>,
    requested: bool,
    linked: Vec<String>,
    csrf: String,
    ready: Signal<bool>,
) -> Element {
    // A linked scope starts unchecked: choosing it means connecting an upstream account.
    let initial = (scopes.iter())
        .filter(|s| requested && !linked.contains(s))
        .cloned()
        .collect::<Vec<_>>();
    let mut checked = use_signal(move || initial.into_iter().collect::<BTreeSet<_>>());
    let mut resources = use_signal(BTreeMap::<String, bool>::new);
    let needed = linked.clone();
    use_effect(move || {
        let checked = checked.read();
        let resources = resources.read();
        let linked_ok = (needed.iter().filter(|b| checked.contains(*b)))
            .all(|b| resources.get(b).copied().unwrap_or(false));
        ready.set(!checked.is_empty() && linked_ok);
    });
    // `selected` is rewritten on every render, which would undo the operator's pick when a scope
    // changes; `initial_selected` only sets the default.
    rsx! {
        div {class:"fields",
            label {"Workspace" select {name:"workspace_id",required:true,
              if !workspaces.iter().any(|w|w.is_default) {option{value:"",initial_selected:true,"Select a workspace"}}
              for w in workspaces {if mcp_webui_routes::is_valid_id(&w.id) {
                option {key:"{w.id}",value:w.id,initial_selected:w.is_default,"{w.name}" if w.is_default && !w.name.eq_ignore_ascii_case("default") {" (default)"}}
              }}
            }}
            label {"Duration" select {name:"duration", required:true,
                option {value:"1d","1 day"} option {value:"7d",initial_selected:true,"7 days"}
                option {value:"90d","90 days"} option {value:"forever","Forever"}
            }}
        }
        fieldset {class:"scope-field",legend {"MCP access"} div {class:"scope-options",for scope in scopes{
            label {key:"{scope}",input {r#type:"checkbox",name:"scope",value:scope.clone(),checked:checked.read().contains(&scope),
                onchange:{let scope=scope.clone(); move |e: FormEvent| {if e.checked() {checked.write().insert(scope.clone());} else {checked.write().remove(&scope);}}}} "{scope}"}
        }}}
        for backend in linked.into_iter().filter(|b| checked.read().contains(b)) {
            LinkedScope {key:"{backend}",backend:backend.clone(),csrf:csrf.clone(),on_ready:move |ok| {resources.write().insert(backend.clone(), ok);}}
        }
    }
}

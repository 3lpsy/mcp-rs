use dioxus::prelude::*;
use mcp_apiclient::Action;
use mcp_webui_component_kit::ActionForm;
use mcp_webui_routes::{Area, workspace_link};
use mcp_wire::{WorkspaceRow, WorkspacesData};

#[component]
pub fn Workspaces(data: WorkspacesData, on_refresh: EventHandler<()>) -> Element {
    rsx! {h1 {"Workspaces"} details {class:"create",summary {"Create workspace"}
        ActionForm {action:Action::CreateWorkspace,csrf:data.token.csrf.clone(),request_id:data.token.request_id,on_done:move |_|on_refresh.call(()),
            label {"Workspace name" input {name:"name",required:true,maxlength:"80",autocomplete:"off"}} button {r#type:"submit","Create workspace"}
        }
    }
    if data.workspaces.is_empty(){p{"No workspaces to show."}}
    ul {class:"records",for row in data.workspaces{Workspace {key:"{row.choice.id}",row,csrf:data.token.csrf.clone(),on_refresh}}}}
}
#[component]
fn Workspace(row: WorkspaceRow, csrf: String, on_refresh: EventHandler<()>) -> Element {
    let id = &row.choice.id;
    let (Some(keys), Some(grants)) = (
        workspace_link(Area::Keys, id),
        workspace_link(Area::Grants, id),
    ) else {
        return rsx! {};
    };
    let name = &row.choice.name;
    let key_label = if row.active_keys == 1 {
        "active key"
    } else {
        "active keys"
    };
    let grant_label = if row.active_grants == 1 {
        "active grant"
    } else {
        "active grants"
    };
    rsx! {li {class:"record",div {h2 {"{name}"} p {class:"meta",span {"Owner {row.owner}"} if row.choice.is_default{span {"Default workspace"}}}
        p {class:"links",a {href:keys,"{row.active_keys} {key_label}"} a {href:grants,"{row.active_grants} {grant_label}"}}
    } div {class:"row-actions",details {class:"action",summary {"Rename" span {class:"sr"," {name}"}}
        ActionForm {action:Action::Rename(id.clone()),csrf:csrf.clone(),on_done:move |_|on_refresh.call(()),
            label {"Workspace name" input {name:"name",value:name.clone(),required:true,maxlength:"80"}} button {r#type:"submit","Save name"}
        }}
        if !row.choice.is_default {if row.active_keys+row.active_grants>0{p {class:"note","Revoke active keys and grants before archiving."}}
            else {details {class:"action",summary {"Archive" span {class:"sr"," {name}"}}
                ActionForm {action:Action::Archive(id.clone()),csrf,on_done:move |_|on_refresh.call(()),
                    p {"This workspace will leave the list. Files and memory are retained."} button {class:"danger",r#type:"submit","Confirm archive"}
                }
            }}
        }
    }}}
}

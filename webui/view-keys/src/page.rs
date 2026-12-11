use dioxus::prelude::*;
use mcp_apiclient::Action;
use mcp_webui_component_kit::{AccessFields, ActionForm, Credential};
use mcp_wire::{IssuedKey, KeysData};

#[component]
pub fn Keys(
    data: KeysData,
    on_refresh: EventHandler<()>,
    on_issue: EventHandler<IssuedKey>,
) -> Element {
    let ready = use_signal(|| false);
    rsx! {h1 {"API keys"}
        if data.scopes.is_empty() || data.workspaces.is_empty() {p {"Creating a key requires a workspace and an enabled MCP."}}
        else {details {class:"create",summary {"Create API key"}
            ActionForm {action:Action::CreateKey,csrf:data.token.csrf.clone(),request_id:data.token.request_id,
                on_done:move |key|{if let Some(key)=key {on_issue.call(key)}else{on_refresh.call(())}},
                label {"Key name" input {r#type:"text",name:"label",required:true,maxlength:"80",autocomplete:"off"}}
                AccessFields {workspaces:data.workspaces,scopes:data.scopes,requested:false,linked:data.linked,csrf:data.token.csrf.clone(),ready}
                button {r#type:"submit",disabled:!ready(),"Create key"}
            }
        }}
        if data.keys.is_empty(){p {"No API keys to show."}}
        ul {class:"records",for key in data.keys{
            Credential {key:"{key.credential.id}",row:key.credential,is_seeded:key.is_seeded,csrf:data.token.csrf.clone(),now:data.now,on_refresh}
        }}
    }
}

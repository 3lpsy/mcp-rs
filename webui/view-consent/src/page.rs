use dioxus::prelude::*;
use mcp_webui_component_kit::{AccessFields, FormTokenFields};
use mcp_wire::ConsentData;
#[component]
pub fn Consent(data: ConsentData) -> Element {
    let name = data
        .client_name
        .as_ref()
        .filter(|v| !v.is_empty())
        .unwrap_or(&data.client_id);
    let allow = !data.scopes.is_empty() && !data.workspaces.is_empty();
    let mut submitted = use_signal(|| false);
    let ready = use_signal(|| true);
    let csrf = data.token.csrf.clone();
    rsx! {section {class:"narrow",h1 {"Authorize MCP access"}p {strong {"{name}"} " is requesting access to your workspace."}
        if name!=&data.client_id {p {"Client ID " code {"{data.client_id}"}}}
        form {class:"consent", action:"/oauth/consent",method:"post",onsubmit:move|e:FormEvent|{
            if *submitted.peek(){e.prevent_default();}else{submitted.set(true);}
        },aria_busy:"{submitted}",FormTokenFields {token:data.token}
            if allow {AccessFields {workspaces:data.workspaces,scopes:data.scopes,requested:true,linked:data.linked,csrf,ready}}
            else {p {"There is no eligible workspace or MCP access for this request."}}
            div {class:"actions",if allow {button {r#type:"submit",name:"decision",value:"allow",disabled:!ready(),"Allow access"}}
                button {class:"secondary",r#type:"submit",name:"decision",value:"deny", formnovalidate:true,"Deny access"}
            }
        }
    }}
}

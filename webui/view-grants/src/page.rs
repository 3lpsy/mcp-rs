use dioxus::prelude::*;
use mcp_webui_component_kit::Credential;
use mcp_wire::GrantsData;

#[component]
pub fn Grants(data: GrantsData, on_refresh: EventHandler<()>) -> Element {
    rsx! { h1{"OAuth grants"} if data.grants.is_empty(){p {"No OAuth grants to show."}}
        ul {class:"records",for grant in data.grants{
            Credential {key:"{grant.credential.id}",row:grant.credential,client_id:grant.client_id,is_seeded:false,csrf:data.csrf.clone(),now:data.now,on_refresh}
        }}
    }
}

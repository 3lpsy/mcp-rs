use dioxus::prelude::*;
use mcp_apiclient::ApiClientError;
use mcp_webui_routes::{Area, MANAGEMENT, PageRoute};

#[component]
pub fn Header(area: Area, management: bool) -> Element {
    rsx! {
        a {class:"skip",href:"#content","Skip to content"}
        header {div {class:"bar",span {class:"brand","MCP"}
          if management {nav {aria_label:"Management",for item in MANAGEMENT{
            a {href:"/manage/{item.name()}",aria_current:if item==area { Some("page") }else{None}, "{item.title()}"}
          }}}
        }}
    }
}
#[component]
pub fn PageError(error: ApiClientError) -> Element {
    rsx! {section { role:"alert", h1 {"Management unavailable"} p {"{error.user_message()}"}
        button {r#type:"button",onclick:move |_|{if let Some(w)=web_sys::window(){let _=w.location().reload();}},"Reload"}
    }}
}
#[component]
pub fn NextPage(route: PageRoute, cursor: Option<String>) -> Element {
    rsx! {if let Some(c)=cursor{p {a {rel:"next",href:route.next(&c),if matches!(route.area,Area::Logs) {"Older events"}else{"Next page"}}}}}
}

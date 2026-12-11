use dioxus::prelude::*;
use mcp_apiclient::{Action, ApiClientError};
use mcp_webui_provider_api::use_api;
use mcp_wire::IssuedKey;

#[component]
pub fn ActionForm(
    action: Action,
    csrf: String,
    request_id: Option<String>,
    on_done: EventHandler<Option<IssuedKey>>,
    children: Element,
) -> Element {
    let api = use_api();
    let mut busy = use_signal(|| false);
    let mut failure = use_signal(|| None::<ApiClientError>);
    rsx! {form { method:"post", aria_busy:"{busy}", onsubmit:move|event:FormEvent|{
        event.prevent_default();
        if *busy.peek(){return;}
        let values=event.values().into_iter().filter_map(|(k,v)| match v {
            dioxus::html::FormValue::Text(text)=>Some((k,text)), _=>None
        }).collect();
        busy.set(true);failure.set(None);
        let action=action.clone();
        let client=api.client();
        spawn(async move {
            let result=client.submit(&action,values).await;
            busy.set(false);
            match result {Ok(value)=>on_done.call(value),Err(e)=>failure.set(Some(e))}
        });
    },
      input {r#type:"hidden",name:"csrf",value:csrf}
      if let Some(id)=request_id {input {r#type:"hidden",name:"request_id",value:id}}
      fieldset {class:"form-body",disabled:busy(),{children}}
      if let Some(err)=failure(){ p {role:"alert","{err.user_message()}"} }
    }}
}

#[component]
pub fn Revoke(
    action: Action,
    identity: String,
    label: String,
    csrf: String,
    on_refresh: EventHandler<()>,
) -> Element {
    rsx! {details {class:"action",summary{"Revoke" span {class:"sr"," {label}"}}
        ActionForm {action,csrf,on_done:move |_|on_refresh.call(()),
            p {"This {identity} will lose access immediately."}
            button {class:"danger",r#type:"submit","Confirm revoke"}
        }
    }}
}

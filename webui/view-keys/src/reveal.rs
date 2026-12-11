use dioxus::prelude::*;
use mcp_wire::IssuedKey;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

async fn copy_key(secret: &str) -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    let Ok(clipboard) = js_sys::Reflect::get(&window.navigator(), &JsValue::from_str("clipboard"))
    else {
        return false;
    };
    let Ok(clipboard) = clipboard.dyn_into::<web_sys::Clipboard>() else {
        return false;
    };
    JsFuture::from(clipboard.write_text(secret)).await.is_ok()
}

#[component]
pub fn Issued(value: ReadSignal<Option<IssuedKey>>) -> Element {
    let mut status = use_signal(|| "");
    let value = value.read();
    let Some(key) = value.as_ref() else {
        return rsx! {};
    };
    let label = key.label.clone();
    let secret = key.key.clone();
    rsx! {section {class:"narrow",h1 {"API key created"}p {"Copy the key for " strong {"{label}"} " before leaving this page. It is shown once."}
        label {"API key" textarea {id:"issued", readonly:true, spellcheck:"false",autocomplete:"off",autocapitalize:"off",rows:"3",value:secret.clone()}}
        div {class:"actions",button {r#type:"button",onclick:move |_|{
            let secret=secret.clone();
            spawn(async move {status.set(if copy_key(&secret).await{"Key copied."}else{"Select the key and use your device’s Copy command."});});
        },"Copy key"}a {href:"/manage/keys","Done"}}
        p {role:"status","{status}"}
    }}
}

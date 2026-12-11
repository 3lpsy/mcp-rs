use dioxus::prelude::*;
use mcp_apiclient::ApiClientError;
use mcp_webui_component_kit::{Header, NextPage, PageError};
use mcp_webui_provider_api::{WebApiClient, use_api};
use mcp_webui_routes::{Area, PageRoute};
use mcp_wire::{ConsentData, GrantsData, IssuedKey, KeysData, LogsData, WorkspacesData};

#[derive(Clone, PartialEq)]
enum Page {
    Keys(KeysData),
    Grants(GrantsData),
    Workspaces(WorkspacesData),
    Logs(LogsData),
    Consent(ConsentData),
}

#[derive(Clone, PartialEq)]
struct Loaded {
    page: Page,
    next: Option<String>,
}

async fn load_page(client: &WebApiClient, route: &PageRoute) -> Result<Loaded, ApiClientError> {
    let workspace = route.workspace.as_deref();
    let cursor = route.cursor.as_deref();
    let request = route.request.as_deref();
    Ok(match route.area {
        Area::Keys => {
            let env = client.keys(workspace, cursor).await?;
            Loaded {
                page: Page::Keys(env.data),
                next: env.meta.next_cursor,
            }
        }
        Area::Grants => {
            let env = client.grants(workspace, cursor).await?;
            Loaded {
                page: Page::Grants(env.data),
                next: env.meta.next_cursor,
            }
        }
        Area::Workspaces => {
            let env = client.workspaces(cursor).await?;
            Loaded {
                page: Page::Workspaces(env.data),
                next: env.meta.next_cursor,
            }
        }
        Area::Logs => {
            let env = client.logs(cursor).await?;
            Loaded {
                page: Page::Logs(env.data),
                next: env.meta.next_cursor,
            }
        }
        Area::Consent => {
            let env = client.consent(request, cursor).await?;
            Loaded {
                page: Page::Consent(env.data),
                next: env.meta.next_cursor,
            }
        }
    })
}

#[component]
pub(crate) fn Management(route: PageRoute) -> Element {
    let api = use_api();
    let selected = route.clone();
    let mut read = use_resource(move || {
        let route = selected.clone();
        let client = api.client();
        async move { load_page(&client, &route).await }
    });
    let mut issued = use_signal(|| None::<IssuedKey>);
    let mut reveal = issued;
    let listener = use_hook(move || {
        use wasm_bindgen::JsCast;
        let callback = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || reveal.set(None));
        let window = web_sys::window()?;
        window
            .add_event_listener_with_callback("pagehide", callback.as_ref().unchecked_ref())
            .ok()?;
        Some(std::rc::Rc::new((window, callback)))
    });
    use_drop(move || {
        use wasm_bindgen::JsCast;
        if let Some(pair) = listener {
            let _ = pair
                .0
                .remove_event_listener_with_callback("pagehide", pair.1.as_ref().unchecked_ref());
        }
    });
    let area = route.area;
    use_effect(move || {
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            doc.set_title(&format!("{} · MCP", area.title()));
        }
    });
    let on_refresh: EventHandler<()> = use_callback(move |_| read.restart());
    let state = read.read();
    let showing_key = issued.read().is_some();
    rsx! {
        Header { area, management: area != Area::Consent && !showing_key }
        main { id: "content", tabindex: "-1",
            if showing_key {
                mcp_webui_view_keys::Issued { value: issued }
            } else {
                match state.as_ref() {
                    None => rsx! { p { role: "status", "Loading…" } },
                    Some(Err(error)) => rsx! { PageError { error: error.clone() } },
                    Some(Ok(data)) => rsx! {
                        match &data.page {
                            Page::Keys(keys) => rsx! {
                                mcp_webui_view_keys::Keys {
                                    data: keys.clone(),
                                    on_refresh,
                                    on_issue: move |key| issued.set(Some(key)),
                                }
                            },
                            Page::Grants(grants) => rsx! {
                                mcp_webui_view_grants::Grants {
                                    data: grants.clone(),
                                    on_refresh,
                                }
                            },
                            Page::Workspaces(workspaces) => rsx! {
                                mcp_webui_view_workspaces::Workspaces {
                                    data: workspaces.clone(),
                                    on_refresh,
                                }
                            },
                            Page::Logs(logs) => rsx! {
                                mcp_webui_view_logs::Logs { data: logs.clone() }
                            },
                            Page::Consent(consent) => rsx! {
                                mcp_webui_view_consent::Consent { data: consent.clone() }
                            },
                        }
                        NextPage { route: route.clone(), cursor: data.next.clone() }
                    },
                }
            }
        }
    }
}

#[component]
pub(crate) fn PageNotFound() -> Element {
    rsx! {
        main { id: "content",
            h1 { "Page not found" }
            a { href: "/manage/keys", "Open API keys" }
        }
    }
}

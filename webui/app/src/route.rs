use dioxus::prelude::*;
use mcp_webui_routes::{Area, PageRoute};

use crate::management::{Management, PageNotFound};

/// Every route of the management and OAuth consent UI, mounted at `/`.
#[derive(Routable, Clone, Debug, PartialEq)]
pub enum Route {
    #[route("/manage?:..query")]
    ManageIndex { query: String },
    #[route("/manage/keys?:..query")]
    Keys { query: String },
    #[route("/manage/grants?:..query")]
    Grants { query: String },
    #[route("/manage/workspaces?:..query")]
    Workspaces { query: String },
    #[route("/manage/logs?:..query")]
    Logs { query: String },
    #[route("/oauth/consent?:..query")]
    Consent { query: String },
    #[route("/:..segments")]
    NotFound { segments: Vec<String> },
}

impl Route {
    /// Parses and strictly validates the route's query fields; returns `None` for unknown paths
    /// or disallowed, malformed or duplicate query parameters.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn validated(&self) -> Option<PageRoute> {
        let (area, query) = match self {
            Self::ManageIndex { query } | Self::Keys { query } => (Area::Keys, query.as_str()),
            Self::Grants { query } => (Area::Grants, query.as_str()),
            Self::Workspaces { query } => (Area::Workspaces, query.as_str()),
            Self::Logs { query } => (Area::Logs, query.as_str()),
            Self::Consent { query } => (Area::Consent, query.as_str()),
            Self::NotFound { .. } => return None,
        };
        PageRoute::parse_query(area, query)
    }
}

fn render_area(area: Area, query: &str) -> Element {
    let Some(route) = PageRoute::parse_query(area, query) else {
        return rsx! { PageNotFound {} };
    };
    let key = route.key();
    rsx! {
        for route in [route] {
            Management { key: "{key}", route }
        }
    }
}

#[component]
fn ManageIndex(query: String) -> Element {
    render_area(Area::Keys, &query)
}

#[component]
fn Keys(query: String) -> Element {
    render_area(Area::Keys, &query)
}

#[component]
fn Grants(query: String) -> Element {
    render_area(Area::Grants, &query)
}

#[component]
fn Workspaces(query: String) -> Element {
    render_area(Area::Workspaces, &query)
}

#[component]
fn Logs(query: String) -> Element {
    render_area(Area::Logs, &query)
}

#[component]
fn Consent(query: String) -> Element {
    render_area(Area::Consent, &query)
}

#[component]
fn NotFound(segments: Vec<String>) -> Element {
    let _ = segments;
    rsx! { PageNotFound {} }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn validated(path: &str) -> Option<PageRoute> {
        path.parse::<Route>().ok()?.validated()
    }

    #[test]
    fn all_management_and_consent_routes_parse_and_validate() {
        assert_eq!(validated("/manage").unwrap().area, Area::Keys);
        assert_eq!(validated("/manage/").unwrap().area, Area::Keys);
        assert_eq!(
            validated("/manage/?workspace_id=ws_1")
                .unwrap()
                .workspace
                .as_deref(),
            Some("ws_1")
        );
        let keys = validated("/manage/keys?workspace_id=ws_1&cursor=c1").unwrap();
        assert_eq!(keys.area, Area::Keys);
        assert_eq!(keys.workspace.as_deref(), Some("ws_1"));
        assert_eq!(keys.cursor.as_deref(), Some("c1"));

        let grants = validated("/manage/grants?workspace_id=ws_1").unwrap();
        assert_eq!(grants.area, Area::Grants);
        assert_eq!(grants.workspace.as_deref(), Some("ws_1"));

        assert_eq!(
            validated("/manage/workspaces").unwrap().area,
            Area::Workspaces
        );
        let logs = validated("/manage/logs?before=42").unwrap();
        assert_eq!(logs.area, Area::Logs);
        assert_eq!(logs.cursor.as_deref(), Some("42"));

        let consent = validated("/oauth/consent?request_id=req_1").unwrap();
        assert_eq!(consent.area, Area::Consent);
        assert_eq!(consent.request.as_deref(), Some("req_1"));
        assert_eq!(consent.api(), "/api/manage/consent?request_id=req_1");

        let bare_consent = validated("/oauth/consent").unwrap();
        assert_eq!(bare_consent.area, Area::Consent);
        assert_eq!(bare_consent.request, None);
    }

    #[test]
    fn unknown_paths_and_invalid_queries_are_rejected() {
        for path in [
            "/",
            "/unknown",
            "/manage/other",
            "/oauth/consent?code=private",
            "/manage/keys?request_id=abc",
            "/manage/keys?workspace_id=../bad",
            "/manage/keys?workspace_id=a&workspace_id=b",
            "/manage/grants?unknown=1",
            "/manage/workspaces?workspace_id=ws_1",
            "/manage/logs?cursor=1&before=2",
            "/oauth/consent?request_id=../bad",
        ] {
            assert!(validated(path).is_none(), "expected rejection for {path}");
        }
    }
}

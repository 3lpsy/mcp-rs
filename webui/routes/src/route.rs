use mcp_apiclient::{is_valid_cursor, is_valid_id};
use url::form_urlencoded;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Keys,
    Grants,
    Workspaces,
    Logs,
    Consent,
}

impl Area {
    pub fn name(self) -> &'static str {
        match self {
            Self::Keys => "keys",
            Self::Grants => "grants",
            Self::Workspaces => "workspaces",
            Self::Logs => "logs",
            Self::Consent => "consent",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Keys => "API keys",
            Self::Grants => "OAuth grants",
            Self::Workspaces => "Workspaces",
            Self::Logs => "Logs",
            Self::Consent => "Authorize MCP access",
        }
    }
}

pub const MANAGEMENT: [Area; 4] = [Area::Keys, Area::Grants, Area::Workspaces, Area::Logs];

/// Validated route and query parameters accepted by the management and consent pages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRoute {
    pub area: Area,
    pub workspace: Option<String>,
    pub cursor: Option<String>,
    /// The pending authorization a consent page decides.
    pub request: Option<String>,
}

impl PageRoute {
    pub fn parse(path: &str, search: &str) -> Option<Self> {
        let area = match path {
            "/manage" | "/manage/" | "/manage/keys" => Area::Keys,
            "/manage/grants" => Area::Grants,
            "/manage/workspaces" => Area::Workspaces,
            "/manage/logs" => Area::Logs,
            "/oauth/consent" => Area::Consent,
            _ => return None,
        };
        Self::parse_query(area, search)
    }

    /// Validates query parameters allowed for `area`; rejects unknown, malformed or duplicate keys.
    pub fn parse_query(area: Area, search: &str) -> Option<Self> {
        let mut route = Self {
            area,
            workspace: None,
            cursor: None,
            request: None,
        };
        let raw = search.trim_start_matches('?');
        if raw.is_empty() {
            return Some(route);
        }
        for (k, v) in form_urlencoded::parse(raw.as_bytes()) {
            match k.as_ref() {
                "workspace_id"
                    if matches!(area, Area::Keys | Area::Grants)
                        && is_valid_id(&v)
                        && route.workspace.is_none() =>
                {
                    route.workspace = Some(v.into_owned());
                }
                "request_id"
                    if area == Area::Consent && is_valid_id(&v) && route.request.is_none() =>
                {
                    route.request = Some(v.into_owned());
                }
                "cursor" | "before" if is_valid_cursor(&v) && route.cursor.is_none() => {
                    route.cursor = Some(v.into_owned());
                }
                _ => return None,
            }
        }
        Some(route)
    }

    pub fn api(&self) -> String {
        let base = format!("/api/manage/{}", self.area.name());
        self.link(&base, self.cursor.as_deref())
    }

    pub fn next(&self, cursor: &str) -> String {
        self.link(&format!("/manage/{}", self.area.name()), Some(cursor))
    }

    /// Stable canonical key identifying this page and its validated query parameters.
    pub fn key(&self) -> String {
        self.api()
    }

    fn link(&self, path: &str, cursor: Option<&str>) -> String {
        let mut q = form_urlencoded::Serializer::new(String::new());
        if let Some(w) = &self.workspace {
            q.append_pair("workspace_id", w);
        }
        if let Some(c) = cursor {
            q.append_pair("cursor", c);
        }
        if let Some(r) = &self.request {
            q.append_pair("request_id", r);
        }
        let q = q.finish();
        if q.is_empty() {
            path.into()
        } else {
            format!("{path}?{q}")
        }
    }
}

pub fn workspace_link(area: Area, id: &str) -> Option<String> {
    if !is_valid_id(id) || !matches!(area, Area::Keys | Area::Grants) {
        return None;
    }
    Some(format!("/manage/{}?workspace_id={id}", area.name()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_survives_paging_and_untrusted_fields_are_rejected() {
        let r = PageRoute::parse("/manage/keys", "?workspace_id=abc").unwrap();
        assert_eq!(r.next("a=b"), "/manage/keys?workspace_id=abc&cursor=a%3Db");
        assert!(PageRoute::parse("/oauth/consent", "?code=private").is_none());
        let consent = PageRoute::parse("/oauth/consent", "?request_id=abc").unwrap();
        assert_eq!(consent.api(), "/api/manage/consent?request_id=abc");
        assert!(PageRoute::parse("/manage/keys", "?request_id=abc").is_none());
        assert!(workspace_link(Area::Keys, "../../oauth").is_none());
    }

    #[test]
    fn duplicate_and_malformed_query_fields_are_rejected() {
        assert!(PageRoute::parse("/manage/keys", "?workspace_id=a&workspace_id=b").is_none());
        assert!(PageRoute::parse("/manage/logs", "?cursor=1&before=2").is_none());
        assert!(PageRoute::parse("/manage/logs", "?workspace_id=abc").is_none());
        assert!(PageRoute::parse("/manage/keys", "?workspace_id=../bad").is_none());
        assert!(PageRoute::parse("/manage/logs", "?cursor=").is_none());
        assert_eq!(
            PageRoute::parse("/manage/logs", "?before=42")
                .unwrap()
                .cursor
                .as_deref(),
            Some("42")
        );
        assert_eq!(PageRoute::parse("/manage/", "").unwrap().area, Area::Keys);
    }
}

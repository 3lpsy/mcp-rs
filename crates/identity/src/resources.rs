use std::collections::BTreeSet;

#[derive(Clone)]
pub struct ResourceRoutes {
    origin: String,
    scopes: BTreeSet<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Resource {
    pub id: String,
    pub metadata_url: String,
    pub scope: Option<String>,
}

impl ResourceRoutes {
    pub fn new(origin: String, scopes: BTreeSet<String>) -> Self {
        Self {
            origin: origin.trim_end_matches('/').to_owned(),
            scopes,
        }
    }

    pub fn identify(&self, uri: &str) -> Option<Resource> {
        self.path(uri.strip_prefix(&self.origin)?)
    }

    pub fn path(&self, path: &str) -> Option<Resource> {
        let route = path.strip_suffix('/').unwrap_or(path);
        let scope = if route == "/mcp" {
            None
        } else {
            Some(self.scopes.get(route.strip_prefix("/mcp-")?)?.clone())
        };
        Some(Resource {
            id: format!("{}{path}", self.origin),
            metadata_url: format!("{}/.well-known/oauth-protected-resource{path}", self.origin),
            scope,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_enabled_paths_on_the_configured_origin_exactly() {
        let routes = ResourceRoutes::new("https://mcp.example/".into(), ["time".into()].into());
        for (path, scope) in [
            ("/mcp", None),
            ("/mcp/", None),
            ("/mcp-time", Some("time")),
            ("/mcp-time/", Some("time")),
        ] {
            let url = format!("https://mcp.example{path}");
            let resource = routes.identify(&url).unwrap();
            assert_eq!(resource.id, url);
            assert_eq!(resource.scope.as_deref(), scope);
            assert_eq!(
                resource.metadata_url,
                format!("https://mcp.example/.well-known/oauth-protected-resource{path}")
            );
        }
        for uri in [
            "https://mcp.example.evil/mcp",
            "https://other.example/mcp",
            "http://mcp.example/mcp",
            "https://mcp.example/mcp-memory",
            "https://mcp.example/mcp//",
            "https://mcp.example/mcp-time/?x",
            "https://mcp.example/mcp-time#fragment",
            "https://mcp.example/mcp-time/%2e",
            "https://mcp.example/mcp-Time",
        ] {
            assert!(routes.identify(uri).is_none(), "{uri}");
        }
    }
}

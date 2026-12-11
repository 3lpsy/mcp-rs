/// The instrumentation scope of every span this crate starts. The exporter drops any other.
pub const SCOPE: &str = "mcp.explicit";

/// A unit of work worth a span. The list is closed: a span is named by one of these and by
/// nothing a request, a tool argument or an upstream supplies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// One MCP method answered for an authenticated caller.
    McpDiscover,
    McpToolsList,
    McpToolsCall,
    /// One tool run by the backend that owns it.
    ToolCall,
    /// An API key or OAuth access token checked on an MCP route.
    AuthCredential,
    /// The operator's browser session checked on `/manage` or at consent.
    AuthSession,
    /// An authorization code or refresh token exchanged for tokens.
    OauthExchange,
    /// A consent decision stored as a grant and answered with a code.
    OauthGrant,
    /// A client's token revoked.
    OauthRevoke,
    /// An operator's write on `/manage`, one per kind of change.
    ManageKeyCreate,
    ManageKeyRevoke,
    ManageGrantRevoke,
    ManageWorkspaceCreate,
    ManageWorkspaceRename,
    ManageWorkspaceArchive,
    /// A backend account link started for a key, then polled until it completes.
    LinkBegin,
    LinkPoll,
    /// Outbound calls to the OpenID provider.
    OidcDiscovery,
    OidcToken,
    OidcJwks,
    OidcUserInfo,
    /// Outbound calls the backends make, one per destination kind.
    KubernetesRequest,
    PrometheusRequest,
    OpenobserveRequest,
    LitellmRequest,
    SearxngSearch,
    WebFetch,
    CaldavRequest,
    /// The identity database brought up to date at start.
    StartupMigrations,
    /// The configured seed keys and owners written at start.
    StartupSeeds,
}

impl Operation {
    pub const ALL: [Self; 30] = [
        Self::McpDiscover,
        Self::McpToolsList,
        Self::McpToolsCall,
        Self::ToolCall,
        Self::AuthCredential,
        Self::AuthSession,
        Self::OauthExchange,
        Self::OauthGrant,
        Self::OauthRevoke,
        Self::ManageKeyCreate,
        Self::ManageKeyRevoke,
        Self::ManageGrantRevoke,
        Self::ManageWorkspaceCreate,
        Self::ManageWorkspaceRename,
        Self::ManageWorkspaceArchive,
        Self::LinkBegin,
        Self::LinkPoll,
        Self::OidcDiscovery,
        Self::OidcToken,
        Self::OidcJwks,
        Self::OidcUserInfo,
        Self::KubernetesRequest,
        Self::PrometheusRequest,
        Self::OpenobserveRequest,
        Self::LitellmRequest,
        Self::SearxngSearch,
        Self::WebFetch,
        Self::CaldavRequest,
        Self::StartupMigrations,
        Self::StartupSeeds,
    ];

    /// The span's name, and the `op` field of the lines logged inside it.
    pub fn name(self) -> &'static str {
        match self {
            Self::McpDiscover => "mcp.discover",
            Self::McpToolsList => "mcp.tools_list",
            Self::McpToolsCall => "mcp.tools_call",
            Self::ToolCall => "tool.call",
            Self::AuthCredential => "auth.credential",
            Self::AuthSession => "auth.session",
            Self::OauthExchange => "oauth.exchange",
            Self::OauthGrant => "oauth.grant",
            Self::OauthRevoke => "oauth.revoke",
            Self::ManageKeyCreate => "manage.key_create",
            Self::ManageKeyRevoke => "manage.key_revoke",
            Self::ManageGrantRevoke => "manage.grant_revoke",
            Self::ManageWorkspaceCreate => "manage.workspace_create",
            Self::ManageWorkspaceRename => "manage.workspace_rename",
            Self::ManageWorkspaceArchive => "manage.workspace_archive",
            Self::LinkBegin => "link.begin",
            Self::LinkPoll => "link.poll",
            Self::OidcDiscovery => "oidc.discovery",
            Self::OidcToken => "oidc.token",
            Self::OidcJwks => "oidc.jwks",
            Self::OidcUserInfo => "oidc.userinfo",
            Self::KubernetesRequest => "kubernetes.request",
            Self::PrometheusRequest => "prometheus.request",
            Self::OpenobserveRequest => "openobserve.request",
            Self::LitellmRequest => "litellm.request",
            Self::SearxngSearch => "searxng.search",
            Self::WebFetch => "web.fetch",
            Self::CaldavRequest => "caldav.request",
            Self::StartupMigrations => "startup.migrations",
            Self::StartupSeeds => "startup.seeds",
        }
    }

    /// Whether a span name is one of the vocabulary's.
    pub fn is_name(name: &str) -> bool {
        Self::ALL.iter().any(|operation| operation.name() == name)
    }

    /// The kind of service the unit calls, for one that leaves the process.
    pub fn destination(self) -> Option<&'static str> {
        match self {
            Self::OidcDiscovery | Self::OidcToken | Self::OidcJwks | Self::OidcUserInfo => {
                Some("openid")
            }
            Self::KubernetesRequest => Some("kubernetes"),
            Self::PrometheusRequest => Some("prometheus"),
            Self::OpenobserveRequest => Some("openobserve"),
            Self::LitellmRequest => Some("litellm"),
            Self::SearxngSearch => Some("searxng"),
            Self::WebFetch => Some("web"),
            Self::CaldavRequest => Some("caldav"),
            _ => None,
        }
    }

    /// Whether the destination is an operator-run service that continues a `traceparent`.
    /// Never a page the web tool fetches, nor a peer that ignores the header.
    pub fn is_propagated(self) -> bool {
        matches!(
            self,
            Self::KubernetesRequest
                | Self::PrometheusRequest
                | Self::OpenobserveRequest
                | Self::LitellmRequest
        )
    }

    /// Whether an outbound call answered with `status` was answered as asked; any other status
    /// is warned about on its line. No operation here expects an answer outside 2xx yet.
    pub fn is_answer(self, status: u16) -> bool {
        (200..300).contains(&status)
    }

    /// Whether the unit leaves the process: its span is a client's.
    pub(crate) fn is_outbound(self) -> bool {
        self.destination().is_some()
    }
}

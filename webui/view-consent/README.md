# mcp-webui-view-consent

`/oauth/consent`: the operator decides a pending OAuth authorization. The page names the
client, offers the eligible workspaces and the requested scopes (and a linked account's
resources), and submits a native form the server validates before it redirects to the
client. Allow stays disabled until a linked scope has its choices.

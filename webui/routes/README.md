# mcp-webui-routes

The validated route model: `PageRoute::parse` and `PageRoute::parse_query` accept the management
and consent paths and only the query fields each page's API takes (`workspace_id`, `request_id`,
`cursor`, `before`), and refuse anything else. `api` and `next` build the API path and the next
page's link from a route; `is_valid_id` and `workspace_link` guard IDs before they enter a URL.

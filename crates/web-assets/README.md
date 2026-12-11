# mcp-web-assets

Reads the production management UI from the verified web-bundle trailer in the standalone
server. The archive is bounded and checked against its manifest before any asset is served.
The authenticated management and consent routes serve the shell. Static asset requests only
look up exact entries in the bundle.

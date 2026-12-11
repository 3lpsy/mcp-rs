# mcp-e2e

Browser journeys over the production web bundle: Chrome through chromedriver, desktop and
phone sizes, against a loopback fixture that serves synthetic operator data. A workspace
member outside the default members, and every test is `#[ignore]`, so only the forge-ci
browser gate or `just cargo-e2e` runs them.

The fixture reads the bundle from `dist/management` or `MCP_BROWSER_WEB_ROOT`. `CHROME_BIN`
and `CHROMEDRIVER` choose the browser and driver.

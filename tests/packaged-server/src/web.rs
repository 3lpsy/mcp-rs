use anyhow::{Context, Result, ensure};
use std::path::Path;

pub(crate) fn verify(executable: &Path) -> Result<()> {
    let ui = mcp_web_assets::read_file(executable)?;
    let index = std::str::from_utf8(ui.get("index.html").context("missing management shell")?)?;
    ensure!(
        index.contains("/manage/assets/bootstrap.js")
            && index.contains("/manage/assets/management.css"),
        "invalid management shell"
    );
    ensure!(
        ui.get("management_bg.wasm")
            .is_some_and(|b| b.starts_with(b"\0asm")),
        "missing management WASM"
    );
    for name in [
        "management.css",
        "bootstrap.js",
        "management.js",
        "vendor/openobserve-rum.js",
    ] {
        ensure!(
            ui.get(name).is_some_and(|bytes| !bytes.is_empty()),
            "missing original application asset {name}"
        );
    }
    Ok(())
}

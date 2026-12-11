//! Builds the public release from the same ustar manifest and footer the server validates.
use anyhow::{Context, Result, ensure};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::NamedTempFile;
use walkdir::WalkDir;

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [stage, core, output] = args.as_slice() else {
        anyhow::bail!("usage: package-management STAGE NATIVE OUTPUT");
    };
    let files = stage.join("files");
    let mut inventory = BTreeMap::new();
    for item in WalkDir::new(&files) {
        let item = item?;
        if item.file_type().is_dir() {
            continue;
        }
        ensure!(item.file_type().is_file(), "expected regular web asset");
        let path = item
            .path()
            .strip_prefix(&files)?
            .to_str()
            .context("non-UTF8 asset")?;
        let bytes = fs::read(item.path())?;
        let size = bytes.len();
        inventory.insert(
            path.to_owned(),
            json!({"size":size,"sha256":format!("sha256:{}",hex::encode(Sha256::digest(&bytes)))}),
        );
    }
    let manifest = json!({
        "schema": 2, "version": env!("CARGO_PKG_VERSION"), "files": inventory,
        "build_key":format!("sha256:{}",hex::encode(Sha256::digest(serde_json::to_vec(&inventory)?)))
    });
    fs::write(stage.join("bundle.json"), serde_json::to_vec(&manifest)?)?;
    // A one-block record leaves exactly the two end blocks our ustar reader requires.
    let mut tar = Command::new("tar");
    tar.current_dir(stage).args([
        "--format=ustar",
        "--blocking-factor=1",
        "--owner=0",
        "--group=0",
        "--numeric-owner",
        "--mode=0444",
        "--mtime=@0",
        "-cf",
        "web.tar",
        "--",
        "bundle.json",
    ]);
    for name in inventory.keys() {
        tar.arg(format!("files/{name}"));
    }
    ensure!(
        tar.status()?.success(),
        "failed to create the deterministic web archive"
    );
    let archive = fs::read(stage.join("web.tar"))?;
    let parent = output.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut assembled = NamedTempFile::new_in(parent)?;
    io::copy(&mut File::open(core)?, &mut assembled)?;
    assembled.write_all(&archive)?;
    assembled.write_all(b"FCWEBUI1")?;
    assembled.write_all(&u64::try_from(archive.len())?.to_le_bytes())?;
    assembled.write_all(&Sha256::digest(&archive))?;
    assembled.flush()?;
    mcp_web_assets::read_file(assembled.path())?;
    assembled
        .as_file()
        .set_permissions(fs::Permissions::from_mode(0o555))?;
    assembled.persist(output)?;
    Ok(())
}

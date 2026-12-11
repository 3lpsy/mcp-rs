use crate::BundleError;
use bytes::Bytes;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs::File, sync::OnceLock};

static BUNDLE: OnceLock<Result<BTreeMap<String, Bytes>, String>> = OnceLock::new();
static TAGS: OnceLock<BTreeMap<String, String>> = OnceLock::new();

/// A public file with its strong validator, the quoted SHA-256 of its bytes.
pub struct Asset {
    pub mime: &'static str,
    pub bytes: Bytes,
    pub etag: &'static str,
}

fn load() -> Result<BTreeMap<String, Bytes>, BundleError> {
    #[cfg(target_os = "linux")]
    let path = std::path::PathBuf::from("/proc/self/exe");
    #[cfg(not(target_os = "linux"))]
    let path = std::env::current_exe()?;
    read_file(&path)
}

/// Reads a distribution executable without starting it; used by the offline packaged-server check.
pub fn read_file(path: &std::path::Path) -> Result<BTreeMap<String, Bytes>, BundleError> {
    let bytes = crate::trailer::read(&mut File::open(path)?)
        .map_err(|e| BundleError::Trailer(Box::new(e)))?;
    crate::archive::decode(bytes, env!("CARGO_PKG_VERSION"))
}

fn bundle() -> Result<&'static BTreeMap<String, Bytes>, BundleError> {
    BUNDLE
        .get_or_init(|| load().map_err(|e| e.to_string()))
        .as_ref()
        .map_err(|e| BundleError::Cached(e.clone()))
}

/// The authenticated route adds the document security policy before returning the shell.
pub fn shell() -> Result<Bytes, BundleError> {
    #[cfg(debug_assertions)]
    if bundle().is_err() {
        return Ok(Bytes::from_static(include_bytes!(
            "../../../webui/app/index.html"
        )));
    }
    bundle()?
        .get("index.html")
        .cloned()
        .ok_or(BundleError::Invalid(
            "web bundle lacks the application shell",
        ))
}

/// Reads and checks the bundle before the server answers, not inside the first request.
pub fn preload() {
    tags();
}

fn tags() -> &'static BTreeMap<String, String> {
    TAGS.get_or_init(|| {
        bundle()
            .map(|files| {
                (files.iter())
                    .map(|(name, bytes)| (name.clone(), etag(bytes)))
                    .collect()
            })
            .unwrap_or_default()
    })
}

fn etag(bytes: &[u8]) -> String {
    format!("\"{}\"", hex::encode(Sha256::digest(bytes)))
}

pub fn get(path: &str) -> Option<Asset> {
    let mime = match path.rsplit('.').next()? {
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "wasm" => "application/wasm",
        _ => return None,
    };
    Some(Asset {
        mime,
        bytes: bundle().ok()?.get(path)?.clone(),
        etag: tags().get(path)?.as_str(),
    })
}

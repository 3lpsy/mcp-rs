use std::path::Path;

/// Writes a copy beside `path` and renames it over the target. A failed write or rename
/// removes the copy, so no stray file counts against the quota afterwards.
pub fn replace_file(path: &Path, body: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    let result = std::fs::write(&tmp, body).and_then(|()| std::fs::rename(&tmp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

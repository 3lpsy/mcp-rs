use super::paths::resolve_in_session;
use std::path::Path;

#[test]
fn new_paths_resolve_inside_the_session_before_directories_are_created() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let result = resolve_in_session(&root, Path::new("draft/../notes/today")).unwrap();
    assert_eq!(result, root.join("notes/today"));
    assert!(!root.join("draft").exists());
    assert!(!root.join("notes").exists());
    assert!(resolve_in_session(&root, Path::new("..")).is_err());
}

#[cfg(unix)]
#[test]
fn links_resolve_before_parent_components_in_new_paths() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let real = root.join("notes/archive");
    std::fs::create_dir_all(&real).unwrap();
    std::os::unix::fs::symlink(&real, root.join("latest")).unwrap();
    let result = resolve_in_session(&root, Path::new("latest/../today")).unwrap();
    assert_eq!(result, root.join("notes/today"));
}

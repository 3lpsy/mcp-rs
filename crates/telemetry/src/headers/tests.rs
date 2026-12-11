use std::{
    ffi::CString,
    fs,
    os::unix::fs::{OpenOptionsExt, PermissionsExt, symlink},
    sync::mpsc,
    time::Duration,
};

#[test]
#[allow(unsafe_code)]
fn fifo_is_rejected_without_waiting_for_a_writer() {
    let temporary = tempfile::tempdir().unwrap();
    let path = temporary.path().join("headers");
    let name = CString::new(path.as_os_str().as_encoded_bytes()).unwrap();
    // The NUL-free path belongs to this test's temporary directory.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    let (sent, received) = mpsc::channel();
    let input = path.clone();
    let reader = std::thread::spawn(move || sent.send(super::read(Some(&input))).unwrap());
    let result = received.recv_timeout(Duration::from_secs(1));
    // Release a regressed blocking reader before failing, so the test cannot strand it.
    let _release = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(&path)
        .unwrap();
    reader.join().unwrap();
    assert!(result.expect("credential FIFO open blocked").is_err());
}

#[test]
fn projected_secret_symlinks_keep_descriptor_permission_and_size_checks() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    fs::create_dir(root.join("generation")).unwrap();
    let actual = root.join("generation/headers.json");
    fs::write(&actual, br#"{"Authorization":"Bearer secret"}"#).unwrap();
    fs::set_permissions(&actual, fs::Permissions::from_mode(0o440)).unwrap();
    symlink("generation", root.join("..data")).unwrap();
    symlink("..data/headers.json", root.join("headers.json")).unwrap();
    let projected = root.join("headers.json");
    let headers = super::read(Some(&projected)).unwrap();
    assert!(headers["authorization"].is_sensitive());
    fs::set_permissions(&actual, fs::Permissions::from_mode(0o444)).unwrap();
    assert!(super::read(Some(&projected)).is_err());
    fs::set_permissions(&actual, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&actual, vec![b' '; 8193]).unwrap();
    assert!(super::read(Some(&projected)).is_err());
}

use bytes::Bytes;
use sha2::{Digest, Sha256};
use std::io::Cursor;

fn pack(name: &str, data: &[u8]) -> Vec<u8> {
    let mut archive = Vec::new();
    let manifest = serde_json::json!({"schema":2,"version":"1","build_key":format!("sha256:{}", "a".repeat(64)),
        "files":{(name):{"size":data.len(),"sha256":format!("sha256:{}",hex::encode(Sha256::digest(data)))}}});
    for (name, bytes) in [
        ("bundle.json".to_string(), manifest.to_string().into_bytes()),
        (format!("files/{name}"), data.to_vec()),
    ] {
        let mut header = [0u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[124..136].copy_from_slice(format!("{:011o}\0", bytes.len()).as_bytes());
        header[148..156].fill(b' ');
        header[156] = b'0';
        header[257..265].copy_from_slice(b"ustar\x0000");
        let checksum: u32 = header.iter().copied().map(u32::from).sum();
        header[148..156].copy_from_slice(format!("{checksum:06o}\0 ").as_bytes());
        archive.extend_from_slice(&header);
        archive.extend_from_slice(&bytes);
        archive.resize(archive.len().next_multiple_of(512), 0);
    }
    archive.resize(archive.len() + 1024, 0);
    archive
}

fn standalone(tar: &[u8]) -> Vec<u8> {
    let mut binary = Vec::from(&b"candidate"[..]);
    binary.extend_from_slice(tar);
    binary.extend_from_slice(b"FCWEBUI1");
    binary.extend_from_slice(&(tar.len() as u64).to_le_bytes());
    binary.extend_from_slice(&Sha256::digest(tar));
    binary
}

#[test]
fn only_manifest_files_are_served_from_a_verified_tail() {
    let tar = pack("index.html", b"public page");
    let frame = standalone(&tar);
    let bytes = crate::trailer::read(&mut Cursor::new(&frame)).unwrap();
    let files = super::decode(bytes, "1").unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files["index.html"].as_ref(), b"public page");
    assert!(super::decode(Bytes::from(tar.clone()), "2").is_err());
    let mut corrupt = frame;
    corrupt[14] ^= 1;
    assert!(crate::trailer::read(&mut Cursor::new(corrupt)).is_err());
    let mut damaged = tar;
    let pos = damaged
        .windows(11)
        .position(|b| b == b"public page")
        .unwrap();
    damaged[pos] ^= 1;
    assert!(super::decode(Bytes::from(damaged), "1").is_err());
}

#[test]
fn a_short_binary_and_an_unbounded_tail_are_refused_before_allocation() {
    assert!(crate::trailer::read(&mut Cursor::new(b"ELF")).is_err());
    let mut frame = standalone(b"x");
    let at = frame.len() - 40;
    frame[at..at + 8].copy_from_slice(&u64::MAX.to_le_bytes());
    assert!(crate::trailer::read(&mut Cursor::new(frame)).is_err());
}

#[test]
fn truncated_files_extra_entries_and_links_are_refused() {
    let tar = pack("index.html", b"page");
    let mut extra = tar.clone();
    extra.extend_from_slice(&[0; 512]);
    assert!(super::decode(Bytes::from(extra), "1").is_err());
    let mut short = tar.clone();
    short.truncate(1025);
    assert!(super::decode(Bytes::from(short), "1").is_err());
    let mut link = tar;
    link[1024 + 156] = b'2';
    assert!(super::decode(Bytes::from(link), "1").is_err());
}

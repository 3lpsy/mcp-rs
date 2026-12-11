use super::body::{is_html, page_text};
use super::search::split_categories;
use std::collections::HashSet;

#[test]
fn untyped_body_sniffs_bytes_without_splitting_characters() {
    let mut body = vec![b'a'; 1023];
    body.extend_from_slice("é".as_bytes());
    assert!(!is_html("", &body));
    assert_eq!(page_text(&body, "", 5000).0.chars().count(), 1024);
    let mut invalid = vec![b'a'; 1023];
    invalid.push(0xff);
    assert_eq!(
        page_text(&invalid, "", 5000).0.chars().last(),
        Some('\u{FFFD}')
    );
    assert!(is_html("", b"<!doctype html><HTML><body>x</body></HTML>"));
}

fn parse_categories(raw: &str) -> HashSet<String> {
    raw.split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase())
        .collect()
}

#[test]
fn categories_split() {
    let known = parse_categories("general,news,images");
    let (kept, drop) = split_categories("news,Hocus,general", &known);
    assert_eq!(kept, vec!["news", "general"]);
    assert_eq!(drop, vec!["Hocus"]);
}

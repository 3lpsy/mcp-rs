use crate::strip::html_to_text;

/// Turns a fetched body into trimmed lines of text and says whether it was cut to `max_chars`.
pub(super) fn page_text(body: &[u8], ctype: &str, max_chars: usize) -> (String, bool) {
    let mut text = String::from_utf8_lossy(body).into_owned();
    if is_html(ctype, body) {
        text = html_to_text(&text);
    }
    // Cut by characters, never bytes, so a multibyte character cannot split.
    let pre_filter_cap = max_chars.saturating_mul(2);
    if text.chars().count() > pre_filter_cap {
        text = text.chars().take(pre_filter_cap).collect();
    }
    text = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let truncated = text.chars().count() > max_chars;
    if truncated {
        text = text.chars().take(max_chars).collect();
    }
    (text, truncated)
}

/// An untyped body is sniffed as raw bytes, which have no character boundary to land inside.
pub(super) fn is_html(ctype: &str, body: &[u8]) -> bool {
    ctype.contains("html")
        || (ctype.is_empty()
            && body[..body.len().min(1024)]
                .windows(5)
                .any(|w| w.eq_ignore_ascii_case(b"<html")))
}

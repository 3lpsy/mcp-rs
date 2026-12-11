/// Whether a value is an id and nothing else: short, and only letters, digits, `.`, `_`, `-`.
/// What does not pass is never attached to a span.
pub fn is_plain_id(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}

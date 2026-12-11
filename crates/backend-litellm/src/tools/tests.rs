use super::rows::{round6, row_date};
use super::spend::{validate_date, validate_month};

#[test]
fn round6_basic() {
    assert!((round6(1.234567) - 1.234567).abs() < 1e-9);
}

#[test]
fn date_validation() {
    assert!(validate_date("2026-04-23", "x").is_ok());
    assert!(validate_date("not-a-date", "x").is_err());
}

#[test]
fn month_validation() {
    assert_eq!(validate_month("2026-04").unwrap(), (2026, 4));
    assert!(validate_month("2026-13").is_err());
    assert!(validate_month("badformat").is_err());
}

#[test]
fn row_date_never_splits_a_character() {
    assert_eq!(
        row_date(&serde_json::json!({"startTime":"2026-04-2é3"})),
        None
    );
    assert_eq!(
        row_date(&serde_json::json!({"startTime":"2026-04-23 garbage"})).as_deref(),
        Some("2026-04-23")
    );
}

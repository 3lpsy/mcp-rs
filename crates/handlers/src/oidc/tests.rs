use super::provider::is_operator;
use serde_json::json;

mod management;

#[test]
fn role_must_belong_to_configured_project_and_signed_subject() {
    let profile = json!({"sub":"operator-subject","urn:zitadel:iam:org:project:other:roles":{"operator":{"org":"sample"}},"urn:zitadel:iam:org:project:expected:roles":{"reader":{"org":"sample"}}});
    assert!(!is_operator(
        &profile,
        "operator-subject",
        "expected",
        "operator"
    ));
    assert!(!is_operator(&profile, "someone-else", "other", "operator"));
    assert!(is_operator(
        &profile,
        "operator-subject",
        "other",
        "operator"
    ));
}

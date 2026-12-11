use std::collections::HashSet;
use subtle::ConstantTimeEq;

pub fn is_member_constant_time(set: &HashSet<String>, candidate: &str) -> bool {
    if candidate.len() != 64
        || !candidate
            .chars()
            .all(|c| matches!(c, '0'..='9' | 'a'..='f'))
    {
        return false;
    }
    let cand = candidate.as_bytes();
    for h in set {
        if h.len() == cand.len() && bool::from(h.as_bytes().ct_eq(cand)) {
            return true;
        }
    }
    false
}

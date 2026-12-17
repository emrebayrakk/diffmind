use sha2::{Digest, Sha256};

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

pub fn sha256_hex(input: &str) -> String {
    let mut h = Sha256::new();
    h.update(input.as_bytes());
    hex::encode(h.finalize())
}

/// Collapse whitespace for fuzzy textual comparisons.
pub fn normalize_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Rough token estimate (≈4 characters per token) used for chunk budgeting.
pub fn estimate_tokens(s: &str) -> usize {
    s.len().div_ceil(4)
}

/// Lowercased alphanumeric word set for similarity comparisons.
pub fn word_set(s: &str) -> std::collections::BTreeSet<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 2)
        .map(|w| w.to_string())
        .collect()
}

pub fn jaccard(a: &str, b: &str) -> f64 {
    let (sa, sb) = (word_set(a), word_set(b));
    if sa.is_empty() && sb.is_empty() {
        return 1.0;
    }
    let inter = sa.intersection(&sb).count() as f64;
    let union = sa.union(&sb).count() as f64;
    if union == 0.0 {
        0.0
    } else {
        inter / union
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jaccard_works() {
        assert!(jaccard("Potential SQL injection in query", "SQL injection in user query") > 0.5);
        assert!(jaccard("Null reference", "Race condition on counter") < 0.2);
    }
}

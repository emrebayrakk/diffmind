//! Redaction of secrets from any text that might be logged or shown to the user.

use once_cell::sync::Lazy;
use regex::Regex;

static PATTERNS: Lazy<Vec<Regex>> = Lazy::new(|| {
    [
        r"gh[pousr]_[A-Za-z0-9]{20,}",
        r"github_pat_[A-Za-z0-9_]{20,}",
        r"glpat-[A-Za-z0-9_\-]{16,}",
        r"gl(?:oas|dt|rt|cbt|ptt|ft|imt|agent|soat)-[A-Za-z0-9_\-]{16,}",
        r"sk-ant-[A-Za-z0-9_\-]{16,}",
        r"sk-(?:proj-)?[A-Za-z0-9_\-]{20,}",
        r"AIza[0-9A-Za-z_\-]{30,}",
        r"(?i)(authorization|private-token|x-api-key|x-goog-api-key|api[_-]?key|token|password|secret)(\s*[:=]\s*)(bearer\s+)?[^\s,;&]+",
    ]
    .iter()
    .map(|p| Regex::new(p).unwrap())
    .collect()
});

pub fn redact(input: &str) -> String {
    let mut out = input.to_string();
    for (i, re) in PATTERNS.iter().enumerate() {
        out = if i == PATTERNS.len() - 1 {
            re.replace_all(&out, "$1$2[REDACTED]").into_owned()
        } else {
            re.replace_all(&out, "[REDACTED]").into_owned()
        };
    }
    out
}

/// Redact a specific known secret value (e.g. a token we hold) in addition to patterns.
pub fn redact_value(input: &str, secret: &str) -> String {
    if secret.len() < 4 {
        return redact(input);
    }
    redact(&input.replace(secret, "[REDACTED]"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn redacts_known_token_shapes() {
        let s = "token ghp_abcdefghijklmnopqrstuvwxyz0123 and glpat-ABCDEFGHIJKLMNOPQRST and sk-ant-api03-abcdefghijklmnopqrstuv Authorization: Bearer abc.def";
        let r = redact(s);
        assert!(!r.contains("ghp_abc"));
        assert!(!r.contains("glpat-ABC"));
        assert!(!r.contains("sk-ant-api03"));
        assert!(!r.contains("abc.def"));
    }
    #[test]
    fn keeps_normal_text() {
        assert_eq!(redact("Review completed for PR 12"), "Review completed for PR 12");
    }
}

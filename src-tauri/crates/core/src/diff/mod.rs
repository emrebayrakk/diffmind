//! Diff engine: unified-diff parsing, line mapping, file filtering and token-aware chunking.

pub mod chunker;
pub mod filter;
pub mod mapper;
pub mod parser;

/// Normalize a repository path coming from AI output (quotes, backslashes, "./", leading "/").
pub fn normalize_path(p: &str) -> String {
    let mut s = p.trim().trim_matches('`').trim_matches('"').trim_matches('\'').replace('\\', "/");
    while let Some(rest) = s.strip_prefix("./") {
        s = rest.to_string();
    }
    while let Some(rest) = s.strip_prefix('/') {
        s = rest.to_string();
    }
    s
}

/// Variant with a git "a/" or "b/" prefix removed, used only as a fallback match.
pub fn strip_git_prefix(p: &str) -> Option<String> {
    p.strip_prefix("a/").or_else(|| p.strip_prefix("b/")).map(|s| s.to_string())
}

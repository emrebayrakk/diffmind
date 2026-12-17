//! Code hosting integrations. The review engine only sees the [`CodeHostingProvider`] trait.

pub mod github;
pub mod gitlab;
pub mod http;

use crate::models::*;
use crate::security::vault::{require, Vault};
use crate::Result;
use async_trait::async_trait;
use std::sync::Arc;

#[async_trait]
pub trait CodeHostingProvider: Send + Sync {
    fn platform(&self) -> Platform;
    async fn test_connection(&self) -> Result<ConnectionStatus>;
    async fn list_repositories(&self, filter: &RepositoryFilter) -> Result<Vec<RemoteRepository>>;
    async fn repository_languages(&self, repo: &RepoRef) -> Result<Vec<String>>;
    /// List review requests. Supports conditional requests via `query.etag` where available.
    async fn list_review_requests(&self, repo: &RepoRef, query: &ReviewRequestQuery) -> Result<ListResult<ReviewRequest>>;
    async fn get_review_request(&self, repo: &RepoRef, number: u64) -> Result<ReviewRequest>;
    async fn get_diff(&self, repo: &RepoRef, req: &ReviewRequest) -> Result<ParsedDiff>;
    async fn get_file_content(&self, repo: &RepoRef, path: &str, git_ref: &str) -> Result<Option<String>>;
    async fn get_existing_comments(&self, repo: &RepoRef, number: u64) -> Result<Vec<ExistingComment>>;
    async fn publish_review(&self, repo: &RepoRef, req: &PublishReviewRequest) -> Result<PublishReviewResponse>;
    /// Login of the authenticated user (for "assigned to me" filters).
    async fn current_user(&self) -> Result<String>;
    /// All file paths at `git_ref` (for the cached project memory). May be truncated for huge repos.
    async fn list_tree(&self, repo: &RepoRef, git_ref: &str) -> Result<Vec<String>>;
    /// Files changed between two commits, or `None` when the comparison is not possible
    /// (e.g. history was rewritten). Used for incremental re-reviews.
    async fn changed_files_between(&self, repo: &RepoRef, base: &str, head: &str) -> Result<Option<Vec<String>>>;
}

pub type SharedHosting = Arc<dyn CodeHostingProvider>;

/// Build an adapter for a stored connection. The token is read from the vault here and
/// handed only to the adapter; it never leaves Rust.
pub async fn for_connection(db: &crate::database::Db, vault: &Vault, connection_id: &str) -> Result<SharedHosting> {
    let c = crate::database::connections::get(db, vault, connection_id).await?;
    let cref = crate::database::connections::credential_ref(db, connection_id).await?;
    let token = require(vault, &cref, &format!("connection \"{}\"", c.name))?;
    build(c.platform, &c.base_url, &token)
}

pub fn build(platform: Platform, base_url: &str, token: &str) -> Result<SharedHosting> {
    Ok(match platform {
        Platform::Github => Arc::new(github::GitHub::new(base_url, token)?),
        Platform::Gitlab => Arc::new(gitlab::GitLab::new(base_url, token)?),
        Platform::Local => return Err(crate::AppError::Invalid("local projects have no hosting adapter".into())),
    })
}

/// Default markdown body for a finding comment.
pub fn format_finding_comment(f: &Finding, template: Option<&str>, lang: crate::i18n::Lang) -> String {
    let l = crate::i18n::labels(lang);
    let sev = crate::i18n::severity_label(lang, f.severity);
    if let Some(body) = &f.comment_body {
        if !body.trim().is_empty() {
            return body.clone();
        }
    }
    let icon = match f.severity {
        Severity::Critical => "🔴",
        Severity::High => "🟠",
        Severity::Medium => "🟡",
        Severity::Low => "🔵",
        Severity::Informational => "⚪",
    };
    if let Some(t) = template.filter(|t| !t.trim().is_empty()) {
        return t
            .replace("{{SEVERITY}}", sev)
            .replace("{{TITLE}}", &f.title)
            .replace("{{DESCRIPTION}}", &f.description)
            .replace("{{IMPACT}}", &f.impact)
            .replace("{{RECOMMENDATION}}", &f.recommendation)
            .replace("{{CONFIDENCE}}", &format!("{:.0}%", f.confidence * 100.0))
            .replace("{{CATEGORY}}", &f.category);
    }
    let mut s = format!("{icon} **{}** · {sev} · `{}`\n\n{}", f.title, f.category, f.description);
    if !f.impact.trim().is_empty() {
        s.push_str(&format!("\n\n**{}:** {}", l.impact, f.impact));
    }
    if !f.recommendation.trim().is_empty() {
        s.push_str(&format!("\n\n**{}:** {}", l.suggestion, f.recommendation));
    }
    if f.mapping.is_none() && !f.file_path.is_empty() {
        let loc = match (f.start_line, f.end_line) {
            (Some(s), Some(e)) if s != e => format!(" ({} {s}-{e})", l.lines),
            (_, Some(e)) | (Some(e), None) => format!(" ({} {e})", l.line),
            _ => String::new(),
        };
        s.push_str(&format!("\n\n`{}`{loc}", f.file_path));
    }
    s.push_str(&format!("\n\n<sub>{} · {} {:.0}%</sub>", l.footer, l.confidence, f.confidence * 100.0));
    s
}

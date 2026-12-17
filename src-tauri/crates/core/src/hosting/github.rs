//! GitHub.com / GitHub Enterprise Server adapter (REST API v3, version 2022-11-28).
//!
//! Fine-grained PAT permissions required (repository-scoped):
//! * Metadata: read (implicit) · Contents: read (files, raw content)
//! * Pull requests: read (listing/diff) and write (reviews, review comments, PR conversation comments)

use super::http::{self, next_link};
use super::CodeHostingProvider;
use crate::diff::parser::parse_file_patch;
use crate::models::*;
use crate::{AppError, Result};
use async_trait::async_trait;
use reqwest::{Client, Method, RequestBuilder};
use serde_json::{json, Value};
use tokio::sync::OnceCell;

pub struct GitHub {
    api: String,
    token: String,
    client: Client,
    login: OnceCell<String>,
}

pub fn api_base(base_url: &str) -> String {
    let b = base_url.trim_end_matches('/');
    if b.contains("api.github.com") || b.ends_with("/api/v3") {
        return b.to_string();
    }
    match url::Url::parse(b).ok().and_then(|u| u.host_str().map(|h| h.to_lowercase())) {
        Some(h) if h == "github.com" || h == "www.github.com" => "https://api.github.com".into(),
        _ => format!("{b}/api/v3"),
    }
}

fn enc_path(p: &str) -> String {
    p.split('/').map(|s| urlencoding::encode(s).into_owned()).collect::<Vec<_>>().join("/")
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_string()
}

impl GitHub {
    pub fn new(base_url: &str, token: &str) -> Result<Self> {
        Ok(Self { api: api_base(base_url), token: token.to_string(), client: http::client(60)?, login: OnceCell::new() })
    }

    fn req(&self, method: Method, path_or_url: &str) -> RequestBuilder {
        let url = if path_or_url.starts_with("http") { path_or_url.to_string() } else { format!("{}{}", self.api, path_or_url) };
        self.client
            .request(method, url)
            .bearer_auth(&self.token)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
    }

    async fn get_json(&self, path: &str) -> Result<Value> {
        let r = http::send("GitHub", 3, || self.req(Method::GET, path)).await?;
        Ok(r.json().await?)
    }

    /// Follow Link headers up to `max_pages`.
    async fn get_paged(&self, path: &str, max_pages: usize) -> Result<Vec<Value>> {
        let mut out = vec![];
        let mut next = Some(path.to_string());
        let mut pages = 0;
        while let Some(url) = next.take() {
            let r = http::send("GitHub", 3, || self.req(Method::GET, &url)).await?;
            next = next_link(r.headers());
            let v: Value = r.json().await?;
            if let Some(a) = v.as_array() {
                out.extend(a.iter().cloned());
            }
            pages += 1;
            if pages >= max_pages {
                break;
            }
        }
        Ok(out)
    }

    fn to_request(&self, v: &Value) -> ReviewRequest {
        let names = |k: &str| -> Vec<String> {
            v.get(k).and_then(|a| a.as_array()).map(|a| a.iter().map(|u| s(u, "login")).collect()).unwrap_or_default()
        };
        let merged_at = v.get("merged_at").and_then(|x| x.as_str()).map(String::from);
        let state = if merged_at.is_some() { RequestState::Merged } else if s(v, "state") == "closed" { RequestState::Closed } else { RequestState::Open };
        let user = v.get("user").cloned().unwrap_or(Value::Null);
        let base_sha = v.pointer("/base/sha").and_then(|x| x.as_str()).map(String::from);
        ReviewRequest {
            remote_id: v.get("id").map(|x| x.to_string()).unwrap_or_default(),
            number: v.get("number").and_then(|x| x.as_u64()).unwrap_or(0),
            title: s(v, "title"),
            description: v.get("body").and_then(|x| x.as_str()).map(String::from),
            author: s(&user, "login"),
            author_is_bot: s(&user, "type") == "Bot" || s(&user, "login").ends_with("[bot]"),
            assignees: names("assignees"),
            reviewers: names("requested_reviewers"),
            state,
            draft: v.get("draft").and_then(|x| x.as_bool()).unwrap_or(false),
            source_branch: v.pointer("/head/ref").and_then(|x| x.as_str()).unwrap_or_default().into(),
            target_branch: v.pointer("/base/ref").and_then(|x| x.as_str()).unwrap_or_default().into(),
            start_sha: base_sha.clone(),
            base_sha,
            head_sha: v.pointer("/head/sha").and_then(|x| x.as_str()).unwrap_or_default().into(),
            commit_count: v.get("commits").and_then(|x| x.as_u64()),
            changed_files: v.get("changed_files").and_then(|x| x.as_u64()),
            additions: v.get("additions").and_then(|x| x.as_u64()),
            deletions: v.get("deletions").and_then(|x| x.as_u64()),
            labels: v.get("labels").and_then(|a| a.as_array()).map(|a| a.iter().map(|l| s(l, "name")).collect()).unwrap_or_default(),
            milestone: v.pointer("/milestone/title").and_then(|x| x.as_str()).map(String::from),
            web_url: s(v, "html_url"),
            created_at: s(v, "created_at"),
            updated_at: s(v, "updated_at"),
            merged_at,
        }
    }

    fn inline_payload(c: &InlineComment) -> Value {
        let m = &c.mapping;
        let side = if m.side == DiffSide::New { "RIGHT" } else { "LEFT" };
        let path = match m.side {
            DiffSide::New => m.new_path.clone().unwrap_or_else(|| m.path.clone()),
            DiffSide::Old => m.old_path.clone().unwrap_or_else(|| m.path.clone()),
        };
        // GitHub expects the *new* path for renamed files on either side.
        let path = m.new_path.clone().unwrap_or(path);
        let mut p = json!({ "path": path, "body": c.body, "line": m.line, "side": side });
        if let Some(sl) = m.start_line {
            p["start_line"] = json!(sl);
            p["start_side"] = json!(side);
        }
        p
    }
}

#[async_trait]
impl CodeHostingProvider for GitHub {
    fn platform(&self) -> Platform {
        Platform::Github
    }

    async fn test_connection(&self) -> Result<ConnectionStatus> {
        let r = http::send("GitHub", 2, || self.req(Method::GET, "/user")).await?;
        let scopes = r
            .headers()
            .get("x-oauth-scopes")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
            .unwrap_or_default();
        let server_version = r.headers().get("x-github-enterprise-version").and_then(|v| v.to_str().ok()).map(String::from);
        let v: Value = r.json().await?;
        let login = s(&v, "login");
        let _ = self.login.set(login.clone());
        Ok(ConnectionStatus {
            ok: true,
            username: Some(login),
            display_name: v.get("name").and_then(|x| x.as_str()).map(String::from),
            avatar_url: v.get("avatar_url").and_then(|x| x.as_str()).map(String::from),
            server_version,
            scopes,
            message: None,
        })
    }

    async fn current_user(&self) -> Result<String> {
        self.login
            .get_or_try_init(|| async { Ok::<_, AppError>(s(&self.get_json("/user").await?, "login")) })
            .await
            .cloned()
    }

    async fn list_tree(&self, repo: &RepoRef, git_ref: &str) -> Result<Vec<String>> {
        self.tree(repo, git_ref).await
    }

    async fn changed_files_between(&self, repo: &RepoRef, base: &str, head: &str) -> Result<Option<Vec<String>>> {
        self.compare(repo, base, head).await
    }

    async fn list_repositories(&self, f: &RepositoryFilter) -> Result<Vec<RemoteRepository>> {
        let items = self.get_paged("/user/repos?per_page=100&sort=updated", 10).await?;
        let q = f.search.as_deref().map(str::to_lowercase).filter(|q| !q.is_empty());
        Ok(items
            .iter()
            .map(|v| RemoteRepository {
                remote_id: v.get("id").map(|x| x.to_string()).unwrap_or_default(),
                name: s(v, "name"),
                namespace: v.pointer("/owner/login").and_then(|x| x.as_str()).unwrap_or_default().into(),
                full_name: s(v, "full_name"),
                description: v.get("description").and_then(|x| x.as_str()).map(String::from),
                visibility: v.get("visibility").and_then(|x| x.as_str()).map(String::from).unwrap_or_else(|| {
                    if v.get("private").and_then(|x| x.as_bool()).unwrap_or(false) { "private".into() } else { "public".into() }
                }),
                default_branch: v.get("default_branch").and_then(|x| x.as_str()).map(String::from),
                web_url: s(v, "html_url"),
                primary_language: v.get("language").and_then(|x| x.as_str()).map(String::from),
                last_activity_at: v.get("pushed_at").and_then(|x| x.as_str()).map(String::from),
                archived: v.get("archived").and_then(|x| x.as_bool()).unwrap_or(false),
            })
            .filter(|r| q.as_ref().map(|q| r.full_name.to_lowercase().contains(q)).unwrap_or(true))
            .collect())
    }

    async fn repository_languages(&self, repo: &RepoRef) -> Result<Vec<String>> {
        let v = self.get_json(&format!("/repos/{}/languages", repo.full_name)).await?;
        let mut langs: Vec<(String, u64)> = v.as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_u64().unwrap_or(0))).collect()).unwrap_or_default();
        langs.sort_by(|a, b| b.1.cmp(&a.1));
        Ok(langs.into_iter().take(6).map(|(k, _)| k).collect())
    }

    async fn list_review_requests(&self, repo: &RepoRef, q: &ReviewRequestQuery) -> Result<ListResult<ReviewRequest>> {
        let state = match q.state.as_deref() {
            Some("closed") | Some("merged") => "closed",
            Some("all") => "all",
            _ => "open",
        };
        let per_page = q.per_page.unwrap_or(50).min(100);
        let path = format!("/repos/{}/pulls?state={state}&sort=updated&direction=desc&per_page={per_page}&page={}", repo.full_name, q.page.unwrap_or(1));
        let etag = q.etag.clone();
        let r = http::send("GitHub", 3, || {
            let mut b = self.req(Method::GET, &path);
            if let Some(e) = &etag {
                b = b.header("If-None-Match", e);
            }
            b
        })
        .await?;
        let new_etag = r.headers().get("etag").and_then(|v| v.to_str().ok()).map(String::from);
        if r.status() == reqwest::StatusCode::NOT_MODIFIED {
            return Ok(ListResult { items: vec![], not_modified: true, etag: new_etag.or(etag) });
        }
        let v: Value = r.json().await?;
        let mut items: Vec<ReviewRequest> = v.as_array().map(|a| a.iter().map(|p| self.to_request(p)).collect()).unwrap_or_default();
        if q.state.as_deref() == Some("merged") {
            items.retain(|r| r.state == RequestState::Merged);
        } else if q.state.as_deref() == Some("closed") {
            items.retain(|r| r.state == RequestState::Closed);
        }
        Ok(ListResult { items, not_modified: false, etag: new_etag })
    }

    async fn get_review_request(&self, repo: &RepoRef, number: u64) -> Result<ReviewRequest> {
        let v = self.get_json(&format!("/repos/{}/pulls/{number}", repo.full_name)).await?;
        Ok(self.to_request(&v))
    }

    async fn get_diff(&self, repo: &RepoRef, _req: &ReviewRequest) -> Result<ParsedDiff> {
        let files = self.get_paged(&format!("/repos/{}/pulls/{}/files?per_page=100", repo.full_name, _req.number), 30).await?;
        let mut out = ParsedDiff::default();
        for f in files {
            let filename = s(&f, "filename");
            let prev = f.get("previous_filename").and_then(|x| x.as_str()).map(String::from);
            let status = match s(&f, "status").as_str() {
                "added" => FileStatus::Added,
                "removed" => FileStatus::Deleted,
                "renamed" => FileStatus::Renamed,
                "copied" => FileStatus::Copied,
                _ => FileStatus::Modified,
            };
            let (old_path, new_path) = match status {
                FileStatus::Added => (None, Some(filename.clone())),
                FileStatus::Deleted => (Some(filename.clone()), None),
                FileStatus::Renamed | FileStatus::Copied => (prev.or(Some(filename.clone())), Some(filename.clone())),
                FileStatus::Modified => (Some(filename.clone()), Some(filename.clone())),
            };
            let patch = f.get("patch").and_then(|x| x.as_str()).unwrap_or("");
            let mut df = parse_file_patch(patch, old_path, new_path, status);
            if patch.is_empty() {
                df.additions = f.get("additions").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                df.deletions = f.get("deletions").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                df.patch_missing = df.additions + df.deletions > 0 || status == FileStatus::Modified;
                df.is_binary = df.additions + df.deletions == 0 && status != FileStatus::Renamed;
            }
            out.files.push(df);
        }
        Ok(out)
    }

    async fn get_file_content(&self, repo: &RepoRef, path: &str, git_ref: &str) -> Result<Option<String>> {
        let url = format!("/repos/{}/contents/{}?ref={}", repo.full_name, enc_path(path), urlencoding::encode(git_ref));
        let res = http::send("GitHub", 2, || self.req(Method::GET, &url).header("Accept", "application/vnd.github.raw+json")).await;
        match res {
            Ok(r) => {
                let bytes = r.bytes().await?;
                if bytes.len() > 2_000_000 {
                    return Ok(None);
                }
                Ok(String::from_utf8(bytes.to_vec()).ok())
            }
            Err(AppError::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    async fn get_existing_comments(&self, repo: &RepoRef, number: u64) -> Result<Vec<ExistingComment>> {
        let mut out = vec![];
        for c in self.get_paged(&format!("/repos/{}/pulls/{number}/comments?per_page=100", repo.full_name), 10).await? {
            out.push(ExistingComment {
                id: c.get("id").map(|x| x.to_string()).unwrap_or_default(),
                author: c.pointer("/user/login").and_then(|x| x.as_str()).unwrap_or_default().into(),
                body: s(&c, "body"),
                path: c.get("path").and_then(|x| x.as_str()).map(String::from),
                line: c.get("line").and_then(|x| x.as_u64()).map(|n| n as u32),
                side: c.get("side").and_then(|x| x.as_str()).map(String::from),
                created_at: s(&c, "created_at"),
                kind: "review_comment".into(),
                resolved: None,
                discussion_id: c.get("pull_request_review_id").map(|x| x.to_string()),
            });
        }
        for c in self.get_paged(&format!("/repos/{}/issues/{number}/comments?per_page=100", repo.full_name), 10).await? {
            out.push(ExistingComment {
                id: c.get("id").map(|x| x.to_string()).unwrap_or_default(),
                author: c.pointer("/user/login").and_then(|x| x.as_str()).unwrap_or_default().into(),
                body: s(&c, "body"),
                path: None,
                line: None,
                side: None,
                created_at: s(&c, "created_at"),
                kind: "general".into(),
                resolved: None,
                discussion_id: None,
            });
        }
        for r in self.get_paged(&format!("/repos/{}/pulls/{number}/reviews?per_page=100", repo.full_name), 5).await? {
            let body = s(&r, "body");
            if body.trim().is_empty() {
                continue;
            }
            out.push(ExistingComment {
                id: r.get("id").map(|x| x.to_string()).unwrap_or_default(),
                author: r.pointer("/user/login").and_then(|x| x.as_str()).unwrap_or_default().into(),
                body,
                path: None,
                line: None,
                side: None,
                created_at: s(&r, "submitted_at"),
                kind: format!("review:{}", s(&r, "state").to_lowercase()),
                resolved: None,
                discussion_id: None,
            });
        }
        out.sort_by(|a, b| a.created_at.cmp(&b.created_at));
        Ok(out)
    }

    async fn publish_review(&self, repo: &RepoRef, req: &PublishReviewRequest) -> Result<PublishReviewResponse> {
        // Stale SHA protection: never publish against a head that moved.
        let current = self.get_review_request(repo, req.number).await?;
        if current.head_sha != req.head_sha {
            return Err(AppError::Stale(format!(
                "PR #{} head moved from {} to {}; re-run the review before publishing",
                req.number,
                &req.head_sha[..req.head_sha.len().min(8)],
                &current.head_sha[..current.head_sha.len().min(8)]
            )));
        }
        let mut results = vec![];
        let mut review_id = None;

        if !req.inline.is_empty() || req.summary.is_some() {
            // One review, event COMMENT (never APPROVE / REQUEST_CHANGES).
            let payload = json!({
                "commit_id": req.head_sha,
                "body": req.summary.clone().unwrap_or_default(),
                "event": "COMMENT",
                "comments": req.inline.iter().map(Self::inline_payload).collect::<Vec<_>>(),
            });
            let path = format!("/repos/{}/pulls/{}/reviews", repo.full_name, req.number);
            match http::send("GitHub", 1, || self.req(Method::POST, &path).json(&payload)).await {
                Ok(r) => {
                    let v: Value = r.json().await?;
                    let id = v.get("id").map(|x| x.to_string());
                    let url = v.get("html_url").and_then(|x| x.as_str()).map(String::from);
                    review_id = id.clone();
                    if req.summary.is_some() {
                        results.push(CommentPublishResult { finding_id: None, kind: "summary".into(), ok: true, remote_id: id.clone(), url: url.clone(), error: None });
                    }
                    for c in &req.inline {
                        results.push(CommentPublishResult { finding_id: c.finding_id.clone(), kind: "inline".into(), ok: true, remote_id: id.clone(), url: url.clone(), error: None });
                    }
                }
                Err(e) if !req.inline.is_empty() => {
                    // Batch rejected (e.g. one position invalid). Fall back to individual comments so each
                    // comment gets an independent status.
                    tracing::warn!("GitHub batch review failed, falling back to individual comments: {e}");
                    let path = format!("/repos/{}/pulls/{}/comments", repo.full_name, req.number);
                    for c in &req.inline {
                        let mut p = Self::inline_payload(c);
                        p["commit_id"] = json!(req.head_sha);
                        match http::send("GitHub", 1, || self.req(Method::POST, &path).json(&p)).await {
                            Ok(r) => {
                                let v: Value = r.json().await.unwrap_or_default();
                                results.push(CommentPublishResult { finding_id: c.finding_id.clone(), kind: "inline".into(), ok: true, remote_id: v.get("id").map(|x| x.to_string()), url: v.get("html_url").and_then(|x| x.as_str()).map(String::from), error: None });
                            }
                            Err(e) => results.push(CommentPublishResult { finding_id: c.finding_id.clone(), kind: "inline".into(), ok: false, remote_id: None, url: None, error: Some(e.to_string()) }),
                        }
                    }
                    if let Some(summary) = &req.summary {
                        results.push(self.issue_comment(repo, req.number, summary, None, "summary").await);
                    }
                }
                Err(e) => {
                    results.push(CommentPublishResult { finding_id: None, kind: "summary".into(), ok: false, remote_id: None, url: None, error: Some(e.to_string()) });
                }
            }
        }
        for g in &req.general {
            results.push(self.issue_comment(repo, req.number, &g.body, g.finding_id.clone(), "general").await);
        }
        Ok(PublishReviewResponse { review_id, results })
    }
}

impl GitHub {
    async fn tree(&self, repo: &RepoRef, git_ref: &str) -> Result<Vec<String>> {
        let v = self.get_json(&format!("/repos/{}/git/trees/{}?recursive=1", repo.full_name, urlencoding::encode(git_ref))).await?;
        Ok(v.get("tree")
            .and_then(|t| t.as_array())
            .map(|a| a.iter().filter(|e| e.get("type").and_then(|x| x.as_str()) == Some("blob")).filter_map(|e| e.get("path").and_then(|p| p.as_str()).map(String::from)).collect())
            .unwrap_or_default())
    }

    async fn compare(&self, repo: &RepoRef, base: &str, head: &str) -> Result<Option<Vec<String>>> {
        match self.get_json(&format!("/repos/{}/compare/{}...{}", repo.full_name, base, head)).await {
            Ok(v) => {
                // Only a fast-forward ("ahead") comparison is a valid incremental base.
                if v.get("status").and_then(|s| s.as_str()) != Some("ahead") {
                    return Ok(None);
                }
                Ok(v.get("files").and_then(|f| f.as_array()).map(|a| a.iter().filter_map(|f| f.get("filename").and_then(|x| x.as_str()).map(String::from)).collect()))
            }
            Err(AppError::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    async fn issue_comment(&self, repo: &RepoRef, number: u64, body: &str, finding_id: Option<String>, kind: &str) -> CommentPublishResult {
        let path = format!("/repos/{}/issues/{number}/comments", repo.full_name);
        let payload = json!({ "body": body });
        match http::send("GitHub", 1, || self.req(Method::POST, &path).json(&payload)).await {
            Ok(r) => {
                let v: Value = r.json().await.unwrap_or_default();
                CommentPublishResult { finding_id, kind: kind.into(), ok: true, remote_id: v.get("id").map(|x| x.to_string()), url: v.get("html_url").and_then(|x| x.as_str()).map(String::from), error: None }
            }
            Err(e) => CommentPublishResult { finding_id, kind: kind.into(), ok: false, remote_id: None, url: None, error: Some(e.to_string()) },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn api_base_resolution() {
        assert_eq!(api_base("https://github.com"), "https://api.github.com");
        assert_eq!(api_base("https://ghe.corp.local/"), "https://ghe.corp.local/api/v3");
        assert_eq!(api_base("http://127.0.0.1:9999/api/v3"), "http://127.0.0.1:9999/api/v3");
    }
}

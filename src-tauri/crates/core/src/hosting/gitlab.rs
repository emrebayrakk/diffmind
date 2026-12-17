//! GitLab.com / self-managed GitLab adapter (REST API v4).
//!
//! Token scopes: `read_api` for read-only usage; `api` is required to create notes/discussions.

use super::http::{self, next_link};
use super::CodeHostingProvider;
use crate::diff::parser::parse_file_patch;
use crate::models::*;
use crate::{AppError, Result};
use async_trait::async_trait;
use reqwest::{Client, Method, RequestBuilder};
use serde_json::{json, Value};
use tokio::sync::OnceCell;

pub struct GitLab {
    api: String,
    token: String,
    client: Client,
    login: OnceCell<String>,
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_string()
}

fn looks_like_bot(username: &str) -> bool {
    let u = username.to_lowercase();
    u.ends_with("[bot]") || u.ends_with("-bot") || u.ends_with("_bot") || (u.starts_with("project_") && u.contains("_bot")) || (u.starts_with("group_") && u.contains("_bot"))
}

impl GitLab {
    pub fn new(base_url: &str, token: &str) -> Result<Self> {
        let b = base_url.trim_end_matches('/');
        let api = if b.ends_with("/api/v4") { b.to_string() } else { format!("{b}/api/v4") };
        Ok(Self { api, token: token.to_string(), client: http::client(60)?, login: OnceCell::new() })
    }

    fn req(&self, method: Method, path_or_url: &str) -> RequestBuilder {
        let url = if path_or_url.starts_with("http") { path_or_url.to_string() } else { format!("{}{}", self.api, path_or_url) };
        self.client.request(method, url).header("PRIVATE-TOKEN", &self.token)
    }

    async fn get_json(&self, path: &str) -> Result<Value> {
        let r = http::send("GitLab", 3, || self.req(Method::GET, path)).await?;
        Ok(r.json().await?)
    }

    async fn get_paged(&self, path: &str, max_pages: usize) -> Result<Vec<Value>> {
        let mut out = vec![];
        let mut next = Some(path.to_string());
        let mut pages = 0;
        while let Some(url) = next.take() {
            let r = http::send("GitLab", 3, || self.req(Method::GET, &url)).await?;
            next = next_link(r.headers()).or_else(|| {
                // Fallback to X-Next-Page when Link is absent (some proxies strip it).
                let np = r.headers().get("x-next-page").and_then(|v| v.to_str().ok()).filter(|v| !v.is_empty())?.to_string();
                let base = url.split("&page=").next().unwrap_or(&url).to_string();
                Some(format!("{base}&page={np}"))
            });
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

    fn pid(repo: &RepoRef) -> String {
        if !repo.remote_id.is_empty() {
            repo.remote_id.clone()
        } else {
            urlencoding::encode(&repo.full_name).into_owned()
        }
    }

    fn to_request(&self, v: &Value) -> ReviewRequest {
        let names = |k: &str| -> Vec<String> {
            v.get(k).and_then(|a| a.as_array()).map(|a| a.iter().map(|u| s(u, "username")).collect()).unwrap_or_default()
        };
        let state = match s(v, "state").as_str() {
            "merged" => RequestState::Merged,
            "closed" | "locked" => RequestState::Closed,
            _ => RequestState::Open,
        };
        let author = v.pointer("/author/username").and_then(|x| x.as_str()).unwrap_or_default().to_string();
        let changes = v.get("changes_count").and_then(|x| x.as_str().map(|s| s.trim_end_matches('+').parse::<u64>().ok()).unwrap_or_else(|| x.as_u64()));
        ReviewRequest {
            remote_id: v.get("id").map(|x| x.to_string()).unwrap_or_default(),
            number: v.get("iid").and_then(|x| x.as_u64()).unwrap_or(0),
            title: s(v, "title"),
            description: v.get("description").and_then(|x| x.as_str()).map(String::from),
            author_is_bot: looks_like_bot(&author) || v.pointer("/author/bot").and_then(|x| x.as_bool()).unwrap_or(false),
            author,
            assignees: names("assignees"),
            reviewers: names("reviewers"),
            state,
            draft: v.get("draft").and_then(|x| x.as_bool()).or_else(|| v.get("work_in_progress").and_then(|x| x.as_bool())).unwrap_or(false),
            source_branch: s(v, "source_branch"),
            target_branch: s(v, "target_branch"),
            base_sha: v.pointer("/diff_refs/base_sha").and_then(|x| x.as_str()).map(String::from),
            start_sha: v.pointer("/diff_refs/start_sha").and_then(|x| x.as_str()).map(String::from),
            head_sha: v.pointer("/diff_refs/head_sha").and_then(|x| x.as_str()).map(String::from).unwrap_or_else(|| s(v, "sha")),
            commit_count: None,
            changed_files: changes,
            additions: None,
            deletions: None,
            labels: v.get("labels").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|l| l.as_str().map(String::from).or_else(|| l.get("name").and_then(|n| n.as_str()).map(String::from))).collect()).unwrap_or_default(),
            milestone: v.pointer("/milestone/title").and_then(|x| x.as_str()).map(String::from),
            web_url: s(v, "web_url"),
            created_at: s(v, "created_at"),
            updated_at: s(v, "updated_at"),
            merged_at: v.get("merged_at").and_then(|x| x.as_str()).map(String::from),
        }
    }

    fn diff_entry(f: &Value) -> DiffFile {
        let old_path = s(f, "old_path");
        let new_path = s(f, "new_path");
        let status = if f.get("new_file").and_then(|x| x.as_bool()).unwrap_or(false) {
            FileStatus::Added
        } else if f.get("deleted_file").and_then(|x| x.as_bool()).unwrap_or(false) {
            FileStatus::Deleted
        } else if f.get("renamed_file").and_then(|x| x.as_bool()).unwrap_or(false) {
            FileStatus::Renamed
        } else {
            FileStatus::Modified
        };
        let (o, n) = match status {
            FileStatus::Added => (None, Some(new_path)),
            FileStatus::Deleted => (Some(old_path), None),
            _ => (Some(old_path), Some(new_path)),
        };
        let diff = s(f, "diff");
        let mut df = parse_file_patch(&diff, o, n, status);
        let too_large = f.get("too_large").and_then(|x| x.as_bool()).unwrap_or(false) || f.get("collapsed").and_then(|x| x.as_bool()).unwrap_or(false);
        if diff.starts_with("Binary files") {
            df.is_binary = true;
            df.patch_missing = false;
        } else if too_large || (diff.is_empty() && status == FileStatus::Modified) {
            df.patch_missing = true;
        }
        df
    }

    /// Latest MR diff version (base/start/head SHAs used for inline positions).
    pub async fn latest_version(&self, repo: &RepoRef, iid: u64) -> Result<Option<(String, String, String)>> {
        let v = self.get_json(&format!("/projects/{}/merge_requests/{iid}/versions", Self::pid(repo))).await?;
        Ok(v.as_array().and_then(|a| a.first()).map(|x| (s(x, "base_commit_sha"), s(x, "start_commit_sha"), s(x, "head_commit_sha"))))
    }

    fn position(req: &PublishReviewRequest, m: &LineMapping, base: &str, start: &str, head: &str) -> Value {
        let mut pos = json!({
            "position_type": "text",
            "base_sha": base,
            "start_sha": start,
            "head_sha": head,
            "old_path": m.old_path.clone().or_else(|| m.new_path.clone()).unwrap_or_else(|| m.path.clone()),
            "new_path": m.new_path.clone().or_else(|| m.old_path.clone()).unwrap_or_else(|| m.path.clone()),
        });
        let _ = req;
        match m.line_kind {
            LineKind::Add => pos["new_line"] = json!(m.new_line),
            LineKind::Del => pos["old_line"] = json!(m.old_line),
            LineKind::Context => {
                pos["new_line"] = json!(m.new_line);
                pos["old_line"] = json!(m.old_line);
            }
        }
        pos
    }

    async fn note(&self, repo: &RepoRef, iid: u64, body: &str, finding_id: Option<String>, kind: &str) -> CommentPublishResult {
        let path = format!("/projects/{}/merge_requests/{iid}/notes", Self::pid(repo));
        let payload = json!({ "body": body });
        match http::send("GitLab", 1, || self.req(Method::POST, &path).json(&payload)).await {
            Ok(r) => {
                let v: Value = r.json().await.unwrap_or_default();
                CommentPublishResult { finding_id, kind: kind.into(), ok: true, remote_id: v.get("id").map(|x| x.to_string()), url: None, error: None }
            }
            Err(e) => CommentPublishResult { finding_id, kind: kind.into(), ok: false, remote_id: None, url: None, error: Some(e.to_string()) },
        }
    }
}

#[async_trait]
impl CodeHostingProvider for GitLab {
    fn platform(&self) -> Platform {
        Platform::Gitlab
    }

    async fn test_connection(&self) -> Result<ConnectionStatus> {
        let v = self.get_json("/user").await?;
        let login = s(&v, "username");
        let _ = self.login.set(login.clone());
        let server_version = self.get_json("/version").await.ok().and_then(|x| x.get("version").and_then(|v| v.as_str()).map(String::from));
        // personal_access_tokens/self returns token scopes (GitLab 15.5+). Optional.
        let scopes = self
            .get_json("/personal_access_tokens/self")
            .await
            .ok()
            .and_then(|t| t.get("scopes").and_then(|s| s.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()))
            .unwrap_or_default();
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
            .get_or_try_init(|| async { Ok::<_, AppError>(s(&self.get_json("/user").await?, "username")) })
            .await
            .cloned()
    }

    async fn list_tree(&self, repo: &RepoRef, git_ref: &str) -> Result<Vec<String>> {
        let items = self
            .get_paged(&format!("/projects/{}/repository/tree?recursive=true&per_page=100&ref={}", Self::pid(repo), urlencoding::encode(git_ref)), 30)
            .await?;
        Ok(items.iter().filter(|e| e.get("type").and_then(|x| x.as_str()) == Some("blob")).filter_map(|e| e.get("path").and_then(|p| p.as_str()).map(String::from)).collect())
    }

    async fn changed_files_between(&self, repo: &RepoRef, base: &str, head: &str) -> Result<Option<Vec<String>>> {
        let path = format!("/projects/{}/repository/compare?from={}&to={}&straight=true", Self::pid(repo), urlencoding::encode(base), urlencoding::encode(head));
        match self.get_json(&path).await {
            Ok(v) => {
                // `from` must be an ancestor of `to`; otherwise the history was rewritten.
                let commits = v.get("commits").and_then(|c| c.as_array()).map(|a| a.len()).unwrap_or(0);
                if commits == 0 && base != head {
                    return Ok(None);
                }
                Ok(v.get("diffs").and_then(|d| d.as_array()).map(|a| {
                    a.iter().filter_map(|d| d.get("new_path").or(d.get("old_path")).and_then(|x| x.as_str()).map(String::from)).collect()
                }))
            }
            Err(AppError::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    async fn list_repositories(&self, f: &RepositoryFilter) -> Result<Vec<RemoteRepository>> {
        let mut path = "/projects?membership=true&archived=false&order_by=last_activity_at&sort=desc&per_page=100".to_string();
        if let Some(q) = f.search.as_deref().filter(|q| !q.is_empty()) {
            path.push_str(&format!("&search={}", urlencoding::encode(q)));
        }
        let items = self.get_paged(&path, 10).await?;
        Ok(items
            .iter()
            .map(|v| RemoteRepository {
                remote_id: v.get("id").map(|x| x.to_string()).unwrap_or_default(),
                name: s(v, "path"),
                namespace: v.pointer("/namespace/full_path").and_then(|x| x.as_str()).unwrap_or_default().into(),
                full_name: s(v, "path_with_namespace"),
                description: v.get("description").and_then(|x| x.as_str()).map(String::from),
                visibility: s(v, "visibility"),
                default_branch: v.get("default_branch").and_then(|x| x.as_str()).map(String::from),
                web_url: s(v, "web_url"),
                primary_language: None,
                last_activity_at: v.get("last_activity_at").and_then(|x| x.as_str()).map(String::from),
                archived: v.get("archived").and_then(|x| x.as_bool()).unwrap_or(false),
            })
            .collect())
    }

    async fn repository_languages(&self, repo: &RepoRef) -> Result<Vec<String>> {
        let v = self.get_json(&format!("/projects/{}/languages", Self::pid(repo))).await?;
        let mut langs: Vec<(String, f64)> = v.as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_f64().unwrap_or(0.0))).collect()).unwrap_or_default();
        langs.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        Ok(langs.into_iter().take(6).map(|(k, _)| k).collect())
    }

    async fn list_review_requests(&self, repo: &RepoRef, q: &ReviewRequestQuery) -> Result<ListResult<ReviewRequest>> {
        let state = match q.state.as_deref() {
            Some("closed") => "closed",
            Some("merged") => "merged",
            Some("all") => "all",
            _ => "opened",
        };
        let mut path = format!(
            "/projects/{}/merge_requests?state={state}&order_by=updated_at&sort=desc&per_page={}&page={}",
            Self::pid(repo),
            q.per_page.unwrap_or(50).min(100),
            q.page.unwrap_or(1)
        );
        if let Some(after) = &q.updated_after {
            path.push_str(&format!("&updated_after={}", urlencoding::encode(after)));
        }
        let v = self.get_json(&path).await?;
        let items = v.as_array().map(|a| a.iter().map(|m| self.to_request(m)).collect()).unwrap_or_default();
        Ok(ListResult { items, not_modified: false, etag: None })
    }

    async fn get_review_request(&self, repo: &RepoRef, iid: u64) -> Result<ReviewRequest> {
        let v = self.get_json(&format!("/projects/{}/merge_requests/{iid}", Self::pid(repo))).await?;
        Ok(self.to_request(&v))
    }

    async fn get_diff(&self, repo: &RepoRef, req: &ReviewRequest) -> Result<ParsedDiff> {
        let pid = Self::pid(repo);
        let files = match self.get_paged(&format!("/projects/{pid}/merge_requests/{}/diffs?per_page=50", req.number), 60).await {
            Ok(f) => f,
            // GitLab < 15.7: fall back to the deprecated /changes endpoint.
            Err(AppError::NotFound(_)) => {
                let v = self.get_json(&format!("/projects/{pid}/merge_requests/{}/changes", req.number)).await?;
                v.get("changes").and_then(|c| c.as_array()).cloned().unwrap_or_default()
            }
            Err(e) => return Err(e),
        };
        Ok(ParsedDiff { files: files.iter().map(Self::diff_entry).collect() })
    }

    async fn get_file_content(&self, repo: &RepoRef, path: &str, git_ref: &str) -> Result<Option<String>> {
        let url = format!("/projects/{}/repository/files/{}/raw?ref={}", Self::pid(repo), urlencoding::encode(path), urlencoding::encode(git_ref));
        match http::send("GitLab", 2, || self.req(Method::GET, &url)).await {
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

    async fn get_existing_comments(&self, repo: &RepoRef, iid: u64) -> Result<Vec<ExistingComment>> {
        let discussions = self.get_paged(&format!("/projects/{}/merge_requests/{iid}/discussions?per_page=100", Self::pid(repo)), 10).await?;
        let mut out = vec![];
        for d in discussions {
            let did = s(&d, "id");
            for n in d.get("notes").and_then(|x| x.as_array()).cloned().unwrap_or_default() {
                if n.get("system").and_then(|x| x.as_bool()).unwrap_or(false) {
                    continue;
                }
                let pos = n.get("position");
                out.push(ExistingComment {
                    id: n.get("id").map(|x| x.to_string()).unwrap_or_default(),
                    author: n.pointer("/author/username").and_then(|x| x.as_str()).unwrap_or_default().into(),
                    body: s(&n, "body"),
                    path: pos.and_then(|p| p.get("new_path").or(p.get("old_path"))).and_then(|x| x.as_str()).map(String::from),
                    line: pos.and_then(|p| p.get("new_line").and_then(|x| x.as_u64()).or_else(|| p.get("old_line").and_then(|x| x.as_u64()))).map(|n| n as u32),
                    side: pos.map(|p| if p.get("new_line").map(|x| !x.is_null()).unwrap_or(false) { "new".into() } else { "old".into() }),
                    created_at: s(&n, "created_at"),
                    kind: if pos.is_some() { "inline".into() } else { "general".into() },
                    resolved: if n.get("resolvable").and_then(|x| x.as_bool()).unwrap_or(false) { n.get("resolved").and_then(|x| x.as_bool()) } else { None },
                    discussion_id: Some(did.clone()),
                });
            }
        }
        Ok(out)
    }

    async fn publish_review(&self, repo: &RepoRef, req: &PublishReviewRequest) -> Result<PublishReviewResponse> {
        let current = self.get_review_request(repo, req.number).await?;
        if current.head_sha != req.head_sha {
            return Err(AppError::Stale(format!("MR !{} has new commits; re-run the review before publishing", req.number)));
        }
        // Use the latest diff version SHAs, verifying the head matches what we reviewed.
        let (base, start, head) = match self.latest_version(repo, req.number).await? {
            Some((b, s, h)) if h == req.head_sha => (b, s, h),
            Some(_) => return Err(AppError::Stale(format!("MR !{} latest diff version does not match the reviewed head", req.number))),
            None => (
                req.base_sha.clone().unwrap_or_default(),
                req.start_sha.clone().or(req.base_sha.clone()).unwrap_or_default(),
                req.head_sha.clone(),
            ),
        };
        let mut results = vec![];
        if let Some(summary) = &req.summary {
            results.push(self.note(repo, req.number, summary, None, "summary").await);
        }
        let path = format!("/projects/{}/merge_requests/{}/discussions", Self::pid(repo), req.number);
        for c in &req.inline {
            let payload = json!({ "body": c.body, "position": Self::position(req, &c.mapping, &base, &start, &head) });
            let r = match http::send("GitLab", 1, || self.req(Method::POST, &path).json(&payload)).await {
                Ok(r) => {
                    let v: Value = r.json().await.unwrap_or_default();
                    CommentPublishResult { finding_id: c.finding_id.clone(), kind: "inline".into(), ok: true, remote_id: v.get("id").and_then(|x| x.as_str()).map(String::from), url: None, error: None }
                }
                Err(e) => CommentPublishResult { finding_id: c.finding_id.clone(), kind: "inline".into(), ok: false, remote_id: None, url: None, error: Some(e.to_string()) },
            };
            results.push(r);
        }
        for g in &req.general {
            results.push(self.note(repo, req.number, &g.body, g.finding_id.clone(), "general").await);
        }
        Ok(PublishReviewResponse { review_id: None, results })
    }
}

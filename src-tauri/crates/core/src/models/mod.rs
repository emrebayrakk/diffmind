//! Platform-independent domain models. Every struct crossing the IPC boundary is camelCase.

mod diff;
mod findings;
mod settings;

pub use diff::*;
pub use findings::*;
pub use settings::*;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Github,
    Gitlab,
    Local,
}

impl Platform {
    pub fn as_str(&self) -> &'static str {
        match self {
            Platform::Github => "github",
            Platform::Gitlab => "gitlab",
            Platform::Local => "local",
        }
    }
    pub fn parse(s: &str) -> crate::Result<Self> {
        match s {
            "github" => Ok(Platform::Github),
            "gitlab" => Ok(Platform::Gitlab),
            "local" => Ok(Platform::Local),
            o => Err(crate::AppError::Invalid(format!("unknown platform {o}"))),
        }
    }
}

/// A connection to a hosting account. The token lives in the OS vault under `credential_ref`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub id: String,
    pub platform: Platform,
    pub name: String,
    /// Web base URL, e.g. https://github.com, https://ghe.corp.local, https://gitlab.example.com
    pub base_url: String,
    pub username: Option<String>,
    pub status: String,
    pub has_credential: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionStatus {
    pub ok: bool,
    pub username: Option<String>,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub server_version: Option<String>,
    pub scopes: Vec<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRepository {
    pub remote_id: String,
    pub name: String,
    pub namespace: String,
    pub full_name: String,
    pub description: Option<String>,
    pub visibility: String,
    pub default_branch: Option<String>,
    pub web_url: String,
    pub primary_language: Option<String>,
    pub last_activity_at: Option<String>,
    pub archived: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryFilter {
    pub search: Option<String>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub platform: Platform,
    pub connection_id: Option<String>,
    pub remote_id: String,
    pub name: String,
    pub namespace: String,
    pub default_branch: Option<String>,
    pub web_url: Option<String>,
    pub description: Option<String>,
    pub languages: Vec<String>,
    pub visibility: Option<String>,
    pub favorite: bool,
    pub local_path: Option<String>,
    pub created_at: String,
    pub last_synced_at: Option<String>,
}

impl Project {
    pub fn repo_ref(&self) -> RepoRef {
        RepoRef {
            remote_id: self.remote_id.clone(),
            full_name: if self.namespace.is_empty() {
                self.name.clone()
            } else {
                format!("{}/{}", self.namespace, self.name)
            },
        }
    }
}

/// Minimal identity a hosting adapter needs to address a repository.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoRef {
    /// GitHub: numeric repo id (unused for routing). GitLab: numeric project id.
    pub remote_id: String,
    /// GitHub: "owner/repo". GitLab: "group/sub/project".
    pub full_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RequestState {
    #[default]
    Open,
    Closed,
    Merged,
}

impl RequestState {
    pub fn as_str(&self) -> &'static str {
        match self {
            RequestState::Open => "open",
            RequestState::Closed => "closed",
            RequestState::Merged => "merged",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "closed" => RequestState::Closed,
            "merged" => RequestState::Merged,
            _ => RequestState::Open,
        }
    }
}

/// Normalized Pull Request / Merge Request.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReviewRequest {
    /// GitHub PR node id / GitLab MR global id.
    pub remote_id: String,
    /// GitHub PR number / GitLab MR IID.
    pub number: u64,
    pub title: String,
    pub description: Option<String>,
    pub author: String,
    pub author_is_bot: bool,
    pub assignees: Vec<String>,
    pub reviewers: Vec<String>,
    pub state: RequestState,
    pub draft: bool,
    pub source_branch: String,
    pub target_branch: String,
    pub base_sha: Option<String>,
    /// GitLab diff_refs.start_sha (GitHub: equals base sha).
    pub start_sha: Option<String>,
    pub head_sha: String,
    pub commit_count: Option<u64>,
    pub changed_files: Option<u64>,
    pub additions: Option<u64>,
    pub deletions: Option<u64>,
    pub labels: Vec<String>,
    pub milestone: Option<String>,
    pub web_url: String,
    pub created_at: String,
    pub updated_at: String,
    pub merged_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReviewRequestQuery {
    /// open | closed | merged | all
    pub state: Option<String>,
    pub updated_after: Option<String>,
    pub per_page: Option<u32>,
    pub page: Option<u32>,
    /// Conditional-request token from the previous poll (GitHub ETag).
    pub etag: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExistingComment {
    pub id: String,
    pub author: String,
    pub body: String,
    pub path: Option<String>,
    pub line: Option<u32>,
    pub side: Option<String>,
    pub created_at: String,
    pub kind: String,
    pub resolved: Option<bool>,
    pub discussion_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InlineComment {
    pub finding_id: Option<String>,
    pub body: String,
    pub mapping: LineMapping,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneralComment {
    pub finding_id: Option<String>,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishReviewRequest {
    pub number: u64,
    /// The head SHA the findings were computed against. Adapters must reject if stale.
    pub head_sha: String,
    pub base_sha: Option<String>,
    pub start_sha: Option<String>,
    pub summary: Option<String>,
    pub inline: Vec<InlineComment>,
    pub general: Vec<GeneralComment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentPublishResult {
    pub finding_id: Option<String>,
    pub kind: String,
    pub ok: bool,
    pub remote_id: Option<String>,
    pub url: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishReviewResponse {
    pub review_id: Option<String>,
    pub results: Vec<CommentPublishResult>,
}

/// Result of a list call that supports conditional requests.
#[derive(Debug, Clone)]
pub struct ListResult<T> {
    pub items: Vec<T>,
    pub not_modified: bool,
    pub etag: Option<String>,
}

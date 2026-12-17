//! Locally synchronized PR/MR snapshots (used for event detection and listing).

use super::{json, Db};
use crate::models::ReviewRequest;
use crate::util::{new_id, now};
use crate::{AppError, Result};
use sqlx::Row;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredRequest {
    pub id: String,
    pub project_id: String,
    pub request: ReviewRequest,
    pub synced_at: String,
    /// Latest local execution summary for this request (if any).
    pub last_review_status: Option<String>,
    pub last_reviewed_sha: Option<String>,
    pub last_execution_id: Option<String>,
}

/// Upsert a snapshot. Returns (row id, previous snapshot if one existed).
pub async fn upsert(db: &Db, project_id: &str, r: &ReviewRequest) -> Result<(String, Option<ReviewRequest>)> {
    let prev = sqlx::query("SELECT id, data_json FROM review_requests WHERE project_id = ? AND number = ?")
        .bind(project_id)
        .bind(r.number as i64)
        .fetch_optional(db)
        .await?;
    let ts = now();
    match prev {
        Some(row) => {
            let id: String = row.get("id");
            let old: Option<ReviewRequest> = serde_json::from_str(&row.get::<String, _>("data_json")).ok();
            sqlx::query("UPDATE review_requests SET remote_id=?, title=?, author=?, state=?, draft=?, source_branch=?, target_branch=?, head_sha=?, base_sha=?, start_sha=?, labels_json=?, web_url=?, data_json=?, remote_updated_at=?, synced_at=? WHERE id=?")
                .bind(&r.remote_id).bind(&r.title).bind(&r.author).bind(r.state.as_str()).bind(r.draft as i64)
                .bind(&r.source_branch).bind(&r.target_branch).bind(&r.head_sha).bind(&r.base_sha).bind(&r.start_sha)
                .bind(json(&r.labels)).bind(&r.web_url).bind(json(r)).bind(&r.updated_at).bind(&ts).bind(&id)
                .execute(db).await?;
            Ok((id, old))
        }
        None => {
            let id = new_id();
            sqlx::query("INSERT INTO review_requests (id, project_id, remote_id, number, title, author, state, draft, source_branch, target_branch, head_sha, base_sha, start_sha, labels_json, web_url, data_json, remote_updated_at, synced_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
                .bind(&id).bind(project_id).bind(&r.remote_id).bind(r.number as i64).bind(&r.title).bind(&r.author).bind(r.state.as_str()).bind(r.draft as i64)
                .bind(&r.source_branch).bind(&r.target_branch).bind(&r.head_sha).bind(&r.base_sha).bind(&r.start_sha)
                .bind(json(&r.labels)).bind(&r.web_url).bind(json(r)).bind(&r.updated_at).bind(&ts)
                .execute(db).await?;
            Ok((id, None))
        }
    }
}

const SELECT: &str = "SELECT rr.id, rr.project_id, rr.data_json, rr.synced_at,
    (SELECT e.status FROM review_executions e WHERE e.project_id = rr.project_id AND e.request_number = rr.number ORDER BY e.started_at DESC LIMIT 1) AS last_status,
    (SELECT e.head_sha FROM review_executions e WHERE e.project_id = rr.project_id AND e.request_number = rr.number AND e.status IN ('completed','partially_completed') ORDER BY e.started_at DESC LIMIT 1) AS last_sha,
    (SELECT e.id FROM review_executions e WHERE e.project_id = rr.project_id AND e.request_number = rr.number ORDER BY e.started_at DESC LIMIT 1) AS last_exec
    FROM review_requests rr";

fn row_to(r: sqlx::sqlite::SqliteRow) -> Option<StoredRequest> {
    Some(StoredRequest {
        id: r.get("id"),
        project_id: r.get("project_id"),
        request: serde_json::from_str(&r.get::<String, _>("data_json")).ok()?,
        synced_at: r.get("synced_at"),
        last_review_status: r.get("last_status"),
        last_reviewed_sha: r.get("last_sha"),
        last_execution_id: r.get("last_exec"),
    })
}

pub async fn list(db: &Db, project_id: Option<&str>, state: Option<&str>) -> Result<Vec<StoredRequest>> {
    let sql = format!(
        "{SELECT} WHERE (?1 IS NULL OR rr.project_id = ?1) AND (?2 IS NULL OR ?2 = 'all' OR rr.state = ?2) ORDER BY rr.remote_updated_at DESC LIMIT 500"
    );
    let rows = sqlx::query(&sql).bind(project_id).bind(state).fetch_all(db).await?;
    Ok(rows.into_iter().filter_map(row_to).collect())
}

pub async fn get(db: &Db, project_id: &str, number: u64) -> Result<StoredRequest> {
    let sql = format!("{SELECT} WHERE rr.project_id = ? AND rr.number = ?");
    let r = sqlx::query(&sql)
        .bind(project_id)
        .bind(number as i64)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("request #{number}")))?;
    row_to(r).ok_or_else(|| AppError::Database("corrupt request snapshot".into()))
}

/// Mark locally-known open requests that disappeared from the open list as closed.
pub async fn mark_missing_closed(db: &Db, project_id: &str, open_numbers: &[u64]) -> Result<Vec<u64>> {
    let rows = sqlx::query("SELECT number FROM review_requests WHERE project_id = ? AND state = 'open'").bind(project_id).fetch_all(db).await?;
    let mut closed = vec![];
    for r in rows {
        let n = r.get::<i64, _>("number") as u64;
        if !open_numbers.contains(&n) {
            closed.push(n);
            let row = sqlx::query("SELECT data_json FROM review_requests WHERE project_id = ? AND number = ?").bind(project_id).bind(n as i64).fetch_one(db).await?;
            let mut req: ReviewRequest = serde_json::from_str(&row.get::<String, _>("data_json"))?;
            req.state = crate::models::RequestState::Closed;
            sqlx::query("UPDATE review_requests SET state = 'closed', data_json = ? WHERE project_id = ? AND number = ?")
                .bind(json(&req))
                .bind(project_id)
                .bind(n as i64)
                .execute(db)
                .await?;
        }
    }
    Ok(closed)
}

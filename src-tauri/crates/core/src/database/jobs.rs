//! Durable automation job queue.

use super::{from_json, Db};
use crate::models::{AutomationJob, JobLogEntry, JobStatus, Platform};
use crate::util::{new_id, now};
use crate::{AppError, Result};
use sqlx::sqlite::SqliteRow;
use sqlx::Row;

fn row_to(r: &SqliteRow) -> Result<AutomationJob> {
    Ok(AutomationJob {
        id: r.get("id"),
        project_id: r.get("project_id"),
        project_name: r.try_get("project_name").ok(),
        platform: Platform::parse(&r.get::<String, _>("platform"))?,
        request_id: r.get("request_id"),
        request_number: r.get::<i64, _>("request_number") as u64,
        request_title: r.try_get("request_title").ok().flatten(),
        head_sha: r.get("head_sha"),
        base_sha: r.get("base_sha"),
        trigger: r.get("trigger"),
        profile_id: r.get("profile_id"),
        provider_id: r.get("provider_id"),
        model: r.get("model"),
        prompt_version: r.get("prompt_version"),
        fingerprint: r.get("fingerprint"),
        status: JobStatus::parse(&r.get::<String, _>("status")),
        priority: r.get("priority"),
        created_at: r.get("created_at"),
        started_at: r.get("started_at"),
        completed_at: r.get("completed_at"),
        failure_reason: r.get("failure_reason"),
        execution_id: r.get("execution_id"),
        logs: from_json(r.get("logs_json")),
    })
}

#[derive(Debug, Clone)]
pub struct NewJob {
    pub project_id: String,
    pub platform: Platform,
    pub request_id: String,
    pub request_number: u64,
    pub head_sha: String,
    pub base_sha: Option<String>,
    pub trigger: String,
    pub profile_id: Option<String>,
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub prompt_version: Option<String>,
    pub fingerprint: String,
    pub priority: i64,
}

/// Insert a job unless an active or completed job with the same fingerprint exists.
/// Returns `None` when deduplicated.
pub async fn enqueue(db: &Db, j: &NewJob) -> Result<Option<AutomationJob>> {
    let id = new_id();
    let res = sqlx::query("INSERT INTO automation_jobs (id, project_id, platform, request_id, request_number, head_sha, base_sha, trigger, profile_id, provider_id, model, prompt_version, fingerprint, status, priority, created_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?, 'pending', ?, ?) ON CONFLICT DO NOTHING")
        .bind(&id).bind(&j.project_id).bind(j.platform.as_str()).bind(&j.request_id).bind(j.request_number as i64)
        .bind(&j.head_sha).bind(&j.base_sha).bind(&j.trigger).bind(&j.profile_id).bind(&j.provider_id).bind(&j.model)
        .bind(&j.prompt_version).bind(&j.fingerprint).bind(j.priority).bind(now())
        .execute(db).await?;
    if res.rows_affected() == 0 {
        return Ok(None);
    }
    get(db, &id).await.map(Some)
}

const SELECT: &str = "SELECT j.*, p.name AS project_name, (SELECT title FROM review_requests rr WHERE rr.id = j.request_id) AS request_title FROM automation_jobs j LEFT JOIN projects p ON p.id = j.project_id";

pub async fn get(db: &Db, id: &str) -> Result<AutomationJob> {
    let r = sqlx::query(&format!("{SELECT} WHERE j.id = ?"))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("job {id}")))?;
    row_to(&r)
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct JobFilter {
    pub project_id: Option<String>,
    pub status: Option<String>,
    pub platform: Option<String>,
    pub provider_id: Option<String>,
    pub limit: Option<i64>,
}

pub async fn list(db: &Db, f: &JobFilter) -> Result<Vec<AutomationJob>> {
    let rows = sqlx::query(&format!(
        "{SELECT} WHERE (?1 IS NULL OR j.project_id = ?1) AND (?2 IS NULL OR j.status = ?2) AND (?3 IS NULL OR j.platform = ?3) AND (?4 IS NULL OR j.provider_id = ?4) ORDER BY j.created_at DESC LIMIT ?5"
    ))
    .bind(&f.project_id)
    .bind(&f.status)
    .bind(&f.platform)
    .bind(&f.provider_id)
    .bind(f.limit.unwrap_or(300))
    .fetch_all(db)
    .await?;
    rows.iter().map(row_to).collect()
}

/// Pending jobs ordered for execution.
pub async fn pending(db: &Db, limit: i64) -> Result<Vec<AutomationJob>> {
    let rows = sqlx::query(&format!("{SELECT} WHERE j.status = 'pending' ORDER BY j.priority DESC, j.created_at ASC LIMIT ?"))
        .bind(limit)
        .fetch_all(db)
        .await?;
    rows.iter().map(row_to).collect()
}

/// Atomically claim a pending job (pending → fetching). Returns false if already claimed.
pub async fn claim(db: &Db, id: &str) -> Result<bool> {
    let r = sqlx::query("UPDATE automation_jobs SET status = 'fetching', started_at = ?, attempts = attempts + 1 WHERE id = ? AND status = 'pending'")
        .bind(now())
        .bind(id)
        .execute(db)
        .await?;
    Ok(r.rows_affected() == 1)
}

pub async fn set_status(db: &Db, id: &str, status: JobStatus, reason: Option<&str>) -> Result<()> {
    let completed = if status.is_terminal() || status == JobStatus::AwaitingApproval { Some(now()) } else { None };
    sqlx::query("UPDATE automation_jobs SET status = ?, failure_reason = COALESCE(?, failure_reason), completed_at = COALESCE(?, completed_at) WHERE id = ?")
        .bind(status.as_str())
        .bind(reason)
        .bind(completed)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn set_execution(db: &Db, id: &str, execution_id: &str) -> Result<()> {
    sqlx::query("UPDATE automation_jobs SET execution_id = ? WHERE id = ?").bind(execution_id).bind(id).execute(db).await?;
    Ok(())
}

pub async fn log(db: &Db, id: &str, level: &str, message: &str) -> Result<()> {
    let entry = JobLogEntry { ts: now(), level: level.into(), message: crate::security::redact::redact(message) };
    sqlx::query("UPDATE automation_jobs SET logs_json = json_insert(logs_json, '$[#]', json(?)) WHERE id = ?")
        .bind(serde_json::to_string(&entry)?)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn set_priority(db: &Db, id: &str, priority: i64) -> Result<()> {
    sqlx::query("UPDATE automation_jobs SET priority = ? WHERE id = ?").bind(priority).bind(id).execute(db).await?;
    Ok(())
}

/// Retry = create a fresh pending job from a failed/cancelled one (keeps history intact).
pub async fn retry(db: &Db, id: &str) -> Result<Option<AutomationJob>> {
    let j = get(db, id).await?;
    if !matches!(j.status, JobStatus::Failed | JobStatus::Cancelled | JobStatus::Skipped) {
        return Err(AppError::Invalid("only failed, cancelled or skipped jobs can be retried".into()));
    }
    enqueue(
        db,
        &NewJob {
            project_id: j.project_id,
            platform: j.platform,
            request_id: j.request_id,
            request_number: j.request_number,
            head_sha: j.head_sha,
            base_sha: j.base_sha,
            trigger: j.trigger,
            profile_id: j.profile_id,
            provider_id: j.provider_id,
            model: j.model,
            prompt_version: j.prompt_version,
            fingerprint: j.fingerprint,
            priority: j.priority,
        },
    )
    .await
}

/// Crash recovery: in-flight jobs go back to pending; publishing jobs require approval again.
pub async fn recover_after_restart(db: &Db) -> Result<(u64, u64)> {
    let a = sqlx::query("UPDATE automation_jobs SET status = 'pending', started_at = NULL WHERE status IN ('fetching','preparing','analyzing','validating')")
        .execute(db)
        .await?
        .rows_affected();
    let b = sqlx::query("UPDATE automation_jobs SET status = 'awaiting_approval', failure_reason = 'Application restarted during publishing; manual approval required' WHERE status = 'publishing'")
        .execute(db)
        .await?
        .rows_affected();
    Ok((a, b))
}

pub async fn running_count(db: &Db, project_id: Option<&str>) -> Result<i64> {
    let r = sqlx::query("SELECT COUNT(*) AS c FROM automation_jobs WHERE status IN ('fetching','preparing','analyzing','validating','publishing') AND (?1 IS NULL OR project_id = ?1)")
        .bind(project_id)
        .fetch_one(db)
        .await?;
    Ok(r.get("c"))
}

#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobCounts {
    pub pending: i64,
    pub running: i64,
    pub completed: i64,
    pub failed: i64,
    pub awaiting_approval: i64,
    pub cancelled: i64,
    pub skipped: i64,
}

pub async fn counts(db: &Db, project_id: Option<&str>) -> Result<JobCounts> {
    let rows = sqlx::query("SELECT status, COUNT(*) AS c FROM automation_jobs WHERE (?1 IS NULL OR project_id = ?1) GROUP BY status")
        .bind(project_id)
        .fetch_all(db)
        .await?;
    let mut c = JobCounts::default();
    for r in rows {
        let n: i64 = r.get("c");
        match JobStatus::parse(&r.get::<String, _>("status")) {
            JobStatus::Pending => c.pending += n,
            s if s.is_running() => c.running += n,
            JobStatus::Completed | JobStatus::PartiallyCompleted => c.completed += n,
            JobStatus::Failed => c.failed += n,
            JobStatus::AwaitingApproval => c.awaiting_approval += n,
            JobStatus::Cancelled => c.cancelled += n,
            JobStatus::Skipped => c.skipped += n,
            _ => {}
        }
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn setup() -> Db {
        let db = crate::database::open_memory().await.unwrap();
        sqlx::query("INSERT INTO projects (id, platform, remote_id, name, created_at) VALUES ('p1','github','1','repo','t')").execute(&db).await.unwrap();
        db
    }

    fn job(fp: &str) -> NewJob {
        NewJob { project_id: "p1".into(), platform: Platform::Github, request_id: "r1".into(), request_number: 7, head_sha: "abc".into(), base_sha: None, trigger: "opened".into(), profile_id: None, provider_id: None, model: None, prompt_version: None, fingerprint: fp.into(), priority: 0 }
    }

    #[tokio::test]
    async fn fingerprint_dedup_and_retry() {
        let db = setup().await;
        let j = enqueue(&db, &job("fp1")).await.unwrap().unwrap();
        assert!(enqueue(&db, &job("fp1")).await.unwrap().is_none(), "duplicate pending job");
        assert!(claim(&db, &j.id).await.unwrap());
        assert!(!claim(&db, &j.id).await.unwrap(), "double claim");
        set_status(&db, &j.id, JobStatus::Completed, None).await.unwrap();
        assert!(enqueue(&db, &job("fp1")).await.unwrap().is_none(), "completed job blocks automatic re-run");
        let k = enqueue(&db, &job("fp2")).await.unwrap().unwrap();
        set_status(&db, &k.id, JobStatus::Failed, Some("boom")).await.unwrap();
        let r = retry(&db, &k.id).await.unwrap();
        assert!(r.is_some(), "failed job can be retried");
        log(&db, &k.id, "info", "token ghp_abcdefghijklmnopqrstuvwxyz123 used").await.unwrap();
        let g = get(&db, &k.id).await.unwrap();
        assert_eq!(g.logs.len(), 1);
        assert!(!g.logs[0].message.contains("ghp_"));
    }

    #[tokio::test]
    async fn restart_recovery_never_republishes() {
        let db = setup().await;
        let a = enqueue(&db, &job("a")).await.unwrap().unwrap();
        let b = enqueue(&db, &job("b")).await.unwrap().unwrap();
        claim(&db, &a.id).await.unwrap();
        set_status(&db, &a.id, JobStatus::Analyzing, None).await.unwrap();
        claim(&db, &b.id).await.unwrap();
        set_status(&db, &b.id, JobStatus::Publishing, None).await.unwrap();
        recover_after_restart(&db).await.unwrap();
        assert_eq!(get(&db, &a.id).await.unwrap().status, JobStatus::Pending);
        assert_eq!(get(&db, &b.id).await.unwrap().status, JobStatus::AwaitingApproval);
    }
}

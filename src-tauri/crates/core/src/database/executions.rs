//! Review executions, findings and published-comment audit records.

use super::{from_json, json, Db};
use crate::models::{
    AgentReport, DiffSide, FileCoverage, Finding, FindingPatch, FindingStatus, ParsedDiff, ReviewExecution, Severity,
};
use crate::util::{new_id, now};
use crate::{AppError, Result};
use sqlx::sqlite::SqliteRow;
use sqlx::Row;

#[derive(Debug, Clone, Default)]
pub struct NewExecution {
    pub job_id: Option<String>,
    pub project_id: Option<String>,
    pub request_number: Option<u64>,
    pub request_title: Option<String>,
    pub source: String,
    pub provider_ids: Vec<String>,
    pub models: Vec<String>,
    pub prompt_id: Option<String>,
    pub prompt_version: Option<i64>,
    pub profile_id: Option<String>,
    pub head_sha: Option<String>,
    pub base_sha: Option<String>,
    pub start_sha: Option<String>,
}

pub async fn create(db: &Db, e: &NewExecution) -> Result<String> {
    let id = new_id();
    sqlx::query("INSERT INTO review_executions (id, job_id, project_id, request_number, request_title, source, provider_ids_json, models_json, prompt_id, prompt_version, profile_id, status, head_sha, base_sha, start_sha, started_at) VALUES (?,?,?,?,?,?,?,?,?,?,?, 'running', ?,?,?,?)")
        .bind(&id).bind(&e.job_id).bind(&e.project_id).bind(e.request_number.map(|n| n as i64)).bind(&e.request_title)
        .bind(&e.source).bind(json(&e.provider_ids)).bind(json(&e.models)).bind(&e.prompt_id).bind(e.prompt_version)
        .bind(&e.profile_id).bind(&e.head_sha).bind(&e.base_sha).bind(&e.start_sha).bind(now())
        .execute(db).await?;
    Ok(id)
}

#[derive(Debug, Clone, Default)]
pub struct ExecutionResult {
    pub status: String,
    pub summary: Option<String>,
    pub overall_risk: Option<String>,
    pub files: Vec<FileCoverage>,
    pub limitations: Vec<String>,
    pub general_recommendations: Vec<String>,
    pub test_suggestions: Vec<String>,
    pub agent_reports: Vec<AgentReport>,
    pub error: Option<String>,
    pub diff_cache: Option<ParsedDiff>,
    pub meta: crate::models::ExecutionMeta,
}

pub async fn finish(db: &Db, id: &str, r: &ExecutionResult, findings: &[Finding]) -> Result<()> {
    let mut tx = db.begin().await?;
    sqlx::query("UPDATE review_executions SET status=?, summary=?, overall_risk=?, limitations_json=?, recommendations_json=?, test_suggestions_json=?, agent_reports_json=?, diff_cache_json=?, error=?, completed_at=?, meta_json=? WHERE id=?")
        .bind(&r.status).bind(&r.summary).bind(&r.overall_risk).bind(json(&r.limitations)).bind(json(&r.general_recommendations))
        .bind(json(&r.test_suggestions)).bind(json(&r.agent_reports)).bind(r.diff_cache.as_ref().map(json)).bind(&r.error).bind(now()).bind(json(&r.meta)).bind(id)
        .execute(&mut *tx).await?;
    sqlx::query("DELETE FROM review_files WHERE execution_id = ?").bind(id).execute(&mut *tx).await?;
    for f in &r.files {
        sqlx::query("INSERT INTO review_files (execution_id, path, analyzed, reason, additions, deletions) VALUES (?,?,?,?,?,?)")
            .bind(id).bind(&f.path).bind(f.analyzed as i64).bind(&f.reason).bind(f.additions as i64).bind(f.deletions as i64)
            .execute(&mut *tx).await?;
    }
    for f in findings {
        insert_finding(&mut tx, f).await?;
    }
    tx.commit().await?;
    Ok(())
}

pub async fn fail(db: &Db, id: &str, error: &str) -> Result<()> {
    sqlx::query("UPDATE review_executions SET status='failed', error=?, completed_at=? WHERE id=?")
        .bind(crate::security::redact::redact(error))
        .bind(now())
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

async fn insert_finding(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>, f: &Finding) -> Result<()> {
    sqlx::query("INSERT INTO findings (id, execution_id, external_id, severity, category, title, description, file_path, side, start_line, end_line, evidence, evidence_verified, impact, recommendation, confidence, actionable, status, mapping_json, unmapped_reason, sources_json, comment_body, fingerprint, carried_over, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
        .bind(&f.id).bind(&f.execution_id).bind(&f.external_id).bind(f.severity.as_str()).bind(&f.category).bind(&f.title)
        .bind(&f.description).bind(&f.file_path).bind(side_str(f.side)).bind(f.start_line.map(|n| n as i64)).bind(f.end_line.map(|n| n as i64))
        .bind(&f.evidence).bind(f.evidence_verified as i64).bind(&f.impact).bind(&f.recommendation).bind(f.confidence).bind(f.actionable as i64)
        .bind(f.status.as_str()).bind(f.mapping.as_ref().map(json)).bind(&f.unmapped_reason).bind(json(&f.sources)).bind(&f.comment_body)
        .bind(&f.fingerprint).bind(f.carried_over as i64).bind(&f.created_at).bind(&f.updated_at)
        .execute(&mut **tx).await?;
    Ok(())
}

fn side_str(s: DiffSide) -> &'static str {
    match s {
        DiffSide::New => "new",
        DiffSide::Old => "old",
    }
}

fn finding_row(r: &SqliteRow) -> Finding {
    Finding {
        id: r.get("id"),
        execution_id: r.get("execution_id"),
        external_id: r.get("external_id"),
        severity: Severity::parse(&r.get::<String, _>("severity")).unwrap_or(Severity::Low),
        category: r.get("category"),
        title: r.get("title"),
        description: r.get("description"),
        file_path: r.get("file_path"),
        side: if r.get::<String, _>("side") == "old" { DiffSide::Old } else { DiffSide::New },
        start_line: r.get::<Option<i64>, _>("start_line").map(|n| n as u32),
        end_line: r.get::<Option<i64>, _>("end_line").map(|n| n as u32),
        evidence: r.get("evidence"),
        evidence_verified: r.get::<i64, _>("evidence_verified") != 0,
        impact: r.get("impact"),
        recommendation: r.get("recommendation"),
        confidence: r.get("confidence"),
        actionable: r.get::<i64, _>("actionable") != 0,
        status: FindingStatus::parse(&r.get::<String, _>("status")),
        mapping: r.get::<Option<String>, _>("mapping_json").and_then(|s| serde_json::from_str(&s).ok()),
        unmapped_reason: r.get("unmapped_reason"),
        sources: from_json(r.get("sources_json")),
        comment_body: r.get("comment_body"),
        fingerprint: r.get("fingerprint"),
        carried_over: r.get::<i64, _>("carried_over") != 0,
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
    }
}

fn exec_row(r: &SqliteRow, files: Vec<FileCoverage>) -> ReviewExecution {
    ReviewExecution {
        id: r.get("id"),
        job_id: r.get("job_id"),
        project_id: r.get("project_id"),
        project_name: r.try_get("project_name").ok().flatten(),
        request_number: r.get::<Option<i64>, _>("request_number").map(|n| n as u64),
        request_title: r.get("request_title"),
        source: r.get("source"),
        provider_ids: from_json(r.get("provider_ids_json")),
        models: from_json(r.get("models_json")),
        prompt_id: r.get("prompt_id"),
        prompt_version: r.get("prompt_version"),
        profile_id: r.get("profile_id"),
        status: r.get("status"),
        summary: r.get("summary"),
        overall_risk: r.get("overall_risk"),
        head_sha: r.get("head_sha"),
        base_sha: r.get("base_sha"),
        start_sha: r.get("start_sha"),
        files,
        limitations: from_json(r.get("limitations_json")),
        general_recommendations: from_json(r.get("recommendations_json")),
        test_suggestions: from_json(r.get("test_suggestions_json")),
        agent_reports: from_json(r.get("agent_reports_json")),
        meta: from_json(r.get("meta_json")),
        error: r.get("error"),
        started_at: r.get("started_at"),
        completed_at: r.get("completed_at"),
        finding_count: r.try_get("finding_count").unwrap_or(0),
    }
}

const SELECT: &str = "SELECT e.*, p.name AS project_name, (SELECT COUNT(*) FROM findings f WHERE f.execution_id = e.id) AS finding_count FROM review_executions e LEFT JOIN projects p ON p.id = e.project_id";

pub async fn get(db: &Db, id: &str) -> Result<ReviewExecution> {
    let r = sqlx::query(&format!("{SELECT} WHERE e.id = ?"))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("review {id}")))?;
    let files = sqlx::query("SELECT * FROM review_files WHERE execution_id = ? ORDER BY id").bind(id).fetch_all(db).await?;
    let files = files
        .into_iter()
        .map(|f| FileCoverage {
            path: f.get("path"),
            analyzed: f.get::<i64, _>("analyzed") != 0,
            excluded: f.get::<Option<String>, _>("reason").map(|r| r.starts_with("excluded")).unwrap_or(false),
            reason: f.get("reason"),
            additions: f.get::<i64, _>("additions") as u32,
            deletions: f.get::<i64, _>("deletions") as u32,
        })
        .collect();
    Ok(exec_row(&r, files))
}

pub async fn diff_cache(db: &Db, id: &str) -> Result<Option<ParsedDiff>> {
    let r = sqlx::query("SELECT diff_cache_json FROM review_executions WHERE id = ?").bind(id).fetch_optional(db).await?;
    Ok(r.and_then(|r| r.get::<Option<String>, _>("diff_cache_json")).and_then(|s| serde_json::from_str(&s).ok()))
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExecutionFilter {
    pub project_id: Option<String>,
    pub request_number: Option<u64>,
    pub status: Option<String>,
    pub limit: Option<i64>,
}

pub async fn list(db: &Db, f: &ExecutionFilter) -> Result<Vec<ReviewExecution>> {
    let rows = sqlx::query(&format!("{SELECT} WHERE (?1 IS NULL OR e.project_id = ?1) AND (?2 IS NULL OR e.request_number = ?2) AND (?3 IS NULL OR e.status = ?3) ORDER BY e.started_at DESC LIMIT ?4"))
        .bind(&f.project_id)
        .bind(f.request_number.map(|n| n as i64))
        .bind(&f.status)
        .bind(f.limit.unwrap_or(200))
        .fetch_all(db)
        .await?;
    Ok(rows.iter().map(|r| exec_row(r, vec![])).collect())
}

pub async fn findings(db: &Db, execution_id: &str) -> Result<Vec<Finding>> {
    let rows = sqlx::query("SELECT * FROM findings WHERE execution_id = ? ORDER BY CASE severity WHEN 'critical' THEN 0 WHEN 'high' THEN 1 WHEN 'medium' THEN 2 WHEN 'low' THEN 3 ELSE 4 END, file_path, end_line")
        .bind(execution_id)
        .fetch_all(db)
        .await?;
    Ok(rows.iter().map(finding_row).collect())
}

pub async fn finding(db: &Db, id: &str) -> Result<Finding> {
    let r = sqlx::query("SELECT * FROM findings WHERE id = ?")
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("finding {id}")))?;
    Ok(finding_row(&r))
}

/// Fingerprints of findings from earlier executions of the same request (excluding `exclude_exec`).
pub async fn previous_fingerprints(db: &Db, project_id: &str, number: u64, exclude_exec: &str) -> Result<Vec<(String, String)>> {
    let rows = sqlx::query("SELECT f.fingerprint, f.status FROM findings f JOIN review_executions e ON e.id = f.execution_id WHERE e.project_id = ? AND e.request_number = ? AND e.id <> ?")
        .bind(project_id)
        .bind(number as i64)
        .bind(exclude_exec)
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().map(|r| (r.get("fingerprint"), r.get("status"))).collect())
}

pub async fn update_finding(db: &Db, id: &str, p: &FindingPatch) -> Result<Finding> {
    let f = finding(db, id).await?;
    if f.status == FindingStatus::Published && p.status.is_some_and(|s| s != FindingStatus::Published) {
        return Err(AppError::Invalid("a published finding cannot change status".into()));
    }
    if p.status == Some(FindingStatus::Published) {
        return Err(AppError::Invalid("findings are marked published only by the publishing service".into()));
    }
    sqlx::query("UPDATE findings SET status = COALESCE(?, status), severity = COALESCE(?, severity), title = COALESCE(?, title), description = COALESCE(?, description), recommendation = COALESCE(?, recommendation), comment_body = COALESCE(?, comment_body), updated_at = ? WHERE id = ?")
        .bind(p.status.map(|s| s.as_str()))
        .bind(p.severity.map(|s| s.as_str()))
        .bind(&p.title)
        .bind(&p.description)
        .bind(&p.recommendation)
        .bind(&p.comment_body)
        .bind(now())
        .bind(id)
        .execute(db)
        .await?;
    finding(db, id).await
}

pub async fn set_finding_status(db: &Db, id: &str, status: FindingStatus) -> Result<()> {
    sqlx::query("UPDATE findings SET status = ?, updated_at = ? WHERE id = ?").bind(status.as_str()).bind(now()).bind(id).execute(db).await?;
    Ok(())
}

pub async fn set_execution_status(db: &Db, id: &str, status: &str) -> Result<()> {
    sqlx::query("UPDATE review_executions SET status = ? WHERE id = ?").bind(status).bind(id).execute(db).await?;
    Ok(())
}

// ───────────────────────────── Published comments ─────────────────────────────

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishedComment {
    pub id: String,
    pub execution_id: String,
    pub finding_id: Option<String>,
    pub kind: String,
    pub remote_id: Option<String>,
    pub url: Option<String>,
    pub status: String,
    pub error: Option<String>,
    pub automatic: bool,
    pub head_sha: String,
    pub created_at: String,
}

#[allow(clippy::too_many_arguments)]
pub async fn record_publish(
    db: &Db,
    execution_id: &str,
    finding_id: Option<&str>,
    project_id: &str,
    number: u64,
    head_sha: &str,
    kind: &str,
    dedupe_key: &str,
    remote_id: Option<&str>,
    url: Option<&str>,
    ok: bool,
    error: Option<&str>,
    automatic: bool,
) -> Result<()> {
    sqlx::query("INSERT INTO published_comments (id, execution_id, finding_id, project_id, request_number, head_sha, kind, dedupe_key, remote_id, url, status, error, automatic, created_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
        .bind(new_id()).bind(execution_id).bind(finding_id).bind(project_id).bind(number as i64).bind(head_sha).bind(kind)
        .bind(dedupe_key).bind(remote_id).bind(url).bind(if ok { "published" } else { "failed" }).bind(error.map(crate::security::redact::redact))
        .bind(automatic as i64).bind(now())
        .execute(db).await?;
    Ok(())
}

pub async fn already_published(db: &Db, project_id: &str, number: u64, dedupe_key: &str) -> Result<bool> {
    let r = sqlx::query("SELECT 1 FROM published_comments WHERE project_id = ? AND request_number = ? AND dedupe_key = ? AND status = 'published' LIMIT 1")
        .bind(project_id)
        .bind(number as i64)
        .bind(dedupe_key)
        .fetch_optional(db)
        .await?;
    Ok(r.is_some())
}

pub async fn published_for_execution(db: &Db, execution_id: &str) -> Result<Vec<PublishedComment>> {
    let rows = sqlx::query("SELECT * FROM published_comments WHERE execution_id = ? ORDER BY created_at DESC").bind(execution_id).fetch_all(db).await?;
    Ok(rows
        .into_iter()
        .map(|r| PublishedComment {
            id: r.get("id"),
            execution_id: r.get("execution_id"),
            finding_id: r.get("finding_id"),
            kind: r.get("kind"),
            remote_id: r.get("remote_id"),
            url: r.get("url"),
            status: r.get("status"),
            error: r.get("error"),
            automatic: r.get::<i64, _>("automatic") != 0,
            head_sha: r.get("head_sha"),
            created_at: r.get("created_at"),
        })
        .collect())
}

#[derive(Debug, Clone, serde::Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Statistics {
    pub executions: i64,
    pub completed: i64,
    pub failed: i64,
    pub findings: i64,
    pub published: i64,
    pub by_severity: Vec<(String, i64)>,
    pub by_category: Vec<(String, i64)>,
    pub recent_daily: Vec<(String, i64)>,
}

pub async fn statistics(db: &Db) -> Result<Statistics> {
    let r = sqlx::query("SELECT COUNT(*) AS n, SUM(status IN ('completed','partially_completed')) AS c, SUM(status = 'failed') AS f FROM review_executions").fetch_one(db).await?;
    let findings: i64 = sqlx::query("SELECT COUNT(*) AS n FROM findings").fetch_one(db).await?.get("n");
    let published: i64 = sqlx::query("SELECT COUNT(*) AS n FROM published_comments WHERE status = 'published'").fetch_one(db).await?.get("n");
    let pairs = |rows: Vec<SqliteRow>| rows.into_iter().map(|r| (r.get::<String, _>("k"), r.get::<i64, _>("n"))).collect::<Vec<_>>();
    let by_severity = pairs(sqlx::query("SELECT severity AS k, COUNT(*) AS n FROM findings GROUP BY severity").fetch_all(db).await?);
    let by_category = pairs(sqlx::query("SELECT category AS k, COUNT(*) AS n FROM findings GROUP BY category ORDER BY n DESC").fetch_all(db).await?);
    let recent_daily = pairs(
        sqlx::query("SELECT substr(started_at, 1, 10) AS k, COUNT(*) AS n FROM review_executions WHERE started_at >= date('now', '-14 day') GROUP BY k ORDER BY k")
            .fetch_all(db)
            .await?,
    );
    Ok(Statistics {
        executions: r.get("n"),
        completed: r.get::<Option<i64>, _>("c").unwrap_or(0),
        failed: r.get::<Option<i64>, _>("f").unwrap_or(0),
        findings,
        published,
        by_severity,
        by_category,
        recent_daily,
    })
}

//! SQLite storage (sqlx) with embedded migrations.

pub mod connections;
pub mod executions;
pub mod jobs;
pub mod projects;
pub mod prompts;
pub mod providers;
pub mod requests;
pub mod settings;

use crate::Result;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;
use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

pub type Db = SqlitePool;

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

pub async fn open(path: &Path) -> Result<Db> {
    let url = format!("sqlite://{}", path.to_string_lossy().replace('\\', "/"));
    let opts = SqliteConnectOptions::from_str(&url)
        .map_err(|e| crate::AppError::Database(e.to_string()))?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(10));
    let pool = SqlitePoolOptions::new().max_connections(8).connect_with(opts).await?;
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

/// In-memory database for tests.
pub async fn open_memory() -> Result<Db> {
    let opts = SqliteConnectOptions::from_str("sqlite::memory:")
        .map_err(|e| crate::AppError::Database(e.to_string()))?
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new().max_connections(1).connect_with(opts).await?;
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

pub(crate) fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "null".into())
}

pub(crate) fn from_json<T: serde::de::DeserializeOwned + Default>(s: Option<String>) -> T {
    s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub async fn audit(db: &Db, project_id: Option<&str>, action: &str, detail: serde_json::Value) -> Result<()> {
    sqlx::query("INSERT INTO audit_log (ts, project_id, action, detail_json) VALUES (?, ?, ?, ?)")
        .bind(crate::util::now())
        .bind(project_id)
        .bind(action)
        .bind(detail.to_string())
        .execute(db)
        .await?;
    Ok(())
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub id: i64,
    pub ts: String,
    pub project_id: Option<String>,
    pub action: String,
    pub detail: serde_json::Value,
}

pub async fn list_audit(db: &Db, project_id: Option<&str>, limit: i64) -> Result<Vec<AuditEntry>> {
    use sqlx::Row;
    let rows = sqlx::query(
        "SELECT id, ts, project_id, action, detail_json FROM audit_log WHERE (?1 IS NULL OR project_id = ?1) ORDER BY id DESC LIMIT ?2",
    )
    .bind(project_id)
    .bind(limit)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| AuditEntry {
            id: r.get("id"),
            ts: r.get("ts"),
            project_id: r.get("project_id"),
            action: r.get("action"),
            detail: serde_json::from_str(&r.get::<String, _>("detail_json")).unwrap_or_default(),
        })
        .collect())
}

/// Remove review history and cached diffs (keeps configuration).
pub async fn clear_history(db: &Db, project_id: Option<&str>) -> Result<()> {
    sqlx::query("DELETE FROM review_executions WHERE (?1 IS NULL OR project_id = ?1)").bind(project_id).execute(db).await?;
    sqlx::query("DELETE FROM automation_jobs WHERE (?1 IS NULL OR project_id = ?1) AND status IN ('completed','partially_completed','failed','cancelled','skipped')")
        .bind(project_id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn clear_source_cache(db: &Db) -> Result<()> {
    sqlx::query("UPDATE review_executions SET diff_cache_json = NULL").execute(db).await?;
    Ok(())
}

/// Remove all rows from every table (used by "Delete all local data"; vault entries are
/// removed by the caller beforehand).
pub async fn wipe_local_data(db: &Db) -> Result<()> {
    let mut tx = db.begin().await?;
    for t in [
        "published_comments", "findings", "review_files", "review_executions", "automation_jobs", "review_requests",
        "sync_checkpoints", "automation_rules", "project_settings", "projects", "review_profiles", "prompt_versions",
        "prompts", "ai_models", "ai_providers", "connections", "app_settings", "audit_log",
    ] {
        sqlx::query(&format!("DELETE FROM {t}")).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

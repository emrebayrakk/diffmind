use super::{from_json, json, Db};
use crate::models::{AutomationRules, Platform, Project, ProjectSettings, RemoteRepository};
use crate::util::{new_id, now};
use crate::{AppError, Result};
use sqlx::sqlite::SqliteRow;
use sqlx::Row;

fn row_to(r: &SqliteRow) -> Result<Project> {
    Ok(Project {
        id: r.get("id"),
        platform: Platform::parse(&r.get::<String, _>("platform"))?,
        connection_id: r.get("connection_id"),
        remote_id: r.get("remote_id"),
        name: r.get("name"),
        namespace: r.get("namespace"),
        default_branch: r.get("default_branch"),
        web_url: r.get("web_url"),
        description: r.get("description"),
        languages: from_json(r.get("languages_json")),
        visibility: r.get("visibility"),
        favorite: r.get::<i64, _>("favorite") != 0,
        local_path: r.get("local_path"),
        created_at: r.get("created_at"),
        last_synced_at: r.get("last_synced_at"),
    })
}

pub async fn list(db: &Db) -> Result<Vec<Project>> {
    let rows = sqlx::query("SELECT * FROM projects ORDER BY favorite DESC, name COLLATE NOCASE").fetch_all(db).await?;
    rows.iter().map(row_to).collect()
}

pub async fn get(db: &Db, id: &str) -> Result<Project> {
    let r = sqlx::query("SELECT * FROM projects WHERE id = ?")
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("project {id}")))?;
    row_to(&r)
}

async fn ensure_settings(db: &Db, project_id: &str) -> Result<()> {
    let ts = now();
    let s = ProjectSettings::default();
    sqlx::query("INSERT OR IGNORE INTO project_settings (project_id, settings_json, updated_at) VALUES (?, ?, ?)")
        .bind(project_id)
        .bind(json(&s))
        .bind(&ts)
        .execute(db)
        .await?;
    sqlx::query("INSERT OR IGNORE INTO automation_rules (project_id, enabled, paused, poll_interval_minutes, rules_json, updated_at) VALUES (?, 0, 0, ?, ?, ?)")
        .bind(project_id)
        .bind(s.automation.poll_interval_minutes as i64)
        .bind(json(&s.automation))
        .bind(&ts)
        .execute(db)
        .await?;
    sqlx::query("INSERT OR IGNORE INTO sync_checkpoints (project_id) VALUES (?)").bind(project_id).execute(db).await?;
    Ok(())
}

/// Import (or refresh) a remote repository as a project. Identity = platform+connection+remote id.
pub async fn upsert_remote(db: &Db, platform: Platform, connection_id: &str, repo: &RemoteRepository, languages: &[String]) -> Result<Project> {
    let existing = sqlx::query("SELECT id FROM projects WHERE platform = ? AND connection_id = ? AND remote_id = ?")
        .bind(platform.as_str())
        .bind(connection_id)
        .bind(&repo.remote_id)
        .fetch_optional(db)
        .await?;
    let id = match existing {
        Some(r) => {
            let id: String = r.get("id");
            sqlx::query("UPDATE projects SET name=?, namespace=?, default_branch=?, web_url=?, description=?, languages_json=?, visibility=? WHERE id=?")
                .bind(&repo.name)
                .bind(&repo.namespace)
                .bind(&repo.default_branch)
                .bind(&repo.web_url)
                .bind(&repo.description)
                .bind(json(&languages))
                .bind(&repo.visibility)
                .bind(&id)
                .execute(db)
                .await?;
            id
        }
        None => {
            let id = new_id();
            sqlx::query("INSERT INTO projects (id, platform, connection_id, remote_id, name, namespace, default_branch, web_url, description, languages_json, visibility, created_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)")
                .bind(&id)
                .bind(platform.as_str())
                .bind(connection_id)
                .bind(&repo.remote_id)
                .bind(&repo.name)
                .bind(&repo.namespace)
                .bind(&repo.default_branch)
                .bind(&repo.web_url)
                .bind(&repo.description)
                .bind(json(&languages))
                .bind(&repo.visibility)
                .bind(now())
                .execute(db)
                .await?;
            id
        }
    };
    ensure_settings(db, &id).await?;
    get(db, &id).await
}

pub async fn add_local(db: &Db, path: &str, name: &str, default_branch: Option<&str>) -> Result<Project> {
    let canonical = path.replace('\\', "/");
    if let Some(r) = sqlx::query("SELECT id FROM projects WHERE platform='local' AND remote_id = ?").bind(&canonical).fetch_optional(db).await? {
        return get(db, &r.get::<String, _>("id")).await;
    }
    let id = new_id();
    sqlx::query("INSERT INTO projects (id, platform, connection_id, remote_id, name, namespace, default_branch, local_path, created_at) VALUES (?, 'local', NULL, ?, ?, '', ?, ?, ?)")
        .bind(&id)
        .bind(&canonical)
        .bind(name)
        .bind(default_branch)
        .bind(path)
        .bind(now())
        .execute(db)
        .await?;
    ensure_settings(db, &id).await?;
    get(db, &id).await
}

pub async fn delete(db: &Db, id: &str) -> Result<()> {
    sqlx::query("DELETE FROM projects WHERE id = ?").bind(id).execute(db).await?;
    Ok(())
}

pub async fn set_favorite(db: &Db, id: &str, fav: bool) -> Result<()> {
    sqlx::query("UPDATE projects SET favorite = ? WHERE id = ?").bind(fav as i64).bind(id).execute(db).await?;
    Ok(())
}

pub async fn touch_synced(db: &Db, id: &str) -> Result<()> {
    sqlx::query("UPDATE projects SET last_synced_at = ? WHERE id = ?").bind(now()).bind(id).execute(db).await?;
    Ok(())
}

pub async fn get_settings(db: &Db, project_id: &str) -> Result<ProjectSettings> {
    ensure_settings(db, project_id).await?;
    let r = sqlx::query("SELECT settings_json FROM project_settings WHERE project_id = ?").bind(project_id).fetch_one(db).await?;
    let mut s: ProjectSettings = serde_json::from_str(&r.get::<String, _>("settings_json")).unwrap_or_default();
    let a = sqlx::query("SELECT rules_json FROM automation_rules WHERE project_id = ?").bind(project_id).fetch_one(db).await?;
    s.automation = serde_json::from_str::<AutomationRules>(&a.get::<String, _>("rules_json")).unwrap_or_default();
    Ok(s)
}

/// Persist settings for exactly one project (transactional; other projects are untouched).
pub async fn put_settings(db: &Db, project_id: &str, s: &ProjectSettings) -> Result<ProjectSettings> {
    validate_settings(s)?;
    get(db, project_id).await?;
    ensure_settings(db, project_id).await?;
    let ts = now();
    let mut tx = db.begin().await?;
    sqlx::query("UPDATE project_settings SET settings_json = ?, updated_at = ? WHERE project_id = ?")
        .bind(json(s))
        .bind(&ts)
        .bind(project_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE automation_rules SET enabled = ?, paused = ?, poll_interval_minutes = ?, rules_json = ?, updated_at = ? WHERE project_id = ?")
        .bind(s.automation.enabled as i64)
        .bind(s.automation.paused as i64)
        .bind(s.automation.poll_interval_minutes as i64)
        .bind(json(&s.automation))
        .bind(&ts)
        .bind(project_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    get_settings(db, project_id).await
}

pub fn validate_settings(s: &ProjectSettings) -> Result<()> {
    use crate::models::PublishMode;
    if s.automation.poll_interval_minutes < 1 || s.automation.poll_interval_minutes > 24 * 60 {
        return Err(AppError::Invalid("polling interval must be between 1 and 1440 minutes".into()));
    }
    if !(0.0..=1.0).contains(&s.publishing.min_confidence) {
        return Err(AppError::Invalid("minimum confidence must be between 0 and 1".into()));
    }
    if s.publishing.mode != PublishMode::Manual && !s.publishing.auto_publish_acknowledged {
        return Err(AppError::Invalid(
            "automatic publishing requires explicit acknowledgement in the project's publishing settings".into(),
        ));
    }
    if s.review.max_concurrent_reviews == 0 {
        return Err(AppError::Invalid("max concurrent reviews must be at least 1".into()));
    }
    Ok(())
}

#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint {
    pub last_polled_at: Option<String>,
    pub last_success_at: Option<String>,
    pub updated_cursor: Option<String>,
    pub etag: Option<String>,
    pub baseline_done: bool,
    pub last_error: Option<String>,
}

pub async fn get_checkpoint(db: &Db, project_id: &str) -> Result<Checkpoint> {
    let r = sqlx::query("SELECT * FROM sync_checkpoints WHERE project_id = ?").bind(project_id).fetch_optional(db).await?;
    Ok(r.map(|r| Checkpoint {
        last_polled_at: r.get("last_polled_at"),
        last_success_at: r.get("last_success_at"),
        updated_cursor: r.get("updated_cursor"),
        etag: r.get("etag"),
        baseline_done: r.get::<i64, _>("baseline_done") != 0,
        last_error: r.get("last_error"),
    })
    .unwrap_or_default())
}

pub async fn put_checkpoint(db: &Db, project_id: &str, c: &Checkpoint) -> Result<()> {
    sqlx::query("INSERT INTO sync_checkpoints (project_id, last_polled_at, last_success_at, updated_cursor, etag, baseline_done, last_error) VALUES (?,?,?,?,?,?,?)
                 ON CONFLICT(project_id) DO UPDATE SET last_polled_at=excluded.last_polled_at, last_success_at=excluded.last_success_at, updated_cursor=excluded.updated_cursor, etag=excluded.etag, baseline_done=excluded.baseline_done, last_error=excluded.last_error")
        .bind(project_id)
        .bind(&c.last_polled_at)
        .bind(&c.last_success_at)
        .bind(&c.updated_cursor)
        .bind(&c.etag)
        .bind(c.baseline_done as i64)
        .bind(&c.last_error)
        .execute(db)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn settings_are_isolated_per_project() {
        let db = crate::database::open_memory().await.unwrap();
        sqlx::query("INSERT INTO connections (id, platform, name, base_url, credential_ref, created_at, updated_at) VALUES ('c1','github','gh','https://github.com','connection:c1','t','t')")
            .execute(&db).await.unwrap();
        let mk = |id: &str, name: &str| RemoteRepository { remote_id: id.into(), name: name.into(), namespace: "o".into(), full_name: format!("o/{name}"), web_url: "u".into(), visibility: "private".into(), ..Default::default() };
        let p1 = upsert_remote(&db, Platform::Github, "c1", &mk("1", "a"), &[]).await.unwrap();
        let p2 = upsert_remote(&db, Platform::Github, "c1", &mk("2", "b"), &[]).await.unwrap();
        // same identity → same project
        let p1b = upsert_remote(&db, Platform::Github, "c1", &mk("1", "a-renamed"), &[]).await.unwrap();
        assert_eq!(p1.id, p1b.id);
        assert_eq!(p1b.name, "a-renamed");

        let mut s1 = get_settings(&db, &p1.id).await.unwrap();
        s1.automation.enabled = true;
        s1.automation.poll_interval_minutes = 2;
        s1.review.model = Some("model-x".into());
        put_settings(&db, &p1.id, &s1).await.unwrap();

        let s2 = get_settings(&db, &p2.id).await.unwrap();
        assert!(!s2.automation.enabled);
        assert_eq!(s2.automation.poll_interval_minutes, 5);
        assert_eq!(s2.review.model, None);
        let s1r = get_settings(&db, &p1.id).await.unwrap();
        assert!(s1r.automation.enabled);
        assert_eq!(s1r.review.model.as_deref(), Some("model-x"));
    }

    #[tokio::test]
    async fn auto_publish_requires_ack() {
        let mut s = ProjectSettings::default();
        s.publishing.mode = crate::models::PublishMode::FullAuto;
        assert!(validate_settings(&s).is_err());
        s.publishing.auto_publish_acknowledged = true;
        assert!(validate_settings(&s).is_ok());
    }
}

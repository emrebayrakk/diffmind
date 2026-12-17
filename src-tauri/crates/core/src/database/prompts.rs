//! Prompts, prompt versions and review profiles.

use super::{from_json, json, Db};
use crate::models::{ContextScope, Prompt, PromptVersion, ReviewIntensity, ReviewProfile, Severity};
use crate::util::{new_id, now};
use crate::{AppError, Result};
use serde::{Deserialize, Serialize};
use sqlx::sqlite::SqliteRow;
use sqlx::Row;

fn prompt_row(r: &SqliteRow) -> Prompt {
    Prompt {
        id: r.get("id"),
        name: r.get("name"),
        description: r.get("description"),
        content: r.get("content"),
        language_filters: from_json(r.get("language_filters_json")),
        categories: from_json(r.get("categories_json")),
        severity_filters: from_json(r.get("severity_filters_json")),
        enabled: r.get::<i64, _>("enabled") != 0,
        is_default: r.get::<i64, _>("is_default") != 0,
        builtin: r.get::<i64, _>("builtin") != 0,
        version: r.get("version"),
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptInput {
    pub name: String,
    pub description: Option<String>,
    pub content: String,
    #[serde(default)]
    pub language_filters: Vec<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub severity_filters: Vec<Severity>,
    #[serde(default = "yes")]
    pub enabled: bool,
}
fn yes() -> bool {
    true
}

pub async fn list(db: &Db) -> Result<Vec<Prompt>> {
    let rows = sqlx::query("SELECT * FROM prompts ORDER BY builtin DESC, name COLLATE NOCASE").fetch_all(db).await?;
    Ok(rows.iter().map(prompt_row).collect())
}

pub async fn get(db: &Db, id: &str) -> Result<Prompt> {
    let r = sqlx::query("SELECT * FROM prompts WHERE id = ?")
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("prompt {id}")))?;
    Ok(prompt_row(&r))
}

pub async fn get_default(db: &Db) -> Result<Option<Prompt>> {
    let r = sqlx::query("SELECT * FROM prompts WHERE is_default = 1 AND enabled = 1 LIMIT 1").fetch_optional(db).await?;
    Ok(r.map(|r| prompt_row(&r)))
}

fn validate(i: &PromptInput) -> Result<()> {
    if i.name.trim().is_empty() {
        return Err(AppError::Invalid("prompt name is required".into()));
    }
    if i.content.trim().is_empty() {
        return Err(AppError::Invalid("prompt content is required".into()));
    }
    if i.content.len() > 100_000 {
        return Err(AppError::Invalid("prompt content is too long (max 100k characters)".into()));
    }
    Ok(())
}

pub async fn create_with_id(db: &Db, id: &str, i: &PromptInput, builtin: bool) -> Result<Prompt> {
    validate(i)?;
    let ts = now();
    let mut tx = db.begin().await?;
    sqlx::query("INSERT INTO prompts (id, name, description, content, language_filters_json, categories_json, severity_filters_json, enabled, is_default, builtin, version, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,0,?,1,?,?)")
        .bind(id)
        .bind(i.name.trim())
        .bind(&i.description)
        .bind(&i.content)
        .bind(json(&i.language_filters))
        .bind(json(&i.categories))
        .bind(json(&i.severity_filters))
        .bind(i.enabled as i64)
        .bind(builtin as i64)
        .bind(&ts)
        .bind(&ts)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO prompt_versions (prompt_id, version, content, created_at) VALUES (?, 1, ?, ?)")
        .bind(id)
        .bind(&i.content)
        .bind(&ts)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    get(db, id).await
}

pub async fn create(db: &Db, i: &PromptInput) -> Result<Prompt> {
    create_with_id(db, &new_id(), i, false).await
}

/// Every content change creates a new version.
pub async fn update(db: &Db, id: &str, i: &PromptInput) -> Result<Prompt> {
    validate(i)?;
    let p = get(db, id).await?;
    if p.builtin && p.content != i.content {
        return Err(AppError::Invalid("built-in prompts cannot be edited; duplicate it to customize".into()));
    }
    let ts = now();
    let mut tx = db.begin().await?;
    let version = if p.content != i.content { p.version + 1 } else { p.version };
    if version != p.version {
        sqlx::query("INSERT INTO prompt_versions (prompt_id, version, content, created_at) VALUES (?,?,?,?)")
            .bind(id)
            .bind(version)
            .bind(&i.content)
            .bind(&ts)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("UPDATE prompts SET name=?, description=?, content=?, language_filters_json=?, categories_json=?, severity_filters_json=?, enabled=?, version=?, updated_at=? WHERE id=?")
        .bind(i.name.trim())
        .bind(&i.description)
        .bind(&i.content)
        .bind(json(&i.language_filters))
        .bind(json(&i.categories))
        .bind(json(&i.severity_filters))
        .bind(i.enabled as i64)
        .bind(version)
        .bind(&ts)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    get(db, id).await
}

pub async fn delete(db: &Db, id: &str) -> Result<()> {
    let p = get(db, id).await?;
    if p.builtin {
        return Err(AppError::Invalid("built-in prompts cannot be deleted (disable it instead)".into()));
    }
    sqlx::query("DELETE FROM prompts WHERE id = ?").bind(id).execute(db).await?;
    Ok(())
}

pub async fn set_enabled(db: &Db, id: &str, enabled: bool) -> Result<()> {
    sqlx::query("UPDATE prompts SET enabled = ?, is_default = CASE WHEN ? = 0 THEN 0 ELSE is_default END WHERE id = ?")
        .bind(enabled as i64)
        .bind(enabled as i64)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn set_default(db: &Db, id: &str) -> Result<()> {
    get(db, id).await?;
    let mut tx = db.begin().await?;
    sqlx::query("UPDATE prompts SET is_default = 0").execute(&mut *tx).await?;
    sqlx::query("UPDATE prompts SET is_default = 1, enabled = 1 WHERE id = ?").bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn duplicate(db: &Db, id: &str) -> Result<Prompt> {
    let p = get(db, id).await?;
    create(
        db,
        &PromptInput {
            name: format!("{} (copy)", p.name),
            description: p.description,
            content: p.content,
            language_filters: p.language_filters,
            categories: p.categories,
            severity_filters: p.severity_filters,
            enabled: true,
        },
    )
    .await
}

pub async fn versions(db: &Db, id: &str) -> Result<Vec<PromptVersion>> {
    let rows = sqlx::query("SELECT * FROM prompt_versions WHERE prompt_id = ? ORDER BY version DESC").bind(id).fetch_all(db).await?;
    Ok(rows
        .into_iter()
        .map(|r| PromptVersion { prompt_id: r.get("prompt_id"), version: r.get("version"), content: r.get("content"), created_at: r.get("created_at") })
        .collect())
}

// ───────────────────────────── Review profiles ─────────────────────────────

fn parse_enum<T: serde::de::DeserializeOwned>(s: String) -> std::result::Result<T, serde_json::Error> {
    serde_json::from_value(serde_json::Value::String(s))
}

fn profile_row(r: &SqliteRow) -> ReviewProfile {
    ReviewProfile {
        id: r.get("id"),
        name: r.get("name"),
        description: r.get("description"),
        provider_id: r.get("provider_id"),
        model: r.get("model"),
        prompt_id: r.get("prompt_id"),
        categories: from_json(r.get("categories_json")),
        min_severity: Severity::parse(&r.get::<String, _>("min_severity")).unwrap_or(Severity::Low),
        min_confidence: r.get("min_confidence"),
        intensity: parse_enum(r.get("intensity")).unwrap_or(ReviewIntensity::Standard),
        context_scope: parse_enum(r.get("context_scope")).unwrap_or(ContextScope::Surrounding),
        excluded_files: from_json(r.get("excluded_files_json")),
        instructions: r.get("instructions"),
        comment_format: r.get("comment_format"),
        version: r.get("version"),
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileInput {
    pub name: String,
    pub description: Option<String>,
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub prompt_id: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    pub min_severity: Severity,
    pub min_confidence: f64,
    pub intensity: ReviewIntensity,
    pub context_scope: ContextScope,
    #[serde(default)]
    pub excluded_files: Vec<String>,
    pub instructions: Option<String>,
    pub comment_format: Option<String>,
}

fn enum_str<T: Serialize>(v: &T) -> String {
    serde_json::to_value(v).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()
}

pub async fn list_profiles(db: &Db) -> Result<Vec<ReviewProfile>> {
    let rows = sqlx::query("SELECT * FROM review_profiles ORDER BY name COLLATE NOCASE").fetch_all(db).await?;
    Ok(rows.iter().map(profile_row).collect())
}

pub async fn get_profile(db: &Db, id: &str) -> Result<ReviewProfile> {
    let r = sqlx::query("SELECT * FROM review_profiles WHERE id = ?")
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("review profile {id}")))?;
    Ok(profile_row(&r))
}

pub async fn save_profile(db: &Db, id: Option<&str>, i: &ProfileInput) -> Result<ReviewProfile> {
    if i.name.trim().is_empty() {
        return Err(AppError::Invalid("profile name is required".into()));
    }
    if !(0.0..=1.0).contains(&i.min_confidence) {
        return Err(AppError::Invalid("minimum confidence must be between 0 and 1".into()));
    }
    let ts = now();
    let empty = |s: &Option<String>| s.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(String::from);
    match id {
        Some(id) => {
            get_profile(db, id).await?;
            sqlx::query("UPDATE review_profiles SET name=?, description=?, provider_id=?, model=?, prompt_id=?, categories_json=?, min_severity=?, min_confidence=?, intensity=?, context_scope=?, excluded_files_json=?, instructions=?, comment_format=?, version = version + 1, updated_at=? WHERE id=?")
                .bind(i.name.trim()).bind(&i.description).bind(empty(&i.provider_id)).bind(empty(&i.model)).bind(empty(&i.prompt_id))
                .bind(json(&i.categories)).bind(i.min_severity.as_str()).bind(i.min_confidence).bind(enum_str(&i.intensity)).bind(enum_str(&i.context_scope))
                .bind(json(&i.excluded_files)).bind(&i.instructions).bind(&i.comment_format).bind(&ts).bind(id)
                .execute(db).await?;
            get_profile(db, id).await
        }
        None => {
            let id = new_id();
            sqlx::query("INSERT INTO review_profiles (id, name, description, provider_id, model, prompt_id, categories_json, min_severity, min_confidence, intensity, context_scope, excluded_files_json, instructions, comment_format, version, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,1,?,?)")
                .bind(&id).bind(i.name.trim()).bind(&i.description).bind(empty(&i.provider_id)).bind(empty(&i.model)).bind(empty(&i.prompt_id))
                .bind(json(&i.categories)).bind(i.min_severity.as_str()).bind(i.min_confidence).bind(enum_str(&i.intensity)).bind(enum_str(&i.context_scope))
                .bind(json(&i.excluded_files)).bind(&i.instructions).bind(&i.comment_format).bind(&ts).bind(&ts)
                .execute(db).await?;
            get_profile(db, &id).await
        }
    }
}

pub async fn delete_profile(db: &Db, id: &str) -> Result<()> {
    sqlx::query("DELETE FROM review_profiles WHERE id = ?").bind(id).execute(db).await?;
    Ok(())
}

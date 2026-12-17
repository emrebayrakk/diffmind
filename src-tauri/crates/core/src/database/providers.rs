use super::{json, Db};
use crate::models::{AiProviderConfig, ProviderKind, ProviderOptions};
use crate::security::locality::provider_locality;
use crate::security::vault::{provider_key, Vault};
use crate::util::{new_id, now};
use crate::{AppError, Result};
use serde::Deserialize;
use sqlx::sqlite::SqliteRow;
use sqlx::Row;

fn row_to(r: &SqliteRow, vault: &Vault) -> Result<AiProviderConfig> {
    let kind = ProviderKind::parse(&r.get::<String, _>("kind"))?;
    let endpoint: Option<String> = r.get("endpoint");
    let cref: Option<String> = r.get("credential_ref");
    Ok(AiProviderConfig {
        id: r.get("id"),
        name: r.get("name"),
        kind,
        locality: provider_locality(kind, endpoint.as_deref()),
        endpoint,
        model: r.get("model"),
        options: serde_json::from_str(&r.get::<String, _>("options_json")).unwrap_or_default(),
        enabled: r.get::<i64, _>("enabled") != 0,
        is_default: r.get::<i64, _>("is_default") != 0,
        has_credential: cref.map(|c| vault.get(&c).map(|v| v.is_some()).unwrap_or(false)).unwrap_or(false),
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInput {
    pub name: String,
    pub kind: ProviderKind,
    pub endpoint: Option<String>,
    pub model: Option<String>,
    #[serde(default)]
    pub options: ProviderOptions,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub is_default: bool,
    /// Write-only. Empty/None leaves the stored key unchanged.
    pub api_key: Option<String>,
}
fn yes() -> bool {
    true
}

fn default_endpoint(kind: ProviderKind) -> Option<&'static str> {
    match kind {
        ProviderKind::Openai => Some("https://api.openai.com/v1"),
        ProviderKind::Anthropic => Some("https://api.anthropic.com"),
        ProviderKind::Gemini => Some("https://generativelanguage.googleapis.com"),
        ProviderKind::Ollama => Some("http://localhost:11434"),
        ProviderKind::LmStudio => Some("http://localhost:1234/v1"),
        _ => None,
    }
}

fn validate(i: &ProviderInput) -> Result<Option<String>> {
    if i.name.trim().is_empty() {
        return Err(AppError::Invalid("provider name is required".into()));
    }
    let endpoint = i
        .endpoint
        .clone()
        .filter(|e| !e.trim().is_empty())
        .or_else(|| default_endpoint(i.kind).map(String::from))
        .map(|e| e.trim().trim_end_matches('/').to_string());
    if let Some(e) = &endpoint {
        url::Url::parse(e).map_err(|_| AppError::Invalid(format!("invalid endpoint URL: {e}")))?;
    }
    if matches!(i.kind, ProviderKind::OpenaiCompatible | ProviderKind::LocalEndpoint) && endpoint.is_none() {
        return Err(AppError::Invalid("an endpoint URL is required for this provider".into()));
    }
    if i.kind == ProviderKind::GenericCli {
        let g = i.options.generic.as_ref().ok_or_else(|| AppError::Invalid("custom CLI configuration is required".into()))?;
        if g.executable.trim().is_empty() {
            return Err(AppError::Invalid("executable path is required".into()));
        }
        if !matches!(g.input_strategy.as_str(), "stdin" | "file") {
            return Err(AppError::Invalid("input strategy must be stdin or file".into()));
        }
    }
    for (k, _) in &i.options.custom_headers {
        if k.trim().is_empty() || k.contains(['\r', '\n', ':']) {
            return Err(AppError::Invalid(format!("invalid header name: {k}")));
        }
    }
    Ok(endpoint)
}

pub async fn list(db: &Db, vault: &Vault) -> Result<Vec<AiProviderConfig>> {
    let rows = sqlx::query("SELECT * FROM ai_providers ORDER BY is_default DESC, name COLLATE NOCASE").fetch_all(db).await?;
    rows.iter().map(|r| row_to(r, vault)).collect()
}

pub async fn get(db: &Db, vault: &Vault, id: &str) -> Result<AiProviderConfig> {
    let r = sqlx::query("SELECT * FROM ai_providers WHERE id = ?")
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("AI provider {id}")))?;
    row_to(&r, vault)
}

pub async fn get_default(db: &Db, vault: &Vault) -> Result<Option<AiProviderConfig>> {
    let r = sqlx::query("SELECT * FROM ai_providers WHERE enabled = 1 ORDER BY is_default DESC, created_at LIMIT 1").fetch_optional(db).await?;
    r.map(|r| row_to(&r, vault)).transpose()
}

pub async fn api_key(db: &Db, vault: &Vault, id: &str) -> Result<Option<String>> {
    let r = sqlx::query("SELECT credential_ref FROM ai_providers WHERE id = ?").bind(id).fetch_optional(db).await?;
    match r.and_then(|r| r.get::<Option<String>, _>("credential_ref")) {
        Some(c) => vault.get(&c),
        None => Ok(None),
    }
}

pub async fn create(db: &Db, vault: &Vault, i: ProviderInput) -> Result<AiProviderConfig> {
    let endpoint = validate(&i)?;
    let id = new_id();
    let cref = provider_key(&id);
    let has_key = i.api_key.as_deref().map(|k| !k.trim().is_empty()).unwrap_or(false);
    if i.kind.needs_api_key() && !has_key {
        return Err(AppError::Invalid("an API key is required for this provider".into()));
    }
    if has_key {
        vault.set(&cref, i.api_key.as_deref().unwrap().trim())?;
    }
    let ts = now();
    let mut tx = db.begin().await?;
    if i.is_default {
        sqlx::query("UPDATE ai_providers SET is_default = 0").execute(&mut *tx).await?;
    }
    sqlx::query("INSERT INTO ai_providers (id, name, kind, endpoint, model, credential_ref, options_json, enabled, is_default, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?)")
        .bind(&id)
        .bind(i.name.trim())
        .bind(i.kind.as_str())
        .bind(&endpoint)
        .bind(i.model.as_deref().map(str::trim).filter(|m| !m.is_empty()))
        .bind(if has_key { Some(&cref) } else { None })
        .bind(json(&i.options))
        .bind(i.enabled as i64)
        .bind(i.is_default as i64)
        .bind(&ts)
        .bind(&ts)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    get(db, vault, &id).await
}

pub async fn update(db: &Db, vault: &Vault, id: &str, i: ProviderInput) -> Result<AiProviderConfig> {
    let existing = get(db, vault, id).await?;
    if existing.kind != i.kind {
        return Err(AppError::Invalid("provider kind cannot be changed; create a new provider".into()));
    }
    let endpoint = validate(&i)?;
    let cref = provider_key(id);
    let new_key = i.api_key.as_deref().map(str::trim).filter(|k| !k.is_empty());
    if let Some(k) = new_key {
        vault.set(&cref, k)?;
    }
    let mut tx = db.begin().await?;
    if i.is_default {
        sqlx::query("UPDATE ai_providers SET is_default = 0").execute(&mut *tx).await?;
    }
    sqlx::query("UPDATE ai_providers SET name=?, endpoint=?, model=?, options_json=?, enabled=?, is_default=?, credential_ref = COALESCE(?, credential_ref), updated_at=? WHERE id=?")
        .bind(i.name.trim())
        .bind(&endpoint)
        .bind(i.model.as_deref().map(str::trim).filter(|m| !m.is_empty()))
        .bind(json(&i.options))
        .bind(i.enabled as i64)
        .bind(i.is_default as i64)
        .bind(new_key.map(|_| cref.clone()))
        .bind(now())
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    get(db, vault, id).await
}

pub async fn delete(db: &Db, vault: &Vault, id: &str) -> Result<()> {
    sqlx::query("DELETE FROM ai_providers WHERE id = ?").bind(id).execute(db).await?;
    vault.delete(&provider_key(id))?;
    Ok(())
}

pub async fn save_models(db: &Db, provider_id: &str, models: &[String]) -> Result<()> {
    let mut tx = db.begin().await?;
    sqlx::query("DELETE FROM ai_models WHERE provider_id = ?").bind(provider_id).execute(&mut *tx).await?;
    let ts = now();
    for m in models {
        sqlx::query("INSERT OR IGNORE INTO ai_models (id, provider_id, name, fetched_at) VALUES (?,?,?,?)")
            .bind(new_id())
            .bind(provider_id)
            .bind(m)
            .bind(&ts)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

pub async fn cached_models(db: &Db, provider_id: &str) -> Result<Vec<String>> {
    let rows = sqlx::query("SELECT name FROM ai_models WHERE provider_id = ? ORDER BY name").bind(provider_id).fetch_all(db).await?;
    Ok(rows.into_iter().map(|r| r.get("name")).collect())
}

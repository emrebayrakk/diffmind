use super::Db;
use crate::models::{Connection, Platform};
use crate::security::vault::{connection_key, Vault};
use crate::util::{new_id, now};
use crate::{AppError, Result};
use sqlx::sqlite::SqliteRow;
use sqlx::Row;

fn row_to(r: &SqliteRow, vault: &Vault) -> Result<Connection> {
    let cref: String = r.get("credential_ref");
    Ok(Connection {
        id: r.get("id"),
        platform: Platform::parse(&r.get::<String, _>("platform"))?,
        name: r.get("name"),
        base_url: r.get("base_url"),
        username: r.get("username"),
        status: r.get("status"),
        has_credential: vault.get(&cref).map(|v| v.is_some()).unwrap_or(false),
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
    })
}

pub fn normalize_base_url(platform: Platform, raw: &str) -> Result<String> {
    let raw = raw.trim().trim_end_matches('/');
    let raw = if raw.is_empty() {
        match platform {
            Platform::Github => "https://github.com",
            Platform::Gitlab => "https://gitlab.com",
            Platform::Local => return Err(AppError::Invalid("local projects have no connection".into())),
        }
    } else {
        raw
    };
    let u = url::Url::parse(raw).map_err(|e| AppError::Invalid(format!("invalid server URL: {e}")))?;
    if u.scheme() != "https" && u.scheme() != "http" {
        return Err(AppError::Invalid("server URL must use http or https".into()));
    }
    Ok(raw.to_string())
}

pub async fn list(db: &Db, vault: &Vault) -> Result<Vec<Connection>> {
    let rows = sqlx::query("SELECT * FROM connections ORDER BY created_at").fetch_all(db).await?;
    rows.iter().map(|r| row_to(r, vault)).collect()
}

pub async fn get(db: &Db, vault: &Vault, id: &str) -> Result<Connection> {
    let r = sqlx::query("SELECT * FROM connections WHERE id = ?")
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("connection {id}")))?;
    row_to(&r, vault)
}

pub async fn credential_ref(db: &Db, id: &str) -> Result<String> {
    let r = sqlx::query("SELECT credential_ref FROM connections WHERE id = ?")
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("connection {id}")))?;
    Ok(r.get("credential_ref"))
}

pub async fn create(db: &Db, vault: &Vault, platform: Platform, name: &str, base_url: &str, token: &str) -> Result<Connection> {
    if token.trim().is_empty() {
        return Err(AppError::Invalid("access token is required".into()));
    }
    let id = new_id();
    let base = normalize_base_url(platform, base_url)?;
    let cref = connection_key(&id);
    vault.set(&cref, token.trim())?;
    let ts = now();
    let res = sqlx::query("INSERT INTO connections (id, platform, name, base_url, credential_ref, status, created_at, updated_at) VALUES (?,?,?,?,?, 'untested', ?, ?)")
        .bind(&id)
        .bind(platform.as_str())
        .bind(name.trim())
        .bind(&base)
        .bind(&cref)
        .bind(&ts)
        .bind(&ts)
        .execute(db)
        .await;
    if let Err(e) = res {
        let _ = vault.delete(&cref);
        return Err(e.into());
    }
    get(db, vault, &id).await
}

pub async fn update(db: &Db, vault: &Vault, id: &str, name: Option<&str>, base_url: Option<&str>, token: Option<&str>) -> Result<Connection> {
    let c = get(db, vault, id).await?;
    let name = name.map(|s| s.trim().to_string()).unwrap_or(c.name);
    let base = match base_url {
        Some(b) => normalize_base_url(c.platform, b)?,
        None => c.base_url,
    };
    if let Some(t) = token.filter(|t| !t.trim().is_empty()) {
        vault.set(&credential_ref(db, id).await?, t.trim())?;
    }
    sqlx::query("UPDATE connections SET name = ?, base_url = ?, status = 'untested', updated_at = ? WHERE id = ?")
        .bind(name)
        .bind(base)
        .bind(now())
        .bind(id)
        .execute(db)
        .await?;
    get(db, vault, id).await
}

pub async fn set_status(db: &Db, id: &str, status: &str, username: Option<&str>) -> Result<()> {
    sqlx::query("UPDATE connections SET status = ?, username = COALESCE(?, username), updated_at = ? WHERE id = ?")
        .bind(status)
        .bind(username)
        .bind(now())
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn delete(db: &Db, vault: &Vault, id: &str) -> Result<()> {
    let cref = credential_ref(db, id).await?;
    sqlx::query("DELETE FROM connections WHERE id = ?").bind(id).execute(db).await?;
    vault.delete(&cref)?;
    Ok(())
}

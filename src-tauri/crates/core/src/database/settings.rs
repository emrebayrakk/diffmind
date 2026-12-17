use super::Db;
use crate::models::AppSettings;
use crate::Result;
use sqlx::Row;

const KEY: &str = "app";

pub async fn get(db: &Db) -> Result<AppSettings> {
    let row = sqlx::query("SELECT value_json FROM app_settings WHERE key = ?").bind(KEY).fetch_optional(db).await?;
    Ok(row
        .and_then(|r| serde_json::from_str(&r.get::<String, _>("value_json")).ok())
        .unwrap_or_default())
}

pub async fn put(db: &Db, s: &AppSettings) -> Result<()> {
    sqlx::query("INSERT INTO app_settings (key, value_json) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json")
        .bind(KEY)
        .bind(super::json(s))
        .execute(db)
        .await?;
    Ok(())
}

pub async fn get_value(db: &Db, key: &str) -> Result<Option<serde_json::Value>> {
    let row = sqlx::query("SELECT value_json FROM app_settings WHERE key = ?").bind(key).fetch_optional(db).await?;
    Ok(row.and_then(|r| serde_json::from_str(&r.get::<String, _>("value_json")).ok()))
}

pub async fn set_value(db: &Db, key: &str, v: &serde_json::Value) -> Result<()> {
    sqlx::query("INSERT INTO app_settings (key, value_json) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json")
        .bind(key)
        .bind(v.to_string())
        .execute(db)
        .await?;
    Ok(())
}

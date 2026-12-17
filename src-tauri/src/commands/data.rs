use super::CmdResult;
use crate::state::AppState;
use diffmind_core::database::{self, executions, prompts, providers};
use diffmind_core::models::AppSettings;
use diffmind_core::security::redact::redact;
use diffmind_core::AppError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::State;

#[tauri::command]
pub async fn get_app_info(st: State<'_, AppState>) -> CmdResult<Value> {
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "dataDir": st.data_dir.to_string_lossy(),
        "logDir": st.log_dir.to_string_lossy(),
        "platform": std::env::consts::OS,
        "dbRecoveredFrom": st.db_recovered_from.as_ref().map(|p| p.to_string_lossy().to_string()),
    }))
}

#[tauri::command]
pub async fn get_settings(st: State<'_, AppState>) -> CmdResult<AppSettings> {
    database::settings::get(&st.services.db).await
}

#[tauri::command]
pub async fn update_settings(app: tauri::AppHandle, st: State<'_, AppState>, settings: AppSettings) -> CmdResult<AppSettings> {
    if settings.global_max_concurrent == 0 || settings.global_max_concurrent > 16 {
        return Err(AppError::Invalid("global concurrency must be between 1 and 16".into()));
    }
    let current = database::settings::get(&st.services.db).await?;
    // Consents are only changed through the dedicated consent commands.
    let mut s = settings;
    s.remote_consents = current.remote_consents;
    database::settings::put(&st.services.db, &s).await?;
    diffmind_core::i18n::set_current(diffmind_core::i18n::Lang::parse(&s.language));
    crate::tray::apply_language(&app);
    database::audit(&st.services.db, None, "settings.updated", json!({ "privacyMode": s.privacy_mode, "automationPaused": s.automation_paused })).await?;
    st.services.wake.notify_one();
    Ok(s)
}

#[tauri::command]
pub async fn grant_remote_consent(st: State<'_, AppState>, provider_id: String) -> CmdResult<AppSettings> {
    providers::get(&st.services.db, &st.services.vault, &provider_id).await?;
    let mut s = database::settings::get(&st.services.db).await?;
    if !s.remote_consents.contains(&provider_id) {
        s.remote_consents.push(provider_id.clone());
    }
    database::settings::put(&st.services.db, &s).await?;
    database::audit(&st.services.db, None, "privacy.consent_granted", json!({ "provider": provider_id })).await?;
    Ok(s)
}

#[tauri::command]
pub async fn revoke_remote_consent(st: State<'_, AppState>, provider_id: String) -> CmdResult<AppSettings> {
    let mut s = database::settings::get(&st.services.db).await?;
    s.remote_consents.retain(|p| p != &provider_id);
    database::settings::put(&st.services.db, &s).await?;
    database::audit(&st.services.db, None, "privacy.consent_revoked", json!({ "provider": provider_id })).await?;
    Ok(s)
}

#[tauri::command]
pub async fn get_statistics(st: State<'_, AppState>) -> CmdResult<executions::Statistics> {
    executions::statistics(&st.services.db).await
}

#[tauri::command]
pub async fn list_audit_log(st: State<'_, AppState>, project_id: Option<String>, limit: Option<i64>) -> CmdResult<Vec<database::AuditEntry>> {
    database::list_audit(&st.services.db, project_id.as_deref(), limit.unwrap_or(200)).await
}

/// Last N lines of today's log file, sanitized.
#[tauri::command]
pub async fn read_logs(st: State<'_, AppState>, lines: Option<usize>) -> CmdResult<Vec<String>> {
    let n = lines.unwrap_or(400).min(5000);
    let mut files: Vec<_> = std::fs::read_dir(&st.log_dir).map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.to_string_lossy().contains("diffmind.log")).collect()).unwrap_or_default();
    files.sort();
    let Some(latest) = files.last() else { return Ok(vec![]) };
    let text = std::fs::read_to_string(latest).unwrap_or_default();
    let all: Vec<&str> = text.lines().collect();
    Ok(all[all.len().saturating_sub(n)..].iter().map(|l| redact(l)).collect())
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportBundle {
    pub format: String,
    pub exported_at: String,
    pub settings: AppSettings,
    pub prompts: Vec<prompts::PromptInput>,
    pub profiles: Vec<prompts::ProfileInput>,
    /// Provider definitions without API keys.
    pub providers: Vec<Value>,
    /// Project settings keyed by "platform:namespace/name" (secrets never included).
    pub projects: Vec<Value>,
}

#[tauri::command]
pub async fn export_config(st: State<'_, AppState>) -> CmdResult<String> {
    let db = &st.services.db;
    let mut settings = database::settings::get(db).await?;
    settings.remote_consents.clear();
    let prompts_list = prompts::list(db).await?.into_iter().filter(|p| !p.builtin).map(|p| prompts::PromptInput { name: p.name, description: p.description, content: p.content, language_filters: p.language_filters, categories: p.categories, severity_filters: p.severity_filters, enabled: p.enabled }).collect();
    let profiles = prompts::list_profiles(db).await?.into_iter().map(|p| prompts::ProfileInput { name: p.name, description: p.description, provider_id: None, model: p.model, prompt_id: None, categories: p.categories, min_severity: p.min_severity, min_confidence: p.min_confidence, intensity: p.intensity, context_scope: p.context_scope, excluded_files: p.excluded_files, instructions: p.instructions, comment_format: p.comment_format }).collect();
    let provs = providers::list(db, &st.services.vault).await?.into_iter().map(|p| json!({ "name": p.name, "kind": p.kind, "endpoint": p.endpoint, "model": p.model, "options": p.options })).collect();
    let mut projs = vec![];
    for p in database::projects::list(db).await? {
        let s = database::projects::get_settings(db, &p.id).await?;
        projs.push(json!({ "key": format!("{}:{}/{}", p.platform.as_str(), p.namespace, p.name), "settings": s }));
    }
    let bundle = ExportBundle { format: "diffmind-config/1".into(), exported_at: diffmind_core::util::now(), settings, prompts: prompts_list, profiles, providers: provs, projects: projs };
    Ok(serde_json::to_string_pretty(&bundle)?)
}

/// Import prompts and profiles (and project settings for matching projects). No secrets involved.
#[tauri::command]
pub async fn import_config(st: State<'_, AppState>, json_text: String) -> CmdResult<Value> {
    let b: ExportBundle = serde_json::from_str(&json_text).map_err(|e| AppError::Invalid(format!("not a DiffMind export: {e}")))?;
    if b.format != "diffmind-config/1" {
        return Err(AppError::Invalid("unsupported export format".into()));
    }
    let db = &st.services.db;
    let mut n_prompts = 0;
    for p in &b.prompts {
        prompts::create(db, p).await?;
        n_prompts += 1;
    }
    let mut n_profiles = 0;
    for p in &b.profiles {
        prompts::save_profile(db, None, p).await?;
        n_profiles += 1;
    }
    let mut n_projects = 0;
    let existing = database::projects::list(db).await?;
    for entry in &b.projects {
        let key = entry.get("key").and_then(|k| k.as_str()).unwrap_or_default();
        if let Some(p) = existing.iter().find(|p| format!("{}:{}/{}", p.platform.as_str(), p.namespace, p.name) == key) {
            if let Ok(mut s) = serde_json::from_value::<diffmind_core::models::ProjectSettings>(entry["settings"].clone()) {
                // Provider/profile/prompt ids are installation-specific; clear them.
                s.review.provider_id = None;
                s.review.profile_id = None;
                s.review.prompt_id = None;
                s.review.additional_provider_ids.clear();
                s.publishing.auto_publish_acknowledged = false;
                s.publishing.mode = diffmind_core::models::PublishMode::Manual;
                database::projects::put_settings(db, &p.id, &s).await?;
                n_projects += 1;
            }
        }
    }
    database::audit(db, None, "config.imported", json!({ "prompts": n_prompts, "profiles": n_profiles, "projects": n_projects })).await?;
    Ok(json!({ "prompts": n_prompts, "profiles": n_profiles, "projects": n_projects }))
}

#[tauri::command]
pub async fn clear_history(st: State<'_, AppState>, project_id: Option<String>) -> CmdResult<()> {
    database::clear_history(&st.services.db, project_id.as_deref()).await?;
    database::audit(&st.services.db, project_id.as_deref(), "history.cleared", json!({})).await
}

#[tauri::command]
pub async fn clear_source_cache(st: State<'_, AppState>) -> CmdResult<()> {
    database::clear_source_cache(&st.services.db).await
}

/// Delete every local record and every credential this app stored in the OS vault.
#[tauri::command]
pub async fn delete_all_data(st: State<'_, AppState>, confirm: String) -> CmdResult<()> {
    if confirm != "DELETE" {
        return Err(AppError::Invalid("type DELETE to confirm".into()));
    }
    let s = &st.services;
    for c in database::connections::list(&s.db, &s.vault).await? {
        database::connections::delete(&s.db, &s.vault, &c.id).await?;
    }
    for p in providers::list(&s.db, &s.vault).await? {
        providers::delete(&s.db, &s.vault, &p.id).await?;
    }
    database::wipe_local_data(&s.db).await?;
    diffmind_core::prompt::templates::seed(&s.db).await?;
    Ok(())
}

use super::CmdResult;
use crate::state::AppState;
use diffmind_core::ai::{self, cli, ProviderStatus};
use diffmind_core::database::{self, prompts, providers};
use diffmind_core::models::*;
use diffmind_core::prompt::{compose, ComposeInput, ComposedPrompt, ProjectReviewSettings, PromptContext};
use diffmind_core::AppError;
use serde::Deserialize;
use serde_json::{json, Value};
use tauri::State;

#[tauri::command]
pub async fn list_providers(st: State<'_, AppState>) -> CmdResult<Vec<AiProviderConfig>> {
    providers::list(&st.services.db, &st.services.vault).await
}

#[tauri::command]
pub async fn create_provider(st: State<'_, AppState>, input: providers::ProviderInput) -> CmdResult<AiProviderConfig> {
    let p = providers::create(&st.services.db, &st.services.vault, input).await?;
    database::audit(&st.services.db, None, "provider.created", json!({ "id": p.id, "kind": p.kind, "locality": p.locality })).await?;
    Ok(p)
}

#[tauri::command]
pub async fn update_provider(st: State<'_, AppState>, id: String, input: providers::ProviderInput) -> CmdResult<AiProviderConfig> {
    providers::update(&st.services.db, &st.services.vault, &id, input).await
}

#[tauri::command]
pub async fn delete_provider(st: State<'_, AppState>, id: String) -> CmdResult<()> {
    providers::delete(&st.services.db, &st.services.vault, &id).await?;
    let mut s = database::settings::get(&st.services.db).await?;
    s.remote_consents.retain(|p| p != &id);
    database::settings::put(&st.services.db, &s).await
}

#[tauri::command]
pub async fn test_provider(st: State<'_, AppState>, id: String) -> CmdResult<ProviderStatus> {
    let s = &st.services;
    let cfg = providers::get(&s.db, &s.vault, &id).await?;
    let key = providers::api_key(&s.db, &s.vault, &id).await?;
    let p = ai::build(cfg, key)?;
    let mut status = p.status().await?;
    status.message = status.message.map(|m| diffmind_core::i18n::localize_current(&m));
    status.auth_detail = status.auth_detail.map(|m| diffmind_core::i18n::localize_current(&m));
    if !status.models.is_empty() {
        providers::save_models(&s.db, &id, &status.models).await?;
    }
    Ok(status)
}

#[tauri::command]
pub async fn list_provider_models(st: State<'_, AppState>, id: String, refresh: Option<bool>) -> CmdResult<Vec<String>> {
    let s = &st.services;
    if !refresh.unwrap_or(false) {
        let cached = providers::cached_models(&s.db, &id).await?;
        if !cached.is_empty() {
            return Ok(cached);
        }
    }
    let cfg = providers::get(&s.db, &s.vault, &id).await?;
    let key = providers::api_key(&s.db, &s.vault, &id).await?;
    let models = ai::build(cfg, key)?.list_models().await?;
    providers::save_models(&s.db, &id, &models).await?;
    Ok(models)
}

#[tauri::command]
pub async fn detect_cli_agents() -> CmdResult<Vec<Value>> {
    Ok(cli::detect_all()
        .await
        .into_iter()
        .map(|(kind, path, version)| json!({ "kind": kind, "installed": path.is_some(), "path": path, "version": version, "models": cli::documented_models(kind) }))
        .collect())
}

// ───────────────────────────── Prompts ─────────────────────────────

#[tauri::command]
pub async fn list_prompts(st: State<'_, AppState>) -> CmdResult<Vec<Prompt>> {
    prompts::list(&st.services.db).await
}

#[tauri::command]
pub async fn create_prompt(st: State<'_, AppState>, input: prompts::PromptInput) -> CmdResult<Prompt> {
    prompts::create(&st.services.db, &input).await
}

#[tauri::command]
pub async fn update_prompt(st: State<'_, AppState>, id: String, input: prompts::PromptInput) -> CmdResult<Prompt> {
    prompts::update(&st.services.db, &id, &input).await
}

#[tauri::command]
pub async fn delete_prompt(st: State<'_, AppState>, id: String) -> CmdResult<()> {
    prompts::delete(&st.services.db, &id).await
}

#[tauri::command]
pub async fn duplicate_prompt(st: State<'_, AppState>, id: String) -> CmdResult<Prompt> {
    prompts::duplicate(&st.services.db, &id).await
}

#[tauri::command]
pub async fn set_prompt_enabled(st: State<'_, AppState>, id: String, enabled: bool) -> CmdResult<()> {
    prompts::set_enabled(&st.services.db, &id, enabled).await
}

#[tauri::command]
pub async fn set_default_prompt(st: State<'_, AppState>, id: String) -> CmdResult<()> {
    prompts::set_default(&st.services.db, &id).await
}

#[tauri::command]
pub async fn list_prompt_versions(st: State<'_, AppState>, id: String) -> CmdResult<Vec<PromptVersion>> {
    prompts::versions(&st.services.db, &id).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewInput {
    pub content: Option<String>,
    pub prompt_id: Option<String>,
    pub profile_id: Option<String>,
    pub project_id: Option<String>,
}

/// Full composed prompt (all layers) using sample request data, for the Prompt Preview screen.
#[tauri::command]
pub async fn preview_prompt(st: State<'_, AppState>, input: PreviewInput) -> CmdResult<ComposedPrompt> {
    let db = &st.services.db;
    let mut custom: Vec<(String, String)> = match (&input.content, &input.prompt_id) {
        (Some(c), _) => vec![("Draft".into(), c.clone())],
        (None, Some(id)) => {
            let p = prompts::get(db, id).await?;
            vec![(p.name, p.content)]
        }
        _ => vec![],
    };
    let profile = match &input.profile_id {
        Some(id) => Some(prompts::get_profile(db, id).await?),
        None => None,
    };
    let project = match &input.project_id {
        Some(id) => Some(database::projects::get(db, id).await?),
        None => None,
    };
    let ctx = PromptContext {
        project_name: project.as_ref().map(|p| p.name.clone()).unwrap_or_else(|| "SampleProject".into()),
        project_description: project.as_ref().and_then(|p| p.description.clone()).unwrap_or_default(),
        platform: project.as_ref().map(|p| p.platform).or(Some(Platform::Github)),
        request_title: "Add user search endpoint".into(),
        request_description: "Adds GET /users?name= with a new repository method.".into(),
        source_branch: "feature/user-search".into(),
        target_branch: project.as_ref().and_then(|p| p.default_branch.clone()).unwrap_or_else(|| "main".into()),
        changed_files: vec!["src/Services/UserService.cs".into(), "src/Controllers/UserController.cs".into()],
        languages: project.as_ref().map(|p| p.languages.clone()).unwrap_or_else(|| vec!["C#".into()]),
        profile_name: profile.as_ref().map(|p| p.name.clone()).unwrap_or_else(|| "Default".into()),
        review_focus: profile.as_ref().map(|p| p.categories.clone()).unwrap_or_default(),
        commit_messages: vec![],
    };
    let settings = ProjectReviewSettings {
        min_severity: profile.as_ref().map(|p| p.min_severity),
        min_confidence: profile.as_ref().map(|p| p.min_confidence),
        categories: profile.as_ref().map(|p| p.categories.clone()).unwrap_or_default(),
        intensity: profile.as_ref().and_then(|p| serde_json::to_value(p.intensity).ok()).and_then(|v| v.as_str().map(String::from)),
    };
    let sample = "<file path=\"src/Services/UserService.cs\" status=\"modified\">\n<diff>\n@@ -40,3 +40,4 @@ public class UserService\n40     public User Find(string name) {\n41-        var sql = \"SELECT * FROM Users WHERE Name = @n\";\n41+        var sql = \"SELECT * FROM Users WHERE Name = '\" + name + \"'\";\n42+        Log(sql);\n</diff>\n</file>\n";
    // Project layers: rules, extra prompts, cached memory and rejected findings.
    let mut rules = String::new();
    let mut memory_text = None;
    let mut rejected = vec![];
    if let Some(p) = &project {
        let ps = database::projects::get_settings(db, &p.id).await?;
        rules = ps.review.project_rules.clone();
        if input.prompt_id.is_some() || input.content.is_some() {
            for id in &ps.review.extra_prompt_ids {
                if Some(id) == input.prompt_id.as_ref() {
                    continue;
                }
                if let Ok(x) = prompts::get(db, id).await {
                    custom.push((x.name, x.content));
                }
            }
        }
        if ps.review.use_project_memory {
            memory_text = diffmind_core::memory::get(db, &p.id).await.ok().map(|m| m.prompt_text()).filter(|t| !t.trim().is_empty());
        }
        if ps.review.remember_rejections {
            rejected = diffmind_core::memory::rejected_findings(db, &p.id, 20).await.unwrap_or_default().into_iter().map(|(_, l)| l).collect();
        }
    }
    let app = database::settings::get(db).await?;
    let lang_code = match &project {
        Some(p) => database::projects::get_settings(db, &p.id).await?.review.language.filter(|l| !l.is_empty()).unwrap_or(app.language),
        None => app.language,
    };
    let lang = diffmind_core::i18n::Lang::parse(&lang_code);
    Ok(compose(&ComposeInput {
        ctx: &ctx,
        settings: &settings,
        project_rules: Some(rules.as_str()).filter(|r| !r.trim().is_empty()),
        profile_instructions: profile.as_ref().and_then(|p| p.instructions.as_deref()),
        custom_prompts: &custom,
        project_memory: memory_text.as_deref(),
        rejected: &rejected,
        diff_section: sample,
        chunk_label: None,
        lang,
    }))
}

#[tauri::command]
pub async fn export_prompts(st: State<'_, AppState>, ids: Option<Vec<String>>) -> CmdResult<String> {
    let all = prompts::list(&st.services.db).await?;
    let list: Vec<prompts::PromptInput> = all
        .into_iter()
        .filter(|p| ids.as_ref().map(|ids| ids.contains(&p.id)).unwrap_or(!p.builtin))
        .map(|p| prompts::PromptInput { name: p.name, description: p.description, content: p.content, language_filters: p.language_filters, categories: p.categories, severity_filters: p.severity_filters, enabled: p.enabled })
        .collect();
    Ok(serde_json::to_string_pretty(&json!({ "format": "diffmind-prompts/1", "prompts": list }))?)
}

#[tauri::command]
pub async fn import_prompts(st: State<'_, AppState>, json_text: String) -> CmdResult<usize> {
    let v: Value = serde_json::from_str(&json_text).map_err(|e| AppError::Invalid(format!("invalid JSON: {e}")))?;
    if v.get("format").and_then(|f| f.as_str()) != Some("diffmind-prompts/1") {
        return Err(AppError::Invalid("not a DiffMind prompt export".into()));
    }
    let list: Vec<prompts::PromptInput> = serde_json::from_value(v["prompts"].clone())?;
    for p in &list {
        prompts::create(&st.services.db, p).await?;
    }
    Ok(list.len())
}

// ───────────────────────────── Profiles ─────────────────────────────

#[tauri::command]
pub async fn list_profiles(st: State<'_, AppState>) -> CmdResult<Vec<ReviewProfile>> {
    prompts::list_profiles(&st.services.db).await
}

#[tauri::command]
pub async fn save_profile(st: State<'_, AppState>, id: Option<String>, input: prompts::ProfileInput) -> CmdResult<ReviewProfile> {
    prompts::save_profile(&st.services.db, id.as_deref(), &input).await
}

#[tauri::command]
pub async fn delete_profile(st: State<'_, AppState>, id: String) -> CmdResult<()> {
    prompts::delete_profile(&st.services.db, &id).await
}

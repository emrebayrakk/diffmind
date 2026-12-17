use super::CmdResult;
use crate::state::AppState;
use diffmind_core::database::{self, connections, projects, requests};
use diffmind_core::hosting;
use diffmind_core::localrepo::{self, LocalDiffMode};
use diffmind_core::models::*;
use diffmind_core::AppError;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::State;

#[tauri::command]
pub async fn list_connections(st: State<'_, AppState>) -> CmdResult<Vec<Connection>> {
    connections::list(&st.services.db, &st.services.vault).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionInput {
    pub platform: Platform,
    pub name: String,
    pub base_url: Option<String>,
    /// Write-only: stored straight into the OS credential store.
    pub token: Option<String>,
}

#[tauri::command]
pub async fn create_connection(st: State<'_, AppState>, input: ConnectionInput) -> CmdResult<Connection> {
    let s = &st.services;
    let c = connections::create(&s.db, &s.vault, input.platform, &input.name, input.base_url.as_deref().unwrap_or(""), input.token.as_deref().unwrap_or("")).await?;
    database::audit(&s.db, None, "connection.created", json!({ "id": c.id, "platform": c.platform, "baseUrl": c.base_url })).await?;
    Ok(c)
}

#[tauri::command]
pub async fn update_connection(st: State<'_, AppState>, id: String, input: ConnectionInput) -> CmdResult<Connection> {
    let s = &st.services;
    let c = connections::update(&s.db, &s.vault, &id, Some(&input.name), input.base_url.as_deref(), input.token.as_deref()).await?;
    database::audit(&s.db, None, "connection.updated", json!({ "id": id, "tokenReplaced": input.token.as_deref().map(|t| !t.is_empty()).unwrap_or(false) })).await?;
    Ok(c)
}

#[tauri::command]
pub async fn delete_connection(st: State<'_, AppState>, id: String) -> CmdResult<()> {
    let s = &st.services;
    connections::delete(&s.db, &s.vault, &id).await?;
    database::audit(&s.db, None, "connection.deleted", json!({ "id": id })).await
}

#[tauri::command]
pub async fn test_connection(st: State<'_, AppState>, id: String) -> CmdResult<ConnectionStatus> {
    let s = &st.services;
    let h = hosting::for_connection(&s.db, &s.vault, &id).await?;
    match h.test_connection().await {
        Ok(status) => {
            connections::set_status(&s.db, &id, "connected", status.username.as_deref()).await?;
            Ok(status)
        }
        Err(e) => {
            connections::set_status(&s.db, &id, &format!("error: {}", e.kind()), None).await?;
            Err(e)
        }
    }
}

#[tauri::command]
pub async fn list_remote_repositories(st: State<'_, AppState>, connection_id: String, search: Option<String>) -> CmdResult<Vec<RemoteRepository>> {
    let h = hosting::for_connection(&st.services.db, &st.services.vault, &connection_id).await?;
    h.list_repositories(&RepositoryFilter { search, ..Default::default() }).await
}

#[tauri::command]
pub async fn list_projects(st: State<'_, AppState>) -> CmdResult<Vec<Project>> {
    projects::list(&st.services.db).await
}

#[tauri::command]
pub async fn import_project(st: State<'_, AppState>, connection_id: String, repo: RemoteRepository) -> CmdResult<Project> {
    let s = &st.services;
    let c = connections::get(&s.db, &s.vault, &connection_id).await?;
    let h = hosting::for_connection(&s.db, &s.vault, &connection_id).await?;
    let langs = h.repository_languages(&RepoRef { remote_id: repo.remote_id.clone(), full_name: repo.full_name.clone() }).await.unwrap_or_default();
    let p = projects::upsert_remote(&s.db, c.platform, &connection_id, &repo, &langs).await?;
    database::audit(&s.db, Some(&p.id), "project.imported", json!({ "name": repo.full_name })).await?;
    Ok(p)
}

#[tauri::command]
pub async fn add_local_project(st: State<'_, AppState>, path: String) -> CmdResult<Project> {
    let p2 = path.clone();
    let info = tokio::task::spawn_blocking(move || localrepo::info(&p2)).await.map_err(|e| AppError::Other(e.to_string()))??;
    projects::add_local(&st.services.db, &info.path, &info.name, info.current_branch.as_deref()).await
}

#[tauri::command]
pub async fn delete_project(st: State<'_, AppState>, id: String) -> CmdResult<()> {
    projects::delete(&st.services.db, &id).await?;
    database::audit(&st.services.db, None, "project.deleted", json!({ "id": id })).await
}

#[tauri::command]
pub async fn set_project_favorite(st: State<'_, AppState>, id: String, favorite: bool) -> CmdResult<()> {
    projects::set_favorite(&st.services.db, &id, favorite).await
}

#[tauri::command]
pub async fn get_project_memory(st: State<'_, AppState>, id: String) -> CmdResult<diffmind_core::memory::ProjectMemory> {
    diffmind_core::memory::get(&st.services.db, &id).await
}

#[tauri::command]
pub async fn refresh_project_memory(st: State<'_, AppState>, id: String) -> CmdResult<diffmind_core::memory::ProjectMemory> {
    diffmind_core::automation::runner::refresh_project_memory(&st.services, &id).await
}

#[tauri::command]
pub async fn update_project_memory_notes(st: State<'_, AppState>, id: String, notes: String) -> CmdResult<diffmind_core::memory::ProjectMemory> {
    diffmind_core::memory::save_notes(&st.services.db, &id, &notes).await
}

#[tauri::command]
pub async fn get_project_settings(st: State<'_, AppState>, id: String) -> CmdResult<ProjectSettings> {
    projects::get_settings(&st.services.db, &id).await
}

#[tauri::command]
pub async fn update_project_settings(st: State<'_, AppState>, id: String, settings: ProjectSettings) -> CmdResult<ProjectSettings> {
    let s = &st.services;
    let before = projects::get_settings(&s.db, &id).await?;
    let after = projects::put_settings(&s.db, &id, &settings).await?;
    database::audit(&s.db, Some(&id), "project.settings_updated", json!({
        "automationEnabled": after.automation.enabled,
        "publishMode": after.publishing.mode,
        "publishModeChanged": before.publishing.mode != after.publishing.mode,
    }))
    .await?;
    s.wake.notify_one();
    Ok(after)
}

/// Fetch requests from the hosting platform and store snapshots (does not trigger automation).
#[tauri::command]
pub async fn refresh_requests(st: State<'_, AppState>, project_id: String, state: Option<String>) -> CmdResult<Vec<requests::StoredRequest>> {
    let s = &st.services;
    let p = projects::get(&s.db, &project_id).await?;
    let conn = p.connection_id.clone().ok_or_else(|| AppError::Invalid("local projects have no pull requests".into()))?;
    let h = hosting::for_connection(&s.db, &s.vault, &conn).await?;
    let list = h.list_review_requests(&p.repo_ref(), &ReviewRequestQuery { state: state.clone(), per_page: Some(100), ..Default::default() }).await?;
    for r in &list.items {
        // Do not overwrite automation snapshots with event-relevant changes: upsert is the
        // same table the poller uses, so a manual refresh simply advances the baseline.
        requests::upsert(&s.db, &p.id, r).await?;
    }
    projects::touch_synced(&s.db, &p.id).await?;
    requests::list(&s.db, Some(&p.id), state.as_deref()).await
}

#[tauri::command]
pub async fn list_review_requests(st: State<'_, AppState>, project_id: Option<String>, state: Option<String>) -> CmdResult<Vec<requests::StoredRequest>> {
    requests::list(&st.services.db, project_id.as_deref(), state.as_deref()).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestDetail {
    pub project: Project,
    pub request: ReviewRequest,
    pub diff: ParsedDiff,
    pub comments: Vec<ExistingComment>,
    pub current_user: Option<String>,
}

#[tauri::command]
pub async fn get_review_request_detail(st: State<'_, AppState>, project_id: String, number: u64) -> CmdResult<RequestDetail> {
    let s = &st.services;
    let p = projects::get(&s.db, &project_id).await?;
    let conn = p.connection_id.clone().ok_or_else(|| AppError::Invalid("local projects have no pull requests".into()))?;
    let h = hosting::for_connection(&s.db, &s.vault, &conn).await?;
    let repo = p.repo_ref();
    let request = h.get_review_request(&repo, number).await?;
    let (diff, comments, user) = tokio::join!(h.get_diff(&repo, &request), h.get_existing_comments(&repo, number), h.current_user());
    Ok(RequestDetail { project: p, request, diff: diff?, comments: comments.unwrap_or_default(), current_user: user.ok() })
}

#[tauri::command]
pub async fn local_repo_info(path: String) -> CmdResult<localrepo::RepoInfo> {
    tokio::task::spawn_blocking(move || localrepo::info(&path)).await.map_err(|e| AppError::Other(e.to_string()))?
}

#[tauri::command]
pub async fn local_diff(path: String, mode: LocalDiffMode) -> CmdResult<ParsedDiff> {
    tokio::task::spawn_blocking(move || localrepo::diff(&path, &mode, 0).map(|d| d.diff)).await.map_err(|e| AppError::Other(e.to_string()))?
}

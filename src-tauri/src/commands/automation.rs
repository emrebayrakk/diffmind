use super::CmdResult;
use crate::state::AppState;
use diffmind_core::automation::scheduler::{self, next_poll_due, PollReport};
use diffmind_core::database::{self, connections, jobs, projects, providers};
use diffmind_core::events::names;
use diffmind_core::i18n;
use diffmind_core::models::*;
use diffmind_core::AppError;
use serde::Serialize;
use serde_json::json;
use tauri::State;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectAutomation {
    pub project: Project,
    pub enabled: bool,
    pub paused: bool,
    pub poll_interval_minutes: u32,
    pub publish_mode: PublishMode,
    pub provider_name: Option<String>,
    pub model: Option<String>,
    pub last_polled_at: Option<String>,
    pub last_success_at: Option<String>,
    pub next_poll_at: Option<String>,
    pub last_error: Option<String>,
    pub counts: jobs::JobCounts,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationOverview {
    pub paused: bool,
    pub counts: jobs::JobCounts,
    pub active_projects: usize,
    pub automated_projects: usize,
    pub projects: Vec<ProjectAutomation>,
    pub connections: Vec<Connection>,
    pub providers: Vec<AiProviderConfig>,
    pub last_sync_at: Option<String>,
    pub next_sync_at: Option<String>,
}

#[tauri::command]
pub async fn get_automation_overview(st: State<'_, AppState>) -> CmdResult<AutomationOverview> {
    let s = &st.services;
    let app = database::settings::get(&s.db).await?;
    let provs = providers::list(&s.db, &s.vault).await?;
    let mut out = vec![];
    for p in projects::list(&s.db).await?.into_iter().filter(|p| p.platform != Platform::Local) {
        let st = projects::get_settings(&s.db, &p.id).await?;
        let cp = projects::get_checkpoint(&s.db, &p.id).await?;
        let pid = st.review.provider_id.clone();
        let prov = pid.and_then(|id| provs.iter().find(|x| x.id == id)).or_else(|| provs.iter().find(|x| x.is_default));
        let next = if st.automation.enabled && !st.automation.paused && !app.automation_paused {
            next_poll_due(cp.last_polled_at.as_deref(), st.automation.poll_interval_minutes).map(|d| d.to_rfc3339()).or_else(|| Some(diffmind_core::util::now()))
        } else {
            None
        };
        out.push(ProjectAutomation {
            enabled: st.automation.enabled,
            paused: st.automation.paused,
            poll_interval_minutes: st.automation.poll_interval_minutes,
            publish_mode: st.publishing.mode,
            provider_name: prov.map(|x| x.name.clone()),
            model: st.review.model.clone().or(prov.and_then(|x| x.model.clone())),
            last_polled_at: cp.last_polled_at,
            last_success_at: cp.last_success_at,
            next_poll_at: next,
            last_error: cp.last_error.map(|e| i18n::localize_current(&e)),
            counts: jobs::counts(&s.db, Some(&p.id)).await?,
            project: p,
        });
    }
    let last_sync_at = out.iter().filter_map(|p| p.last_success_at.clone()).max();
    let next_sync_at = out.iter().filter_map(|p| p.next_poll_at.clone()).min();
    Ok(AutomationOverview {
        paused: app.automation_paused,
        counts: jobs::counts(&s.db, None).await?,
        active_projects: out.len(),
        automated_projects: out.iter().filter(|p| p.enabled).count(),
        projects: out,
        connections: connections::list(&s.db, &s.vault).await?,
        providers: provs,
        last_sync_at,
        next_sync_at,
    })
}

#[tauri::command]
pub async fn list_jobs(st: State<'_, AppState>, filter: Option<jobs::JobFilter>) -> CmdResult<Vec<AutomationJob>> {
    let mut list = jobs::list(&st.services.db, &filter.unwrap_or_default()).await?;
    list.iter_mut().for_each(i18n::localize_job);
    Ok(list)
}

#[tauri::command]
pub async fn get_job(st: State<'_, AppState>, id: String) -> CmdResult<AutomationJob> {
    let mut j = jobs::get(&st.services.db, &id).await?;
    i18n::localize_job(&mut j);
    Ok(j)
}

#[tauri::command]
pub async fn cancel_job(st: State<'_, AppState>, id: String) -> CmdResult<()> {
    let s = &st.services;
    let j = jobs::get(&s.db, &id).await?;
    if j.status.is_terminal() {
        return Err(AppError::Invalid("job already finished".into()));
    }
    if !s.cancel(&id).await {
        // Not running (pending / awaiting approval) → cancel directly.
        jobs::set_status(&s.db, &id, JobStatus::Cancelled, Some("cancelled by user")).await?;
    }
    s.emit(names::JOB_UPDATED, json!({ "jobId": id, "status": "cancelled" }));
    Ok(())
}

#[tauri::command]
pub async fn retry_job(st: State<'_, AppState>, id: String) -> CmdResult<Option<AutomationJob>> {
    let j = jobs::retry(&st.services.db, &id).await?;
    st.services.wake.notify_one();
    Ok(j)
}

#[tauri::command]
pub async fn retry_failed_jobs(st: State<'_, AppState>, project_id: Option<String>) -> CmdResult<usize> {
    let failed = jobs::list(&st.services.db, &jobs::JobFilter { project_id, status: Some("failed".into()), ..Default::default() }).await?;
    let mut n = 0;
    for j in failed {
        if jobs::retry(&st.services.db, &j.id).await?.is_some() {
            n += 1;
        }
    }
    st.services.wake.notify_one();
    Ok(n)
}

#[tauri::command]
pub async fn set_job_priority(st: State<'_, AppState>, id: String, priority: i64) -> CmdResult<()> {
    jobs::set_priority(&st.services.db, &id, priority.clamp(-100, 100)).await
}

#[tauri::command]
pub async fn set_automation_paused(st: State<'_, AppState>, paused: bool) -> CmdResult<()> {
    let s = &st.services;
    let mut a = database::settings::get(&s.db).await?;
    a.automation_paused = paused;
    database::settings::put(&s.db, &a).await?;
    database::audit(&s.db, None, if paused { "automation.paused" } else { "automation.resumed" }, json!({})).await?;
    s.emit(names::AUTOMATION_STATUS, json!({ "paused": paused }));
    s.wake.notify_one();
    Ok(())
}

#[tauri::command]
pub async fn set_project_paused(st: State<'_, AppState>, project_id: String, paused: bool) -> CmdResult<()> {
    let s = &st.services;
    let mut ps = projects::get_settings(&s.db, &project_id).await?;
    ps.automation.paused = paused;
    projects::put_settings(&s.db, &project_id, &ps).await?;
    s.wake.notify_one();
    Ok(())
}

#[tauri::command]
pub async fn poll_project_now(st: State<'_, AppState>, project_id: String) -> CmdResult<PollReport> {
    let p = projects::get(&st.services.db, &project_id).await?;
    let mut r = scheduler::poll_project(&st.services, &p).await?;
    r.skipped = r.skipped.iter().map(|s| i18n::localize_current(s)).collect();
    Ok(r)
}

#[tauri::command]
pub async fn queue_review(st: State<'_, AppState>, project_id: String, number: u64, force: bool) -> CmdResult<Option<AutomationJob>> {
    scheduler::enqueue_manual(&st.services, &project_id, number, force).await
}

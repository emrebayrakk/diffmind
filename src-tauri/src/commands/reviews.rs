use super::CmdResult;
use crate::state::AppState;
use diffmind_core::automation::config::{resolve, ReviewOverrides};
use diffmind_core::automation::runner;
use diffmind_core::database::{executions, projects};
use diffmind_core::events::names;
use diffmind_core::hosting;
use diffmind_core::i18n;
use diffmind_core::localrepo::LocalDiffMode;
use diffmind_core::models::*;
use diffmind_core::publishing::{self, PublishOptions, PublishSummary};
use diffmind_core::AppError;
use serde::Serialize;
use serde_json::json;
use tauri::State;

/// Start a manual review in the background; returns a run id usable with `cancel_review`.
/// Progress arrives via `review://progress` and `review://completed` events.
#[tauri::command]
pub async fn start_review(st: State<'_, AppState>, project_id: String, number: u64, overrides: Option<ReviewOverrides>) -> CmdResult<String> {
    let s = st.services.clone();
    let run_id = diffmind_core::util::new_id();
    let token = s.register(&run_id).await;
    let ov = overrides.unwrap_or_default();
    let rid = run_id.clone();
    tauri::async_runtime::spawn(async move {
        let res = runner::review_remote(&s, &project_id, number, &ov, token).await;
        s.unregister(&rid).await;
        match res {
            Ok(exec) => s.emit(names::REVIEW_COMPLETED, json!({ "runId": rid, "executionId": exec, "status": "completed" })),
            Err(e) => s.emit(names::REVIEW_COMPLETED, json!({ "runId": rid, "status": "failed", "error": e })),
        }
    });
    Ok(run_id)
}

#[tauri::command]
pub async fn start_local_review(st: State<'_, AppState>, project_id: String, mode: LocalDiffMode, overrides: Option<ReviewOverrides>) -> CmdResult<String> {
    let s = st.services.clone();
    let run_id = diffmind_core::util::new_id();
    let token = s.register(&run_id).await;
    let ov = overrides.unwrap_or_default();
    let rid = run_id.clone();
    tauri::async_runtime::spawn(async move {
        let res = runner::review_local(&s, &project_id, &mode, &ov, token).await;
        s.unregister(&rid).await;
        match res {
            Ok(exec) => s.emit(names::REVIEW_COMPLETED, json!({ "runId": rid, "executionId": exec, "status": "completed" })),
            Err(e) => s.emit(names::REVIEW_COMPLETED, json!({ "runId": rid, "status": "failed", "error": e })),
        }
    });
    Ok(run_id)
}

#[tauri::command]
pub async fn cancel_review(st: State<'_, AppState>, run_id: String) -> CmdResult<bool> {
    Ok(st.services.cancel(&run_id).await)
}

#[tauri::command]
pub async fn list_executions(st: State<'_, AppState>, filter: Option<executions::ExecutionFilter>) -> CmdResult<Vec<ReviewExecution>> {
    let mut list = executions::list(&st.services.db, &filter.unwrap_or_default()).await?;
    list.iter_mut().for_each(i18n::localize_execution);
    Ok(list)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionDetail {
    pub execution: ReviewExecution,
    pub findings: Vec<Finding>,
    pub diff: Option<ParsedDiff>,
    pub published: Vec<executions::PublishedComment>,
    pub project: Option<Project>,
}

#[tauri::command]
pub async fn get_execution(st: State<'_, AppState>, id: String) -> CmdResult<ExecutionDetail> {
    let db = &st.services.db;
    let mut execution = executions::get(db, &id).await?;
    i18n::localize_execution(&mut execution);
    let project = match &execution.project_id {
        Some(p) => projects::get(db, p).await.ok(),
        None => None,
    };
    Ok(ExecutionDetail {
        findings: executions::findings(db, &id).await?.into_iter().map(|mut f| {
            i18n::localize_finding(&mut f);
            f
        }).collect(),
        diff: executions::diff_cache(db, &id).await?,
        published: executions::published_for_execution(db, &id).await?.into_iter().map(|mut c| {
            c.error = c.error.map(|e| i18n::localize_current(&e));
            c
        }).collect(),
        project,
        execution,
    })
}

#[tauri::command]
pub async fn update_finding(st: State<'_, AppState>, id: String, patch: FindingPatch) -> CmdResult<Finding> {
    let mut f = executions::update_finding(&st.services.db, &id, &patch).await?;
    i18n::localize_finding(&mut f);
    Ok(f)
}

/// User-approved publishing of selected findings (and optionally the summary).
#[tauri::command]
pub async fn publish_findings(st: State<'_, AppState>, execution_id: String, finding_ids: Vec<String>, include_summary: bool) -> CmdResult<PublishSummary> {
    let s = &st.services;
    let exec = executions::get(&s.db, &execution_id).await?;
    let project_id = exec.project_id.clone().ok_or_else(|| AppError::Invalid("review has no project".into()))?;
    let project = projects::get(&s.db, &project_id).await?;
    let conn = project.connection_id.clone().ok_or_else(|| AppError::Invalid("local reviews cannot be published".into()))?;
    let h = hosting::for_connection(&s.db, &s.vault, &conn).await?;
    let cfg = resolve(s, &project_id, None, &[], &ReviewOverrides { profile_id: exec.profile_id.clone(), ..Default::default() }).await.ok();
    let template = cfg.as_ref().and_then(|c| c.comment_format.clone());
    let lang = match &cfg {
        Some(c) => c.lang,
        None => diffmind_core::i18n::Lang::parse(&diffmind_core::database::settings::get(&s.db).await?.language),
    };
    let mut sum = publishing::publish(&s.db, &h, &project, &execution_id, PublishOptions { finding_ids, include_summary, automatic: false, comment_template: template, lang }).await?;
    for r in sum.results.iter_mut() {
        r.error = r.error.take().map(|e| i18n::localize_current(&e));
    }
    // Close out the automation job if every remaining finding is decided.
    if let Some(job_id) = &exec.job_id {
        let open = executions::findings(&s.db, &execution_id).await?.iter().any(|f| f.status == FindingStatus::Open || f.status == FindingStatus::Approved);
        if !open {
            diffmind_core::database::jobs::set_status(&s.db, job_id, JobStatus::Completed, None).await?;
            s.emit(names::JOB_UPDATED, json!({ "jobId": job_id, "status": "completed" }));
        }
    }
    Ok(sum)
}

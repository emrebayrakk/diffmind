//! Review pipeline shared by manual reviews and automation jobs.

use super::config::{resolve, ResolvedConfig, ReviewOverrides};
use super::rules;
use super::Services;
use crate::database::{self, executions, jobs, projects};
use crate::diff::filter::{FileFilter, FilterDecision};
use crate::events::names;
use crate::hosting::{self, SharedHosting};
use crate::localrepo::{self, LocalDiffMode};
use crate::models::*;
use crate::prompt::{ProjectReviewSettings, PromptContext};
use crate::publishing::{self, auto_decision, AutoDecision, PublishOptions};
use crate::review::engine::{run_review, ReviewInput, ReviewOutcome};
use crate::{AppError, Result};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

const MAX_CONTEXT_FILES: usize = 60;
const MAX_CONTENT_BYTES: usize = 400_000;

pub struct Prepared {
    pub project: Project,
    pub hosting: Option<SharedHosting>,
    pub request: Option<ReviewRequest>,
    pub diff: ParsedDiff,
    pub cfg: ResolvedConfig,
    pub contents: HashMap<String, String>,
    pub ctx: PromptContext,
}

fn project_settings_for_prompt(cfg: &ResolvedConfig) -> ProjectReviewSettings {
    ProjectReviewSettings {
        min_severity: Some(cfg.min_severity),
        min_confidence: Some(cfg.min_confidence),
        categories: cfg.categories.clone(),
        intensity: serde_json::to_value(cfg.intensity).ok().and_then(|v| v.as_str().map(String::from)),
    }
}

/// Fetch request, diff and head-file context for a remote PR/MR.
pub async fn prepare_remote(s: &Services, project: &Project, number: u64, ov: &ReviewOverrides) -> Result<Prepared> {
    let conn = project.connection_id.clone().ok_or_else(|| AppError::Invalid("project has no hosting connection".into()))?;
    let hosting = hosting::for_connection(&s.db, &s.vault, &conn).await?;
    let repo = project.repo_ref();
    let request = hosting.get_review_request(&repo, number).await?;
    database::requests::upsert(&s.db, &project.id, &request).await?;
    let diff = hosting.get_diff(&repo, &request).await?;
    let paths: Vec<String> = diff.files.iter().map(|f| f.path().to_string()).collect();
    let cfg = resolve(s, &project.id, Some(&request), &paths, ov).await?;

    let mut contents = HashMap::new();
    if cfg.scope != ContextScope::DiffOnly {
        let filter = FileFilter::new(&cfg.include, &cfg.exclude);
        let wanted: Vec<String> = diff
            .files
            .iter()
            .filter(|f| f.status != FileStatus::Deleted && filter.decide(f) == FilterDecision::Include)
            .map(|f| f.path().to_string())
            .take(MAX_CONTEXT_FILES)
            .collect();
        let fetches: Vec<_> = wanted
            .into_iter()
            .map(|p| {
                let h = hosting.clone();
                let repo = repo.clone();
                let sha = request.head_sha.clone();
                async move {
                    let r = h.get_file_content(&repo, &p, &sha).await;
                    (p, r)
                }
            })
            .collect();
        // Bounded concurrency to respect rate limits.
        use futures::StreamExt;
        let results: Vec<_> = futures::stream::iter(fetches).buffer_unordered(4).collect().await;
        for (p, r) in results {
            if let Ok(Some(c)) = r {
                if c.len() <= MAX_CONTENT_BYTES {
                    contents.insert(p, c);
                }
            }
        }
    }
    let ctx = PromptContext {
        project_name: project.name.clone(),
        project_description: project.description.clone().unwrap_or_default(),
        platform: Some(project.platform),
        request_title: request.title.clone(),
        request_description: request.description.clone().unwrap_or_default(),
        source_branch: request.source_branch.clone(),
        target_branch: request.target_branch.clone(),
        changed_files: paths,
        languages: project.languages.clone(),
        profile_name: cfg.profile.as_ref().map(|p| p.name.clone()).unwrap_or_else(|| "Default".into()),
        review_focus: cfg.categories.clone(),
        commit_messages: vec![],
    };
    Ok(Prepared { project: project.clone(), hosting: Some(hosting), request: Some(request), diff, cfg, contents, ctx })
}

pub async fn prepare_local(s: &Services, project: &Project, mode: &LocalDiffMode, ov: &ReviewOverrides) -> Result<(Prepared, localrepo::LocalDiff)> {
    let path = project.local_path.clone().ok_or_else(|| AppError::Invalid("project is not a local repository".into()))?;
    let mode2 = mode.clone();
    let ld = tokio::task::spawn_blocking(move || localrepo::diff(&path, &mode2, MAX_CONTENT_BYTES)).await.map_err(|e| AppError::Other(e.to_string()))??;
    let paths: Vec<String> = ld.diff.files.iter().map(|f| f.path().to_string()).collect();
    let cfg = resolve(s, &project.id, None, &paths, ov).await?;
    let ctx = PromptContext {
        project_name: project.name.clone(),
        platform: Some(Platform::Local),
        request_title: format!("Local changes: {} → {}", ld.base_label, ld.head_label),
        source_branch: ld.head_label.clone(),
        target_branch: ld.base_label.clone(),
        changed_files: paths,
        languages: project.languages.clone(),
        profile_name: cfg.profile.as_ref().map(|p| p.name.clone()).unwrap_or_else(|| "Default".into()),
        review_focus: cfg.categories.clone(),
        commit_messages: ld.commit_messages.clone(),
        ..Default::default()
    };
    Ok((Prepared { project: project.clone(), hosting: None, request: None, diff: ld.diff.clone(), cfg, contents: ld.contents.clone(), ctx }, ld))
}

/// Run the AI review for a prepared request and persist the execution. Returns execution id.
pub async fn execute(s: &Services, p: &Prepared, job_id: Option<&str>, source: &str, head_sha: Option<String>, base_sha: Option<String>, start_sha: Option<String>, cancel: CancellationToken) -> Result<(String, ReviewOutcome)> {
    let agents = p.cfg.build_agents(s).await?;
    let app = database::settings::get(&s.db).await?;
    let exec_id = executions::create(
        &s.db,
        &executions::NewExecution {
            job_id: job_id.map(String::from),
            project_id: Some(p.project.id.clone()),
            request_number: p.request.as_ref().map(|r| r.number),
            request_title: p.request.as_ref().map(|r| r.title.clone()).or(Some(p.ctx.request_title.clone())),
            source: source.into(),
            provider_ids: p.cfg.providers.iter().map(|(c, _)| c.id.clone()).collect(),
            models: p.cfg.providers.iter().map(|(c, m)| format!("{} · {}", c.name, m.clone().unwrap_or_else(|| "default".into()))).collect(),
            prompt_id: p.cfg.prompt.as_ref().map(|x| x.id.clone()),
            prompt_version: p.cfg.prompt.as_ref().map(|x| x.version),
            profile_id: p.cfg.profile.as_ref().map(|x| x.id.clone()),
            head_sha: head_sha.clone(),
            base_sha,
            start_sha,
        },
    )
    .await?;
    if let Some(j) = job_id {
        jobs::set_execution(&s.db, j, &exec_id).await?;
    }
    s.emit(names::REVIEW_PROGRESS, json!({ "executionId": exec_id, "jobId": job_id, "message": "Review started" }));
    let sink = s.sink.clone();
    let eid = exec_id.clone();
    let jid = job_id.map(String::from);
    let db = s.db.clone();
    let progress: crate::review::engine::Progress = Arc::new(move |m: String| {
        sink.emit(names::REVIEW_PROGRESS, json!({ "executionId": eid, "jobId": jid, "message": m }));
        if let Some(j) = jid.clone() {
            let db = db.clone();
            let m = m.clone();
            tokio::spawn(async move {
                let _ = jobs::log(&db, &j, "info", &m).await;
            });
        }
    });
    let input = ReviewInput {
        diff: p.diff.clone(),
        contents: p.contents.clone(),
        ctx: p.ctx.clone(),
        settings: project_settings_for_prompt(&p.cfg),
        profile_instructions: p.cfg.profile.as_ref().and_then(|x| x.instructions.clone()),
        custom_prompt: p.cfg.prompt.as_ref().map(|x| x.content.clone()),
        include_patterns: p.cfg.include.clone(),
        exclude_patterns: p.cfg.exclude.clone(),
        scope: p.cfg.scope,
        intensity: p.cfg.intensity,
        min_severity: p.cfg.min_severity,
        min_confidence: p.cfg.min_confidence,
        categories: p.cfg.categories.clone(),
        max_chunks: app.max_chunks_per_review.max(1) as usize,
        lang: p.cfg.lang,
    };
    let outcome = match run_review(input, agents, &exec_id, cancel, progress).await {
        Ok(o) => o,
        Err(e) => {
            let msg = if matches!(e, AppError::Cancelled) { "cancelled".to_string() } else { e.to_string() };
            executions::fail(&s.db, &exec_id, &msg).await?;
            if matches!(e, AppError::Cancelled) {
                executions::set_execution_status(&s.db, &exec_id, "cancelled").await?;
            }
            s.emit(names::REVIEW_COMPLETED, json!({ "executionId": exec_id, "status": "failed", "error": msg }));
            return Err(e);
        }
    };
    let mut findings = outcome.findings.clone();
    // Compare with earlier executions of the same request (new-commit re-reviews).
    if let Some(r) = &p.request {
        let prev = executions::previous_fingerprints(&s.db, &p.project.id, r.number, &exec_id).await?;
        for f in findings.iter_mut() {
            if prev.iter().any(|(fp, _)| fp == &f.fingerprint) {
                f.carried_over = true;
            }
        }
    }
    let status = if outcome.partial { "partially_completed" } else { "completed" };
    executions::finish(
        &s.db,
        &exec_id,
        &executions::ExecutionResult {
            status: status.into(),
            summary: Some(outcome.summary.clone()),
            overall_risk: Some(outcome.overall_risk.clone()),
            files: outcome.files.clone(),
            limitations: outcome.limitations.clone(),
            general_recommendations: outcome.general_recommendations.clone(),
            test_suggestions: outcome.test_suggestions.clone(),
            agent_reports: outcome.agent_reports.clone(),
            error: None,
            diff_cache: app.cache_source_code.then(|| p.diff.clone()),
        },
        &findings,
    )
    .await?;
    database::audit(&s.db, Some(&p.project.id), "review.completed", json!({ "execution": exec_id, "findings": findings.len(), "partial": outcome.partial, "source": source })).await?;
    s.emit(names::REVIEW_COMPLETED, json!({ "executionId": exec_id, "status": status, "findings": findings.len() }));
    Ok((exec_id, ReviewOutcome { findings, ..outcome }))
}

/// Manual review of a remote PR/MR.
pub async fn review_remote(s: &Services, project_id: &str, number: u64, ov: &ReviewOverrides, cancel: CancellationToken) -> Result<String> {
    let project = projects::get(&s.db, project_id).await?;
    let p = prepare_remote(s, &project, number, ov).await?;
    let r = p.request.clone().unwrap();
    let (id, _) = execute(s, &p, None, "manual", Some(r.head_sha.clone()), r.base_sha.clone(), r.start_sha.clone(), cancel).await?;
    Ok(id)
}

/// Manual review of a local repository diff.
pub async fn review_local(s: &Services, project_id: &str, mode: &LocalDiffMode, ov: &ReviewOverrides, cancel: CancellationToken) -> Result<String> {
    let project = projects::get(&s.db, project_id).await?;
    let (p, ld) = prepare_local(s, &project, mode, ov).await?;
    let (id, _) = execute(s, &p, None, "local", ld.head_sha.clone(), ld.base_sha.clone(), None, cancel).await?;
    Ok(id)
}

async fn stage(s: &Services, job: &AutomationJob, st: JobStatus, msg: &str) -> Result<()> {
    jobs::set_status(&s.db, &job.id, st, None).await?;
    jobs::log(&s.db, &job.id, "info", msg).await?;
    s.emit(names::JOB_UPDATED, json!({ "jobId": job.id, "status": st, "message": msg }));
    Ok(())
}

/// Execute one claimed automation job end-to-end.
pub async fn process_job(s: &Services, job: &AutomationJob, cancel: CancellationToken) -> Result<JobStatus> {
    let project = projects::get(&s.db, &job.project_id).await?;
    stage(s, job, JobStatus::Fetching, &format!("Fetching #{} from {}", job.request_number, project.platform.as_str())).await?;
    let p = prepare_remote(s, &project, job.request_number, &ReviewOverrides { profile_id: job.profile_id.clone(), ..Default::default() }).await?;
    let req = p.request.clone().unwrap();
    if req.head_sha != job.head_sha {
        // A newer commit arrived; the poller enqueues a job for it. This one is obsolete.
        jobs::set_status(&s.db, &job.id, JobStatus::Skipped, Some("superseded by a newer commit")).await?;
        return Ok(JobStatus::Skipped);
    }
    let changed = p.diff.total_additions() as u64 + p.diff.total_deletions() as u64;
    if let Some(reason) = rules::evaluate(&p.cfg.settings.automation, &req, Some(changed)) {
        jobs::set_status(&s.db, &job.id, JobStatus::Skipped, Some(&reason)).await?;
        jobs::log(&s.db, &job.id, "info", &format!("Skipped: {reason}")).await?;
        return Ok(JobStatus::Skipped);
    }
    stage(s, job, JobStatus::Preparing, &format!("Prepared {} files, {} changed lines", p.diff.files.len(), changed)).await?;
    stage(s, job, JobStatus::Analyzing, "Running AI review").await?;
    let (exec_id, outcome) = execute(s, &p, Some(&job.id), "automation", Some(req.head_sha.clone()), req.base_sha.clone(), req.start_sha.clone(), cancel).await?;
    stage(s, job, JobStatus::Validating, &format!("{} validated findings", outcome.findings.len())).await?;

    let policy = &p.cfg.settings.publishing;
    let findings = executions::findings(&s.db, &exec_id).await?;
    let mut auto_ids = vec![];
    let mut needs_approval = 0;
    for f in &findings {
        match auto_decision(policy, f) {
            AutoDecision::Publish => auto_ids.push(f.id.clone()),
            AutoDecision::RequireApproval(_) => needs_approval += 1,
            AutoDecision::Skip(_) => {}
        }
    }
    if !auto_ids.is_empty() {
        stage(s, job, JobStatus::Publishing, &format!("Auto-publishing {} findings", auto_ids.len())).await?;
        let hosting = p.hosting.clone().unwrap();
        match publishing::publish(&s.db, &hosting, &project, &exec_id, PublishOptions { finding_ids: auto_ids, include_summary: policy.publish_summary, automatic: true, comment_template: p.cfg.comment_format.clone(), lang: p.cfg.lang }).await {
            Ok(sum) => jobs::log(&s.db, &job.id, "info", &format!("Published {} comments ({} failed, {} duplicates skipped)", sum.published, sum.failed, sum.skipped_duplicates)).await?,
            Err(e) => {
                jobs::log(&s.db, &job.id, "error", &format!("Publishing failed: {e}")).await?;
                needs_approval += 1;
            }
        }
    }
    let final_status = if needs_approval > 0 {
        JobStatus::AwaitingApproval
    } else if outcome.partial {
        JobStatus::PartiallyCompleted
    } else {
        JobStatus::Completed
    };
    jobs::set_status(&s.db, &job.id, final_status, None).await?;
    s.emit(names::JOB_UPDATED, json!({ "jobId": job.id, "status": final_status, "executionId": exec_id }));
    Ok(final_status)
}

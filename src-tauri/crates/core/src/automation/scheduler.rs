//! Background loops: per-project polling and the durable job worker pool.
//! Runs only while the DiffMind process runs (window may be hidden in the tray).

use super::config::{resolve, ReviewOverrides};
use super::rules::{detect_events, evaluate};
use super::runner::process_job;
use super::Services;
use crate::database::{self, jobs, projects, requests};
use crate::events::names;
use crate::hosting;
use crate::models::*;
use crate::util::now;
use crate::{AppError, Result};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::json;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const POLL_TICK: Duration = Duration::from_secs(15);
const WORKER_TICK: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PollReport {
    pub project_id: String,
    pub requests_seen: usize,
    pub events: usize,
    pub jobs_created: usize,
    pub not_modified: bool,
    pub skipped: Vec<String>,
}

pub fn next_poll_due(last: Option<&str>, interval_minutes: u32) -> Option<DateTime<Utc>> {
    let last = last.and_then(|l| DateTime::parse_from_rfc3339(l).ok())?.with_timezone(&Utc);
    Some(last + chrono::Duration::minutes(interval_minutes.max(1) as i64))
}

fn priority_for(t: TriggerType) -> i64 {
    match t {
        TriggerType::Manual => 10,
        TriggerType::ReadyForReview | TriggerType::Opened | TriggerType::Reopened => 5,
        TriggerType::LabelAdded => 4,
        TriggerType::NewCommits | TriggerType::TargetBranchChanged => 3,
    }
}

/// Poll one project: synchronize open requests, detect events, enqueue jobs.
pub async fn poll_project(s: &Services, project: &Project) -> Result<PollReport> {
    let mut report = PollReport { project_id: project.id.clone(), ..Default::default() };
    let conn = project.connection_id.clone().ok_or_else(|| AppError::Invalid("local projects are not polled".into()))?;
    let settings = projects::get_settings(&s.db, &project.id).await?;
    let rules = &settings.automation;
    let mut cp = projects::get_checkpoint(&s.db, &project.id).await?;
    cp.last_polled_at = Some(now());
    let hosting = match hosting::for_connection(&s.db, &s.vault, &conn).await {
        Ok(h) => h,
        Err(e) => {
            cp.last_error = Some(e.to_string());
            projects::put_checkpoint(&s.db, &project.id, &cp).await?;
            return Err(e);
        }
    };
    let list = hosting
        .list_review_requests(&project.repo_ref(), &ReviewRequestQuery { state: Some("open".into()), per_page: Some(100), etag: cp.etag.clone(), ..Default::default() })
        .await;
    let list = match list {
        Ok(l) => l,
        Err(e) => {
            cp.last_error = Some(e.to_string());
            projects::put_checkpoint(&s.db, &project.id, &cp).await?;
            return Err(e);
        }
    };
    if list.not_modified {
        report.not_modified = true;
        cp.last_success_at = Some(now());
        cp.last_error = None;
        projects::put_checkpoint(&s.db, &project.id, &cp).await?;
        return Ok(report);
    }
    let first_sync = !cp.baseline_done;
    report.requests_seen = list.items.len();
    let open_numbers: Vec<u64> = list.items.iter().map(|r| r.number).collect();
    for req in &list.items {
        let (row_id, prev) = requests::upsert(&s.db, &project.id, req).await?;
        if !rules.enabled {
            continue;
        }
        let events = detect_events(prev.as_ref(), req, rules, first_sync);
        if events.is_empty() {
            continue;
        }
        report.events += events.len();
        if let Some(reason) = evaluate(rules, req, None) {
            report.skipped.push(format!("#{}: {reason}", req.number));
            continue;
        }
        let trigger = events[0];
        if trigger == TriggerType::NewCommits && !rules.auto_rereview {
            report.skipped.push(format!("#{}: automatic re-review disabled", req.number));
            continue;
        }
        let cfg = match resolve(s, &project.id, Some(req), &[], &ReviewOverrides::default()).await {
            Ok(c) => c,
            Err(e) => {
                report.skipped.push(format!("#{}: {e}", req.number));
                continue;
            }
        };
        let fingerprint = cfg.fingerprint(project.platform, Some(&conn), &project.id, req.number, &req.head_sha);
        let created = jobs::enqueue(
            &s.db,
            &jobs::NewJob {
                project_id: project.id.clone(),
                platform: project.platform,
                request_id: row_id,
                request_number: req.number,
                head_sha: req.head_sha.clone(),
                base_sha: req.base_sha.clone(),
                trigger: trigger.as_str().into(),
                profile_id: cfg.profile.as_ref().map(|p| p.id.clone()),
                provider_id: cfg.providers.first().map(|(p, _)| p.id.clone()),
                model: cfg.providers.first().and_then(|(_, m)| m.clone()),
                prompt_version: cfg.prompt_version_label(),
                fingerprint,
                priority: priority_for(trigger),
            },
        )
        .await?;
        if let Some(j) = created {
            report.jobs_created += 1;
            jobs::log(&s.db, &j.id, "info", &format!("Queued by trigger '{}' for head {}", trigger.as_str(), &req.head_sha[..req.head_sha.len().min(10)])).await?;
            s.emit(names::JOB_UPDATED, json!({ "jobId": j.id, "status": "pending" }));
        }
    }
    requests::mark_missing_closed(&s.db, &project.id, &open_numbers).await?;
    cp.etag = list.etag;
    cp.baseline_done = true;
    cp.last_success_at = Some(now());
    cp.last_error = None;
    projects::put_checkpoint(&s.db, &project.id, &cp).await?;
    projects::touch_synced(&s.db, &project.id).await?;
    if report.jobs_created > 0 {
        s.wake.notify_one();
    }
    s.emit(names::SYNC_COMPLETED, serde_json::to_value(&report).unwrap_or_default());
    Ok(report)
}

/// Manually queue a review for a request (bypasses trigger checks, still deduplicated unless forced).
pub async fn enqueue_manual(s: &Services, project_id: &str, number: u64, force: bool) -> Result<Option<AutomationJob>> {
    let project = projects::get(&s.db, project_id).await?;
    let conn = project.connection_id.clone().ok_or_else(|| AppError::Invalid("local projects cannot be queued".into()))?;
    let hosting = hosting::for_connection(&s.db, &s.vault, &conn).await?;
    let req = hosting.get_review_request(&project.repo_ref(), number).await?;
    let (row_id, _) = requests::upsert(&s.db, &project.id, &req).await?;
    let cfg = resolve(s, &project.id, Some(&req), &[], &ReviewOverrides::default()).await?;
    let mut fp = cfg.fingerprint(project.platform, Some(&conn), &project.id, number, &req.head_sha);
    if force {
        fp = format!("{fp}:force:{}", crate::util::new_id());
    }
    let job = jobs::enqueue(
        &s.db,
        &jobs::NewJob {
            project_id: project.id.clone(),
            platform: project.platform,
            request_id: row_id,
            request_number: number,
            head_sha: req.head_sha.clone(),
            base_sha: req.base_sha.clone(),
            trigger: TriggerType::Manual.as_str().into(),
            profile_id: cfg.profile.as_ref().map(|p| p.id.clone()),
            provider_id: cfg.providers.first().map(|(p, _)| p.id.clone()),
            model: cfg.providers.first().and_then(|(_, m)| m.clone()),
            prompt_version: cfg.prompt_version_label(),
            fingerprint: fp,
            priority: priority_for(TriggerType::Manual),
        },
    )
    .await?;
    s.wake.notify_one();
    Ok(job)
}

async fn poll_due_projects(s: &Services) {
    let app = match database::settings::get(&s.db).await {
        Ok(a) => a,
        Err(_) => return,
    };
    if app.automation_paused {
        return;
    }
    let Ok(all) = projects::list(&s.db).await else { return };
    for p in all.into_iter().filter(|p| p.platform != Platform::Local) {
        let Ok(settings) = projects::get_settings(&s.db, &p.id).await else { continue };
        if !settings.automation.enabled || settings.automation.paused {
            continue;
        }
        let cp = projects::get_checkpoint(&s.db, &p.id).await.unwrap_or_default();
        let due = next_poll_due(cp.last_polled_at.as_deref(), settings.automation.poll_interval_minutes).map(|d| d <= Utc::now()).unwrap_or(true);
        if !due {
            continue;
        }
        match poll_project(s, &p).await {
            Ok(r) => tracing::info!(project = %p.name, seen = r.requests_seen, jobs = r.jobs_created, "poll completed"),
            Err(e) => tracing::warn!(project = %p.name, "poll failed: {e}"),
        }
    }
}

async fn dispatch(s: &Services) {
    let Ok(app) = database::settings::get(&s.db).await else { return };
    if app.automation_paused {
        return;
    }
    let global_max = app.global_max_concurrent.max(1) as i64;
    let Ok(mut running) = jobs::running_count(&s.db, None).await else { return };
    if running >= global_max {
        return;
    }
    let Ok(pending) = jobs::pending(&s.db, 50).await else { return };
    for job in pending {
        if running >= global_max {
            break;
        }
        let Ok(settings) = projects::get_settings(&s.db, &job.project_id).await else { continue };
        if settings.automation.paused {
            continue;
        }
        let per_project = settings.review.max_concurrent_reviews.max(1) as i64;
        if jobs::running_count(&s.db, Some(&job.project_id)).await.unwrap_or(0) >= per_project {
            continue;
        }
        if !jobs::claim(&s.db, &job.id).await.unwrap_or(false) {
            continue;
        }
        running += 1;
        let s2 = s.clone();
        tokio::spawn(async move {
            let token = s2.register(&job.id).await;
            let res = process_job(&s2, &job, token.clone()).await;
            s2.unregister(&job.id).await;
            if let Err(e) = res {
                let (status, reason) = if matches!(e, AppError::Cancelled) { (JobStatus::Cancelled, "cancelled by user".to_string()) } else { (JobStatus::Failed, e.to_string()) };
                let _ = jobs::set_status(&s2.db, &job.id, status, Some(&crate::security::redact::redact(&reason))).await;
                let _ = jobs::log(&s2.db, &job.id, "error", &reason).await;
                s2.emit(names::JOB_UPDATED, json!({ "jobId": job.id, "status": status, "error": reason }));
            }
            s2.wake.notify_one();
        });
    }
}

pub struct SchedulerHandle {
    pub stop: CancellationToken,
}

/// Start background loops. Recovers jobs interrupted by a previous crash/exit first.
pub async fn start(s: Services) -> Result<SchedulerHandle> {
    let (requeued, held) = jobs::recover_after_restart(&s.db).await?;
    if requeued + held > 0 {
        tracing::info!(requeued, held, "recovered automation jobs after restart");
        database::audit(&s.db, None, "automation.recovered", json!({ "requeued": requeued, "heldForApproval": held })).await?;
    }
    let stop = CancellationToken::new();
    let (s1, st1) = (s.clone(), stop.clone());
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = st1.cancelled() => break,
                _ = tokio::time::sleep(POLL_TICK) => poll_due_projects(&s1).await,
            }
        }
    });
    let (s2, st2) = (s.clone(), stop.clone());
    tokio::spawn(async move {
        loop {
            dispatch(&s2).await;
            tokio::select! {
                _ = st2.cancelled() => break,
                _ = s2.wake.notified() => {},
                _ = tokio::time::sleep(WORKER_TICK) => {},
            }
        }
    });
    Ok(SchedulerHandle { stop })
}

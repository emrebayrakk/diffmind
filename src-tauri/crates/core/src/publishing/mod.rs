//! Publishing: policy evaluation, duplicate-comment prevention, stale-SHA protection (inside the
//! hosting adapters) and a per-comment audit trail. Never approves, requests changes or merges.

use crate::database::{self, executions, Db};
use crate::hosting::{format_finding_comment, SharedHosting};
use crate::models::*;
use crate::{AppError, Result};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq)]
pub enum AutoDecision {
    Publish,
    RequireApproval(String),
    Skip(String),
}

/// Decide what an automatic policy does with one finding.
pub fn auto_decision(policy: &PublishingPolicy, f: &Finding) -> AutoDecision {
    if policy.mode == PublishMode::Manual || !policy.auto_publish_acknowledged {
        return AutoDecision::RequireApproval("manual publishing policy".into());
    }
    if f.status != FindingStatus::Open && f.status != FindingStatus::Approved {
        return AutoDecision::Skip(format!("status is {}", f.status.as_str()));
    }
    if f.carried_over {
        return AutoDecision::Skip("already reported for an earlier commit".into());
    }
    if !f.actionable {
        return AutoDecision::Skip("not actionable".into());
    }
    let base = match policy.mode {
        PublishMode::Selective => match policy.action_for(f.severity) {
            SeverityAction::Publish => AutoDecision::Publish,
            SeverityAction::RequireApproval => AutoDecision::RequireApproval(format!("{} findings require approval", f.severity.as_str())),
            SeverityAction::DoNotPublish => AutoDecision::Skip(format!("{} findings are not published", f.severity.as_str())),
        },
        PublishMode::FullAuto => {
            if policy.allowed_severities.contains(&f.severity) {
                AutoDecision::Publish
            } else {
                AutoDecision::Skip(format!("severity {} not allowed for auto-publish", f.severity.as_str()))
            }
        }
        PublishMode::Manual => unreachable!(),
    };
    if base != AutoDecision::Publish {
        return base;
    }
    if f.confidence < policy.min_confidence {
        return AutoDecision::RequireApproval(format!("confidence {:.2} below {:.2}", f.confidence, policy.min_confidence));
    }
    if f.mapping.is_none() {
        return AutoDecision::RequireApproval("no valid inline diff position".into());
    }
    if !f.evidence_verified {
        return AutoDecision::RequireApproval("evidence could not be verified in the diff".into());
    }
    AutoDecision::Publish
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PublishSummary {
    pub published: usize,
    pub failed: usize,
    pub skipped_duplicates: usize,
    pub results: Vec<CommentPublishResult>,
}

pub struct PublishOptions {
    pub finding_ids: Vec<String>,
    pub include_summary: bool,
    pub automatic: bool,
    pub comment_template: Option<String>,
    /// Language of comment labels and the summary comment.
    pub lang: crate::i18n::Lang,
}

fn summary_body(exec: &ReviewExecution, findings: &[&Finding], posted: usize, lang: crate::i18n::Lang) -> String {
    let l = crate::i18n::labels(lang);
    let mut s = format!("### 🧠 {}\n\n", l.summary_title);
    // Nothing posted inline: say explicitly that the change was reviewed.
    if posted == 0 && exec.files.iter().any(|f| f.analyzed) {
        if findings.is_empty() {
            s.push_str(l.clean);
        } else {
            s.push_str(&l.clean_with_notes.replace("{n}", &findings.len().to_string()));
        }
        s.push_str("\n\n");
    }
    if let Some(sum) = &exec.summary {
        s.push_str(sum.trim());
        s.push_str("\n\n");
    }
    if let Some(r) = &exec.overall_risk {
        s.push_str(&format!("**{}:** {}  \n", l.overall_risk, crate::i18n::risk_label(lang, r)));
    }
    s.push_str(&format!("**{}:** {}\n", l.findings_in_review, findings.len()));
    let not_analyzed: Vec<&FileCoverage> = exec.files.iter().filter(|f| !f.analyzed && !f.reason.as_deref().unwrap_or("").starts_with("excluded")).collect();
    if !not_analyzed.is_empty() {
        s.push_str(&format!("\n⚠️ {}\n", l.partial_review.replace("{n}", &not_analyzed.len().to_string())));
    }
    s.push_str(&format!("\n<sub>{} {} · {}: {}</sub>", l.reviewed_commit, exec.head_sha.as_deref().map(|h| &h[..h.len().min(10)]).unwrap_or("?"), l.models, exec.models.join(", ")));
    s
}

/// Publish the selected findings of an execution to its PR/MR.
pub async fn publish(db: &Db, hosting: &SharedHosting, project: &Project, execution_id: &str, opts: PublishOptions) -> Result<PublishSummary> {
    let exec = executions::get(db, execution_id).await?;
    let number = exec.request_number.ok_or_else(|| AppError::Invalid("this review is not attached to a pull/merge request".into()))?;
    let head_sha = exec.head_sha.clone().ok_or_else(|| AppError::Invalid("review has no head SHA".into()))?;
    if exec.status == "running" {
        return Err(AppError::Invalid("review is still running".into()));
    }
    let all = executions::findings(db, execution_id).await?;
    let selected: Vec<&Finding> = all
        .iter()
        .filter(|f| opts.finding_ids.contains(&f.id))
        .filter(|f| !matches!(f.status, FindingStatus::Rejected | FindingStatus::Ignored | FindingStatus::Published))
        .collect();
    if selected.is_empty() && !opts.include_summary {
        return Err(AppError::Invalid("no publishable findings selected".into()));
    }
    let settings = database::projects::get_settings(db, &project.id).await?;
    let mut summary = PublishSummary::default();
    let mut inline = vec![];
    let mut general = vec![];
    let max = if opts.automatic { settings.publishing.max_comments as usize } else { usize::MAX };
    for f in selected {
        if opts.automatic && auto_decision(&settings.publishing, f) != AutoDecision::Publish {
            continue;
        }
        if inline.len() + general.len() >= max {
            break;
        }
        if executions::already_published(db, &project.id, number, &f.fingerprint).await? {
            summary.skipped_duplicates += 1;
            executions::set_finding_status(db, &f.id, FindingStatus::Published).await?;
            continue;
        }
        let body = format_finding_comment(f, opts.comment_template.as_deref(), opts.lang);
        match &f.mapping {
            Some(m) => inline.push(InlineComment { finding_id: Some(f.id.clone()), body, mapping: m.clone() }),
            None if !opts.automatic => general.push(GeneralComment { finding_id: Some(f.id.clone()), body }),
            None => {}
        }
    }
    let summary_key = format!("summary:{execution_id}");
    let include_summary = opts.include_summary && !executions::already_published(db, &project.id, number, &summary_key).await?;
    if inline.is_empty() && general.is_empty() && !include_summary {
        return Ok(summary);
    }
    let kept: Vec<&Finding> = all.iter().filter(|f| f.status != FindingStatus::Rejected && f.status != FindingStatus::Ignored).collect();
    let req = PublishReviewRequest {
        number,
        head_sha: head_sha.clone(),
        base_sha: exec.base_sha.clone(),
        start_sha: exec.start_sha.clone(),
        summary: include_summary.then(|| summary_body(&exec, &kept, inline.len() + general.len(), opts.lang)),
        inline,
        general,
    };
    let resp = hosting.publish_review(&project.repo_ref(), &req).await?;
    for r in &resp.results {
        let key = match (&r.finding_id, r.kind.as_str()) {
            (Some(fid), _) => all.iter().find(|f| &f.id == fid).map(|f| f.fingerprint.clone()).unwrap_or_else(|| fid.clone()),
            (None, "summary") => summary_key.clone(),
            (None, k) => format!("{k}:{execution_id}"),
        };
        executions::record_publish(db, execution_id, r.finding_id.as_deref(), &project.id, number, &head_sha, &r.kind, &key, r.remote_id.as_deref(), r.url.as_deref(), r.ok, r.error.as_deref(), opts.automatic).await?;
        if let Some(fid) = &r.finding_id {
            executions::set_finding_status(db, fid, if r.ok { FindingStatus::Published } else { FindingStatus::PublishFailed }).await?;
        }
        if r.ok {
            summary.published += 1;
        } else {
            summary.failed += 1;
        }
    }
    database::audit(db, Some(&project.id), if opts.automatic { "publish.auto" } else { "publish.manual" }, serde_json::json!({ "execution": execution_id, "request": number, "published": summary.published, "failed": summary.failed })).await?;
    summary.results = resp.results;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(sev: Severity, conf: f64, mapped: bool, verified: bool) -> Finding {
        Finding {
            id: "f".into(), execution_id: "e".into(), external_id: None, severity: sev, category: "bug".into(), title: "t".into(), description: "d".into(),
            file_path: "a".into(), side: DiffSide::New, start_line: Some(1), end_line: Some(1), evidence: "e".into(), evidence_verified: verified,
            impact: String::new(), recommendation: String::new(), confidence: conf, actionable: true, status: FindingStatus::Open,
            mapping: mapped.then(|| LineMapping { path: "a".into(), old_path: None, new_path: Some("a".into()), side: DiffSide::New, line: 1, start_line: None, old_line: None, new_line: Some(1), line_kind: LineKind::Add }),
            unmapped_reason: None, sources: vec![], comment_body: None, fingerprint: "fp".into(), carried_over: false, created_at: String::new(), updated_at: String::new(),
        }
    }

    #[test]
    fn manual_never_auto_publishes() {
        let p = PublishingPolicy::default();
        assert!(matches!(auto_decision(&p, &finding(Severity::Critical, 0.99, true, true)), AutoDecision::RequireApproval(_)));
    }

    #[test]
    fn selective_policy() {
        let p = PublishingPolicy { mode: PublishMode::Selective, auto_publish_acknowledged: true, ..Default::default() };
        assert_eq!(auto_decision(&p, &finding(Severity::Critical, 0.9, true, true)), AutoDecision::Publish);
        assert!(matches!(auto_decision(&p, &finding(Severity::Medium, 0.9, true, true)), AutoDecision::RequireApproval(_)));
        assert!(matches!(auto_decision(&p, &finding(Severity::Low, 0.9, true, true)), AutoDecision::Skip(_)));
        assert!(matches!(auto_decision(&p, &finding(Severity::High, 0.5, true, true)), AutoDecision::RequireApproval(_)));
        assert!(matches!(auto_decision(&p, &finding(Severity::High, 0.9, false, true)), AutoDecision::RequireApproval(_)));
        assert!(matches!(auto_decision(&p, &finding(Severity::High, 0.9, true, false)), AutoDecision::RequireApproval(_)));
    }

    #[test]
    fn full_auto_requires_acknowledgement() {
        let mut p = PublishingPolicy { mode: PublishMode::FullAuto, ..Default::default() };
        assert!(matches!(auto_decision(&p, &finding(Severity::Critical, 0.99, true, true)), AutoDecision::RequireApproval(_)));
        p.auto_publish_acknowledged = true;
        assert_eq!(auto_decision(&p, &finding(Severity::Critical, 0.99, true, true)), AutoDecision::Publish);
        let mut carried = finding(Severity::Critical, 0.99, true, true);
        carried.carried_over = true;
        assert!(matches!(auto_decision(&p, &carried), AutoDecision::Skip(_)));
    }
}

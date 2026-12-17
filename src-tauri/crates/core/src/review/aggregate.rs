//! Finding deduplication and multi-agent aggregation.
//!
//! Two findings are considered the same issue when they target the same file, nearby lines
//! (±3) on the same side, and have similar titles (Jaccard ≥ 0.35) or identical fingerprints.
//! Agreement between models is reported, but never treated as proof of correctness.

use crate::models::Finding;
use crate::util::jaccard;
use serde::Serialize;

fn same_issue(a: &Finding, b: &Finding) -> bool {
    if a.fingerprint == b.fingerprint {
        return true;
    }
    if a.file_path != b.file_path || a.side != b.side {
        return false;
    }
    let near = match (a.end_line, b.end_line) {
        (Some(x), Some(y)) => x.abs_diff(y) <= 3,
        (None, None) => true,
        _ => false,
    };
    near && (jaccard(&a.title, &b.title) >= 0.35 || (a.category == b.category && jaccard(&a.description, &b.description) >= 0.4))
}

/// Merge `b` into `a` (keeps the higher severity/confidence and unions the sources).
fn merge_into(a: &mut Finding, b: &Finding) {
    if b.severity > a.severity {
        a.severity = b.severity;
    }
    if b.confidence > a.confidence {
        a.confidence = b.confidence;
    }
    if a.mapping.is_none() && b.mapping.is_some() {
        a.mapping = b.mapping.clone();
        a.unmapped_reason = None;
        a.start_line = b.start_line;
        a.end_line = b.end_line;
    }
    a.evidence_verified |= b.evidence_verified;
    if b.description.len() > a.description.len() {
        a.description = b.description.clone();
    }
    for s in &b.sources {
        if !a.sources.iter().any(|x| x.provider_id == s.provider_id && x.model == s.model) {
            a.sources.push(s.clone());
        }
    }
}

/// Deduplicate a list of findings (within a run, across chunks, or across agents).
pub fn dedupe(findings: Vec<Finding>) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    for f in findings {
        if let Some(existing) = out.iter_mut().find(|e| same_issue(e, &f)) {
            merge_into(existing, &f);
        } else {
            out.push(f);
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AgreementSummary {
    pub total: usize,
    pub confirmed_by_multiple: usize,
    /// provider name → count of findings only that provider reported
    pub unique_by_provider: Vec<(String, usize)>,
    /// Findings where providers disagreed on severity.
    pub severity_disagreements: usize,
}

/// Aggregate per-agent finding lists into one consolidated list plus an agreement summary.
pub fn aggregate_agents(per_agent: Vec<Vec<Finding>>) -> (Vec<Finding>, AgreementSummary) {
    let mut severity_sets: Vec<(String, Vec<crate::models::Severity>)> = vec![];
    let all: Vec<Finding> = per_agent.into_iter().flatten().collect();
    // Track original severities for disagreement detection.
    let mut merged: Vec<Finding> = Vec::new();
    for f in all {
        if let Some(i) = merged.iter().position(|e| same_issue(e, &f)) {
            if let Some(entry) = severity_sets.iter_mut().find(|(id, _)| *id == merged[i].id) {
                entry.1.push(f.severity);
            }
            merge_into(&mut merged[i], &f);
        } else {
            severity_sets.push((f.id.clone(), vec![f.severity]));
            merged.push(f);
        }
    }
    let mut unique: std::collections::BTreeMap<String, usize> = Default::default();
    let mut confirmed = 0;
    for f in &merged {
        let providers: std::collections::BTreeSet<_> = f.sources.iter().map(|s| s.provider_id.clone()).collect();
        if providers.len() > 1 {
            confirmed += 1;
        } else if let Some(s) = f.sources.first() {
            *unique.entry(s.provider_name.clone()).or_default() += 1;
        }
    }
    let disagreements = severity_sets.iter().filter(|(_, s)| s.iter().any(|x| *x != s[0])).count();
    let summary = AgreementSummary { total: merged.len(), confirmed_by_multiple: confirmed, unique_by_provider: unique.into_iter().collect(), severity_disagreements: disagreements };
    (merged, summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DiffSide, FindingSource, FindingStatus, Severity};

    fn f(id: &str, provider: &str, title: &str, line: u32, sev: Severity) -> Finding {
        Finding {
            id: id.into(), execution_id: "e".into(), external_id: None, severity: sev, category: "security".into(), title: title.into(),
            description: "d".into(), file_path: "a.cs".into(), side: DiffSide::New, start_line: Some(line), end_line: Some(line), evidence: String::new(),
            evidence_verified: false, impact: String::new(), recommendation: String::new(), confidence: 0.8, actionable: true, status: FindingStatus::Open,
            mapping: None, unmapped_reason: None, sources: vec![FindingSource { provider_id: provider.into(), provider_name: provider.into(), model: "m".into(), confidence: 0.8 }],
            comment_body: None, fingerprint: format!("{id}-fp"), carried_over: false, created_at: String::new(), updated_at: String::new(),
        }
    }

    #[test]
    fn merges_across_agents() {
        let claude = vec![f("1", "claude", "SQL injection in user lookup", 45, Severity::High), f("2", "claude", "Missing dispose of connection", 80, Severity::Medium)];
        let gemini = vec![f("3", "gemini", "Possible SQL injection in lookup", 46, Severity::Critical), f("4", "gemini", "Race condition on cache", 120, Severity::Medium)];
        let (merged, s) = aggregate_agents(vec![claude, gemini]);
        assert_eq!(merged.len(), 3);
        assert_eq!(s.confirmed_by_multiple, 1);
        assert_eq!(s.severity_disagreements, 1);
        let sql = merged.iter().find(|m| m.title.contains("SQL")).unwrap();
        assert_eq!(sql.severity, Severity::Critical);
        assert_eq!(sql.sources.len(), 2);
    }

    #[test]
    fn dedupe_within_run() {
        let v = dedupe(vec![f("1", "a", "Null reference on user", 10, Severity::High), f("2", "a", "Null reference on user object", 11, Severity::Medium), f("3", "a", "Unrelated", 50, Severity::Low)]);
        assert_eq!(v.len(), 2);
    }
}

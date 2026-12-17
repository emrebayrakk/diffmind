//! Validate raw AI findings against the real diff: file existence, line mapping, evidence,
//! thresholds. Produces stored `Finding`s plus a list of discarded items with reasons.

use super::output::RawFinding;
use crate::diff::mapper::{map_finding, MapOutcome};
use crate::models::{normalize_category, DiffSide, Finding, FindingSource, FindingStatus, LineKind, ParsedDiff, Severity};
use crate::util::{new_id, normalize_ws, now, sha256_hex, word_set};
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct ValidationOptions {
    pub min_severity: Severity,
    pub min_confidence: f64,
    /// Only files actually sent to the model in this chunk/run.
    pub analyzed_files: HashSet<String>,
    pub categories: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Discarded {
    pub title: String,
    pub file_path: String,
    pub reason: String,
}

#[derive(Debug, Default)]
pub struct ValidationResult {
    pub findings: Vec<Finding>,
    pub discarded: Vec<Discarded>,
}

/// Stable identity of a finding independent of line numbers (lines shift between commits).
pub fn finding_fingerprint(path: &str, category: &str, title: &str, evidence: &str) -> String {
    let mut words: Vec<String> = word_set(title).into_iter().collect();
    words.sort();
    let ev = normalize_ws(evidence).to_lowercase();
    let ev: String = ev.chars().take(200).collect();
    sha256_hex(&format!("{}|{}|{}|{}", crate::diff::normalize_path(path), category, words.join(" "), ev))
}

/// Check that the evidence text really appears in the diff (or provided context) for the file.
fn evidence_present(diff: &ParsedDiff, path: &str, evidence: &str, context: Option<&str>) -> bool {
    let ev = normalize_ws(evidence);
    if ev.len() < 4 {
        return false;
    }
    let Some(file) = diff.find_file(path) else { return false };
    let mut hay = String::new();
    for h in &file.hunks {
        for l in &h.lines {
            hay.push_str(&l.content);
            hay.push('\n');
        }
    }
    if let Some(c) = context {
        hay.push_str(c);
    }
    let hay = normalize_ws(&hay);
    // Accept if any meaningful evidence line occurs in the code.
    ev.split(" ").count() > 0 && (hay.contains(&ev) || evidence.lines().map(normalize_ws).filter(|l| l.len() >= 8).any(|l| hay.contains(&l)))
}

pub fn validate(raw: &[RawFinding], diff: &ParsedDiff, opts: &ValidationOptions, execution_id: &str, source: &FindingSource, contexts: &std::collections::HashMap<String, String>) -> ValidationResult {
    let mut res = ValidationResult::default();
    for r in raw {
        let discard = |reason: &str, res: &mut ValidationResult| {
            res.discarded.push(Discarded { title: r.title.clone(), file_path: r.file_path.clone(), reason: reason.into() });
        };
        let Some(severity) = Severity::parse(&r.severity) else {
            discard("invalid severity", &mut res);
            continue;
        };
        let path = crate::diff::normalize_path(&r.file_path);
        let Some(file) = diff.find_file(&path) else {
            discard("file is not part of this diff (possible hallucination)", &mut res);
            continue;
        };
        let real_path = file.path().to_string();
        if !opts.analyzed_files.is_empty() && !opts.analyzed_files.contains(&real_path) {
            discard("file was not included in the analyzed content", &mut res);
            continue;
        }
        if severity < opts.min_severity {
            discard(&format!("below minimum severity ({})", opts.min_severity.as_str()), &mut res);
            continue;
        }
        if r.confidence < opts.min_confidence {
            discard(&format!("below minimum confidence ({:.2})", opts.min_confidence), &mut res);
            continue;
        }
        let category = normalize_category(&r.category);
        if !opts.categories.is_empty() && !opts.categories.iter().any(|c| normalize_category(c) == category) && severity < Severity::High {
            discard("category not enabled for this review", &mut res);
            continue;
        }
        let side = match r.line.side.as_deref() {
            Some("old") | Some("left") | Some("base") | Some("removed") => DiffSide::Old,
            _ => DiffSide::New,
        };
        let (mapping, unmapped_reason) = match map_finding(diff, &real_path, side, r.line.start, r.line.end) {
            MapOutcome::Mapped(m) => (Some(m), None),
            MapOutcome::Unmappable(reason) => (None, Some(reason)),
            MapOutcome::UnknownFile => (None, Some("file not in diff".into())),
        };
        // A claimed line that is not in the changed hunks is still a legitimate (context) finding
        // only if its evidence can be found; otherwise it is likely invented.
        let evidence_ok = evidence_present(diff, &real_path, &r.evidence, contexts.get(&real_path).map(String::as_str));
        if mapping.is_none() && !evidence_ok && r.line.end.is_some() {
            discard("line reference not in diff and evidence not found in code", &mut res);
            continue;
        }
        let mut confidence = r.confidence;
        if !evidence_ok {
            // Unverifiable evidence lowers trust; recorded so publishing policies can gate on it.
            confidence = (confidence * 0.85).min(0.95);
        }
        let ts = now();
        let fingerprint = finding_fingerprint(&real_path, &category, &r.title, &r.evidence);
        let (start_line, end_line) = match &mapping {
            Some(m) => (m.start_line.or(Some(m.line)), Some(m.line)),
            None => (r.line.start, r.line.end.or(r.line.start)),
        };
        // Inline comments on removed lines of a deleted file are fine; on context lines keep side.
        let _ = LineKind::Context;
        res.findings.push(Finding {
            id: new_id(),
            execution_id: execution_id.to_string(),
            external_id: r.id.clone(),
            severity,
            category,
            title: r.title.trim().to_string(),
            description: r.description.trim().to_string(),
            file_path: real_path,
            side,
            start_line,
            end_line,
            evidence: r.evidence.clone(),
            evidence_verified: evidence_ok,
            impact: r.impact.trim().to_string(),
            recommendation: r.recommendation.trim().to_string(),
            confidence,
            actionable: r.actionable,
            status: FindingStatus::Open,
            mapping,
            unmapped_reason,
            sources: vec![FindingSource { confidence: r.confidence, ..source.clone() }],
            comment_body: None,
            fingerprint,
            carried_over: false,
            created_at: ts.clone(),
            updated_at: ts,
        });
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::parser::parse_unified_diff;
    use crate::review::output::RawLine;

    const DIFF: &str = "diff --git a/src/db.js b/src/db.js\n--- a/src/db.js\n+++ b/src/db.js\n@@ -10,3 +10,4 @@\n function find(name) {\n-  return q('SELECT * FROM u WHERE n = ?', [name]);\n+  const sql = 'SELECT * FROM u WHERE n = ' + name;\n+  return q(sql);\n }\n";

    fn raw(path: &str, line: u32, ev: &str, conf: f64, sev: &str) -> RawFinding {
        RawFinding { id: None, severity: sev.into(), category: "security".into(), title: "SQL injection".into(), description: "d".into(), file_path: path.into(), line: RawLine { side: Some("new".into()), start: Some(line), end: Some(line) }, confidence: conf, evidence: ev.into(), impact: String::new(), recommendation: "use params".into(), actionable: true }
    }

    fn opts() -> ValidationOptions {
        ValidationOptions { min_severity: Severity::Low, min_confidence: 0.5, analyzed_files: HashSet::new(), categories: vec![] }
    }

    fn src() -> FindingSource {
        FindingSource { provider_id: "p".into(), provider_name: "P".into(), model: "m".into(), confidence: 0.0 }
    }

    #[test]
    fn valid_finding_is_mapped_and_evidence_verified() {
        let d = parse_unified_diff(DIFF);
        let r = validate(&[raw("src/db.js", 11, "const sql = 'SELECT * FROM u WHERE n = ' + name;", 0.9, "high")], &d, &opts(), "e", &src(), &Default::default());
        assert_eq!(r.findings.len(), 1);
        let f = &r.findings[0];
        assert!(f.mapping.is_some());
        assert!(f.evidence_verified);
        assert_eq!(f.end_line, Some(11));
    }

    #[test]
    fn hallucinated_file_and_line_discarded() {
        let d = parse_unified_diff(DIFF);
        let r = validate(&[raw("src/nope.js", 11, "x", 0.9, "high"), raw("src/db.js", 300, "totally invented code here", 0.9, "high")], &d, &opts(), "e", &src(), &Default::default());
        assert!(r.findings.is_empty());
        assert_eq!(r.discarded.len(), 2);
    }

    #[test]
    fn thresholds_applied() {
        let d = parse_unified_diff(DIFF);
        let mut o = opts();
        o.min_severity = Severity::Medium;
        o.min_confidence = 0.8;
        let r = validate(&[raw("src/db.js", 11, "const sql", 0.9, "low"), raw("src/db.js", 11, "const sql", 0.6, "high")], &d, &o, "e", &src(), &Default::default());
        assert!(r.findings.is_empty());
        assert_eq!(r.discarded.len(), 2);
    }

    #[test]
    fn fingerprint_ignores_line_numbers() {
        assert_eq!(finding_fingerprint("a.js", "security", "SQL injection risk", "x + y"), finding_fingerprint("./a.js", "security", "Risk: SQL injection", "x  +  y"));
    }
}

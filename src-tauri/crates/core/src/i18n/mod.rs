//! Language support for AI output and published comments. Turkish is the default.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    Tr,
    En,
}

impl Lang {
    /// Unknown or empty codes fall back to Turkish (the application default).
    pub fn parse(code: &str) -> Self {
        match code.trim().to_lowercase().as_str() {
            "en" | "en-us" | "en-gb" | "english" => Lang::En,
            _ => Lang::Tr,
        }
    }
    pub fn code(&self) -> &'static str {
        match self {
            Lang::Tr => "tr",
            Lang::En => "en",
        }
    }
    pub fn english_name(&self) -> &'static str {
        match self {
            Lang::Tr => "Turkish",
            Lang::En => "English",
        }
    }
}

/// Immutable prompt layer that fixes the language of every human-readable field.
pub fn output_language_instruction(lang: Lang) -> String {
    format!(
        "Write every human-readable value in the JSON report (summary, title, description, evidence explanation, impact, recommendation, generalRecommendations, testSuggestions, limitations) in {name}. \
Keep JSON keys, enum values (severity, category, overallRisk, side), file paths, code, identifiers and quoted source code exactly as they are, without translating them.{extra}",
        name = lang.english_name(),
        extra = match lang {
            Lang::Tr => " Use clear, professional Turkish suitable for a code review comment (e.g. \"Olası SQL enjeksiyonu\", \"Parametreli sorgu kullanın.\").",
            Lang::En => "",
        }
    )
}

/// Labels used in comments DiffMind publishes to pull/merge requests.
pub struct CommentLabels {
    pub impact: &'static str,
    pub suggestion: &'static str,
    pub line: &'static str,
    pub lines: &'static str,
    pub footer: &'static str,
    pub confidence: &'static str,
    pub summary_title: &'static str,
    pub overall_risk: &'static str,
    pub findings_in_review: &'static str,
    pub partial_review: &'static str,
    pub reviewed_commit: &'static str,
    pub models: &'static str,
    pub clean: &'static str,
    pub clean_with_notes: &'static str,
}

pub fn labels(lang: Lang) -> CommentLabels {
    match lang {
        Lang::Tr => CommentLabels {
            impact: "Etki",
            suggestion: "Öneri",
            line: "satır",
            lines: "satırlar",
            footer: "DiffMind AI incelemesi",
            confidence: "güven",
            summary_title: "DiffMind AI kod incelemesi",
            overall_risk: "Genel risk",
            findings_in_review: "Bu incelemedeki bulgular",
            partial_review: "Kısmi inceleme — {n} dosya analiz edilmedi.",
            reviewed_commit: "İncelenen commit",
            models: "modeller",
            clean: "✅ **İncelendi — herhangi bir sorun görülmedi.**",
            clean_with_notes: "✅ **İncelendi — yayınlama eşiğinin üzerinde bir sorun görülmedi.** {n} düşük öncelikli not DiffMind'da tutuldu.",
        },
        Lang::En => CommentLabels {
            impact: "Impact",
            suggestion: "Suggestion",
            line: "line",
            lines: "lines",
            footer: "DiffMind AI review",
            confidence: "confidence",
            summary_title: "DiffMind AI review",
            overall_risk: "Overall risk",
            findings_in_review: "Findings in this review",
            partial_review: "Partial review — {n} file(s) were not analyzed.",
            reviewed_commit: "Reviewed commit",
            models: "models",
            clean: "✅ **Reviewed — no issues found.**",
            clean_with_notes: "✅ **Reviewed — no issues above the publishing threshold.** {n} low-priority note(s) were kept in DiffMind.",
        },
    }
}

pub fn severity_label(lang: Lang, s: crate::models::Severity) -> &'static str {
    use crate::models::Severity::*;
    match (lang, s) {
        (Lang::Tr, Critical) => "kritik",
        (Lang::Tr, High) => "yüksek",
        (Lang::Tr, Medium) => "orta",
        (Lang::Tr, Low) => "düşük",
        (Lang::Tr, Informational) => "bilgi",
        (Lang::En, s) => s.as_str(),
    }
}

pub fn risk_label(lang: Lang, risk: &str) -> String {
    if lang == Lang::En {
        return risk.to_string();
    }
    match risk {
        "critical" => "kritik",
        "high" => "yüksek",
        "medium" => "orta",
        "low" => "düşük",
        "none" => "yok",
        other => other,
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_with_turkish_default() {
        assert_eq!(Lang::parse("en"), Lang::En);
        assert_eq!(Lang::parse("tr"), Lang::Tr);
        assert_eq!(Lang::parse(""), Lang::Tr);
        assert_eq!(Lang::parse("xx"), Lang::Tr);
        assert!(output_language_instruction(Lang::Tr).contains("Turkish"));
    }
}

pub mod messages;
pub use messages::{localize, localize_current};

// ───────────────────────────── Process-wide UI language ─────────────────────────────

static CURRENT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Set the language used for messages sent to the UI (called at startup and on settings change).
pub fn set_current(lang: Lang) {
    CURRENT.store(if lang == Lang::En { 1 } else { 0 }, std::sync::atomic::Ordering::Relaxed);
}

/// Current UI language (Turkish until the settings say otherwise).
pub fn current() -> Lang {
    if CURRENT.load(std::sync::atomic::Ordering::Relaxed) == 1 {
        Lang::En
    } else {
        Lang::Tr
    }
}

// ───────────────────────────── Localizing data sent to the UI ─────────────────────────────

use crate::models::{AutomationJob, Finding, ReviewExecution};

fn opt(s: &mut Option<String>) {
    if let Some(v) = s.as_mut() {
        *v = localize_current(v);
    }
}

pub fn localize_execution(e: &mut ReviewExecution) {
    opt(&mut e.error);
    for f in e.files.iter_mut() {
        opt(&mut f.reason);
    }
    for l in e.limitations.iter_mut() {
        *l = localize_limitation(l);
    }
    for a in e.agent_reports.iter_mut() {
        opt(&mut a.error);
    }
    opt(&mut e.meta.effort_reason);
}

/// Limitations are "<provider>: <message>" (handled by the prefix rule) or AI-written text.
fn localize_limitation(l: &str) -> String {
    localize_current(l)
}

pub fn localize_job(j: &mut AutomationJob) {
    opt(&mut j.failure_reason);
    for l in j.logs.iter_mut() {
        l.message = localize_current(&l.message);
    }
}

pub fn localize_finding(f: &mut Finding) {
    opt(&mut f.unmapped_reason);
}

/// Localize every string value under the given keys of a JSON payload (events).
pub fn localize_json(v: &mut serde_json::Value, keys: &[&str]) {
    match v {
        serde_json::Value::Object(map) => {
            for (k, val) in map.iter_mut() {
                if keys.contains(&k.as_str()) {
                    if let serde_json::Value::String(s) = val {
                        *s = localize_current(s);
                        continue;
                    }
                }
                localize_json(val, keys);
            }
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(|x| localize_json(x, keys)),
        _ => {}
    }
}

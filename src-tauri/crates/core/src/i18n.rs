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

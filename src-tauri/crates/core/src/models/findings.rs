use super::{DiffSide, LineMapping};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Informational = 0,
    Low = 1,
    Medium = 2,
    High = 3,
    Critical = 4,
}

impl Severity {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "critical" | "blocker" => Some(Severity::Critical),
            "high" | "major" => Some(Severity::High),
            "medium" | "moderate" => Some(Severity::Medium),
            "low" | "minor" => Some(Severity::Low),
            "informational" | "info" | "information" | "note" => Some(Severity::Informational),
            _ => None,
        }
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            Severity::Critical => "critical",
            Severity::High => "high",
            Severity::Medium => "medium",
            Severity::Low => "low",
            Severity::Informational => "informational",
        }
    }
    pub fn all() -> [Severity; 5] {
        [
            Severity::Critical,
            Severity::High,
            Severity::Medium,
            Severity::Low,
            Severity::Informational,
        ]
    }
}

pub const FINDING_CATEGORIES: &[&str] = &[
    "bug",
    "security",
    "performance",
    "reliability",
    "database",
    "business_logic",
    "architecture",
    "maintainability",
    "testing",
];

pub fn normalize_category(s: &str) -> String {
    let c = s.trim().to_lowercase().replace([' ', '-'], "_");
    let mapped = match c.as_str() {
        "businesslogic" | "business" | "logic" => "business_logic",
        "test" | "tests" | "test_coverage" => "testing",
        "perf" => "performance",
        "db" | "sql" => "database",
        "bugs" | "correctness" | "logic_error" => "bug",
        other => other,
    };
    if FINDING_CATEGORIES.contains(&mapped) {
        mapped.to_string()
    } else {
        "maintainability".to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingStatus {
    Open,
    Approved,
    Ignored,
    Rejected,
    Reviewed,
    Published,
    PublishFailed,
}

impl FindingStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            FindingStatus::Open => "open",
            FindingStatus::Approved => "approved",
            FindingStatus::Ignored => "ignored",
            FindingStatus::Rejected => "rejected",
            FindingStatus::Reviewed => "reviewed",
            FindingStatus::Published => "published",
            FindingStatus::PublishFailed => "publish_failed",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "approved" => FindingStatus::Approved,
            "ignored" => FindingStatus::Ignored,
            "rejected" => FindingStatus::Rejected,
            "reviewed" => FindingStatus::Reviewed,
            "published" => FindingStatus::Published,
            "publish_failed" => FindingStatus::PublishFailed,
            _ => FindingStatus::Open,
        }
    }
}

/// A finding after validation against the diff.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub id: String,
    pub execution_id: String,
    pub external_id: Option<String>,
    pub severity: Severity,
    pub category: String,
    pub title: String,
    pub description: String,
    pub file_path: String,
    pub side: DiffSide,
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
    pub evidence: String,
    pub evidence_verified: bool,
    pub impact: String,
    pub recommendation: String,
    pub confidence: f64,
    pub actionable: bool,
    pub status: FindingStatus,
    /// Validated inline mapping. `None` → can only be published as a general comment.
    pub mapping: Option<LineMapping>,
    pub unmapped_reason: Option<String>,
    /// Models/providers that reported this finding (multi-agent aggregation).
    pub sources: Vec<FindingSource>,
    /// User-edited comment body (overrides the generated body when publishing).
    pub comment_body: Option<String>,
    /// Stable fingerprint used for cross-execution comparison and duplicate prevention.
    pub fingerprint: String,
    /// Set when the same finding existed in a previous execution of this request.
    pub carried_over: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FindingSource {
    pub provider_id: String,
    pub provider_name: String,
    pub model: String,
    pub confidence: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindingPatch {
    pub status: Option<FindingStatus>,
    pub severity: Option<Severity>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub recommendation: Option<String>,
    pub comment_body: Option<String>,
}

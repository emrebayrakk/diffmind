//! Strict parsing of the AI JSON report. AI output is untrusted data.

use crate::ai::extract_json_object;
use crate::{AppError, Result};
use serde_json::Value;

#[derive(Debug, Clone, Default)]
pub struct RawLine {
    pub side: Option<String>,
    pub start: Option<u32>,
    pub end: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct RawFinding {
    pub id: Option<String>,
    pub severity: String,
    pub category: String,
    pub title: String,
    pub description: String,
    pub file_path: String,
    pub line: RawLine,
    pub confidence: f64,
    pub evidence: String,
    pub impact: String,
    pub recommendation: String,
    pub actionable: bool,
}

#[derive(Debug, Clone, Default)]
pub struct AiReviewOutput {
    pub summary: String,
    pub overall_risk: String,
    pub reviewed_files: Option<u64>,
    pub unreviewed_files: Vec<String>,
    pub findings: Vec<RawFinding>,
    pub general_recommendations: Vec<String>,
    pub test_suggestions: Vec<String>,
    pub limitations: Vec<String>,
    /// Structural problems found while parsing (individual findings dropped, etc.).
    pub parse_warnings: Vec<String>,
}

const MAX_FINDINGS: usize = 200;
const MAX_FIELD: usize = 8_000;

fn str_field(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| v.get(*k)).and_then(|x| match x {
        Value::String(s) => Some(s.chars().take(MAX_FIELD).collect()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    })
}

fn u32_field(v: Option<&Value>) -> Option<u32> {
    v.and_then(|x| x.as_u64().or_else(|| x.as_str().and_then(|s| s.trim().parse().ok()))).filter(|n| *n <= 10_000_000).map(|n| n as u32)
}

fn str_list(v: &Value, k: &str) -> Vec<String> {
    v.get(k)
        .and_then(|a| a.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.chars().take(MAX_FIELD).collect())).take(50).collect())
        .unwrap_or_default()
}

/// Parse the model's text into a report. Required: a JSON object with `summary` and `findings`.
pub fn parse(text: &str) -> Result<AiReviewOutput> {
    let json = extract_json_object(text).ok_or_else(|| AppError::AiOutput("no JSON object found in response".into()))?;
    let v: Value = serde_json::from_str(json).map_err(|e| AppError::AiOutput(format!("invalid JSON: {e}")))?;
    if !v.is_object() {
        return Err(AppError::AiOutput("top-level value is not an object".into()));
    }
    let findings_v = v.get("findings").ok_or_else(|| AppError::AiOutput("missing \"findings\" array".into()))?;
    let arr = findings_v.as_array().ok_or_else(|| AppError::AiOutput("\"findings\" is not an array".into()))?;
    let summary = str_field(&v, &["summary"]).ok_or_else(|| AppError::AiOutput("missing \"summary\"".into()))?;
    let mut out = AiReviewOutput {
        summary,
        overall_risk: str_field(&v, &["overallRisk", "overall_risk"]).unwrap_or_else(|| "unknown".into()).to_lowercase(),
        reviewed_files: v.get("reviewedFiles").and_then(|x| x.as_u64()),
        unreviewed_files: str_list(&v, "unreviewedFiles"),
        general_recommendations: str_list(&v, "generalRecommendations"),
        test_suggestions: str_list(&v, "testSuggestions"),
        limitations: str_list(&v, "limitations"),
        ..Default::default()
    };
    if arr.len() > MAX_FINDINGS {
        out.parse_warnings.push(format!("model returned {} findings; only the first {MAX_FINDINGS} were considered", arr.len()));
    }
    for (i, f) in arr.iter().take(MAX_FINDINGS).enumerate() {
        if !f.is_object() {
            out.parse_warnings.push(format!("finding #{i} is not an object"));
            continue;
        }
        let line = f.get("line");
        let raw_line = match line {
            Some(Value::Object(_)) => {
                let l = line.unwrap();
                RawLine {
                    side: l.get("side").and_then(|s| s.as_str()).map(|s| s.to_lowercase()),
                    start: u32_field(l.get("start")),
                    end: u32_field(l.get("end")),
                }
            }
            Some(n @ Value::Number(_)) | Some(n @ Value::String(_)) => {
                let x = u32_field(Some(n));
                RawLine { side: None, start: x, end: x }
            }
            _ => RawLine {
                side: str_field(f, &["side"]),
                start: u32_field(f.get("startLine").or(f.get("start_line"))),
                end: u32_field(f.get("endLine").or(f.get("end_line"))),
            },
        };
        let required = ["severity", "title", "filePath"];
        let fp = str_field(f, &["filePath", "file_path", "file", "path"]);
        let title = str_field(f, &["title"]);
        let severity = str_field(f, &["severity"]);
        if fp.is_none() || title.is_none() || severity.is_none() {
            out.parse_warnings.push(format!("finding #{i} is missing required fields ({})", required.join(", ")));
            continue;
        }
        let confidence = f.get("confidence").and_then(|c| c.as_f64().or_else(|| c.as_str().and_then(|s| s.trim().trim_end_matches('%').parse::<f64>().ok())));
        let confidence = match confidence {
            Some(c) if c > 1.0 && c <= 100.0 => c / 100.0,
            Some(c) if (0.0..=1.0).contains(&c) => c,
            _ => {
                out.parse_warnings.push(format!("finding #{i} has an invalid confidence; set to 0.5"));
                0.5
            }
        };
        out.findings.push(RawFinding {
            id: str_field(f, &["id"]),
            severity: severity.unwrap(),
            category: str_field(f, &["category"]).unwrap_or_else(|| "bug".into()),
            title: title.unwrap(),
            description: str_field(f, &["description"]).unwrap_or_default(),
            file_path: fp.unwrap(),
            line: raw_line,
            confidence,
            evidence: str_field(f, &["evidence"]).unwrap_or_default(),
            impact: str_field(f, &["impact"]).unwrap_or_default(),
            recommendation: str_field(f, &["recommendation", "suggestion", "fix"]).unwrap_or_default(),
            actionable: f.get("actionable").and_then(|a| a.as_bool()).unwrap_or(true),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_spec_example() {
        let t = r#"```json
{"summary":"ok","overallRisk":"high","reviewedFiles":1,"unreviewedFiles":[],"findings":[{"id":"finding-001","severity":"high","category":"security","title":"Potential SQL Injection","description":"d","filePath":"Services/UserService.cs","line":{"side":"new","start":45,"end":45},"confidence":0.96,"evidence":"x","impact":"i","recommendation":"r","actionable":true}],"generalRecommendations":[],"testSuggestions":[],"limitations":[]}
```"#;
        let o = parse(t).unwrap();
        assert_eq!(o.findings.len(), 1);
        assert_eq!(o.findings[0].line.start, Some(45));
        assert_eq!(o.overall_risk, "high");
    }

    #[test]
    fn rejects_malformed() {
        assert!(parse("I found no issues!").is_err());
        assert!(parse(r#"{"summary":"x"}"#).is_err());
        assert!(parse(r#"{"summary":"x","findings":{}}"#).is_err());
    }

    #[test]
    fn drops_incomplete_findings_and_normalizes_confidence() {
        let o = parse(r#"{"summary":"s","findings":[{"title":"no path","severity":"low"},{"title":"t","severity":"low","filePath":"a","confidence":85,"line":12}]}"#).unwrap();
        assert_eq!(o.findings.len(), 1);
        assert!((o.findings[0].confidence - 0.85).abs() < 1e-9);
        assert_eq!(o.findings[0].line.end, Some(12));
        assert_eq!(o.parse_warnings.len(), 1);
    }
}

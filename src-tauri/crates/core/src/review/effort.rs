//! Dynamic review effort: spend tokens where risk is, save them where it isn't.
//!
//! `Auto` scores each change set by size and by risk signals in paths and added lines
//! (authentication, SQL, migrations, payments, process execution, …) and picks:
//! * Low: diff only, short output, optional cheaper "light" model, provider effort `low`;
//! * Medium: surrounding context, standard output;
//! * High: deep analysis with wider context, provider effort `high`.

use crate::models::{ContextScope, DiffFile, EffortSetting, LineKind, ReviewIntensity};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    Medium,
    High,
}

impl Effort {
    pub fn as_str(&self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
        }
    }
}

#[derive(Debug, Clone)]
pub struct EffortDecision {
    pub effort: Effort,
    /// English reason (translated for the UI like other backend messages).
    pub reason: String,
    pub intensity: ReviewIntensity,
    pub scope: ContextScope,
    pub max_output_tokens: u32,
}

static RISKY_PATH: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(auth|login|passw|token|secret|credential|crypt|security|permission|role|acl|oauth|jwt|session|payment|billing|invoice|checkout|wallet|migration|\.sql$|repositor|dbcontext|query|controller|middleware|webhook|upload|\.github/workflows|dockerfile|terraform|\.tf$|k8s|helm|nginx)").unwrap()
});
static RISKY_CODE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(\bselect\b.+\bfrom\b|\binsert\s+into\b|\bupdate\b.+\bset\b|\bdelete\s+from\b|exec(ute)?\s*\(|eval\s*\(|child_process|process\.start|runtime\.exec|innerhtml|dangerouslysetinnerhtml|password|api[_-]?key|private[_-]?key|\bjwt\b|bcrypt|md5|sha1\b|deserializ|\[authorize|allowanonymous|cors|csrf|\bunsafe\b|\.lock\(\)|mutex|thread|async void|task\.run|setinterval|new\s+regexp)").unwrap()
});
static LOW_VALUE_PATH: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(\.(md|txt|rst|adoc|css|scss|less|svg|png|jpg|snap|lock|csv)$|^docs/|/docs/|changelog|license|\.editorconfig$|\.gitignore$)").unwrap()
});

/// Score the change set: (changed lines, risk score, all files low-value).
pub fn analyze(files: &[&DiffFile]) -> (u32, u32, bool) {
    let mut changed = 0u32;
    let mut risk = 0u32;
    let mut all_low_value = !files.is_empty();
    for f in files {
        changed += f.additions + f.deletions;
        let path = f.path();
        if !LOW_VALUE_PATH.is_match(path) {
            all_low_value = false;
        }
        if RISKY_PATH.is_match(path) {
            risk += 2;
        }
        let mut hits = 0;
        for h in &f.hunks {
            for l in &h.lines {
                if l.kind == LineKind::Add && RISKY_CODE.is_match(&l.content) {
                    hits += 1;
                }
            }
        }
        risk += hits.min(4);
    }
    (changed, risk, all_low_value)
}

fn params(effort: Effort, changed: u32) -> (ReviewIntensity, ContextScope, u32) {
    match effort {
        Effort::Low => (ReviewIntensity::Light, ContextScope::DiffOnly, 2048),
        Effort::Medium => (ReviewIntensity::Standard, ContextScope::Surrounding, 4096),
        Effort::High => (ReviewIntensity::Deep, if changed <= 150 { ContextScope::FullFile } else { ContextScope::Surrounding }, 8192),
    }
}

pub fn decide(setting: EffortSetting, files: &[&DiffFile]) -> EffortDecision {
    let (changed, risk, low_value) = analyze(files);
    let (effort, reason) = match setting {
        EffortSetting::Low => (Effort::Low, "set in project settings".to_string()),
        EffortSetting::Medium => (Effort::Medium, "set in project settings".to_string()),
        EffortSetting::High => (Effort::High, "set in project settings".to_string()),
        EffortSetting::Auto => {
            if low_value {
                (Effort::Low, format!("only documentation, style or lock files changed ({changed} lines)"))
            } else if risk >= 3 {
                (Effort::High, format!("risky change: risk score {risk} in {changed} changed lines"))
            } else if changed <= 60 && risk == 0 {
                (Effort::Low, format!("small change without risk signals ({changed} lines)"))
            } else {
                (Effort::Medium, format!("{changed} changed lines, risk score {risk}"))
            }
        }
    };
    let (intensity, scope, max_output_tokens) = params(effort, changed);
    EffortDecision { effort, reason, intensity, scope, max_output_tokens }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::parser::parse_file_patch;
    use crate::models::FileStatus;

    fn f(path: &str, added: &[&str]) -> DiffFile {
        let mut p = format!("@@ -1,0 +1,{} @@\n", added.len());
        for a in added {
            p.push_str(&format!("+{a}\n"));
        }
        parse_file_patch(&p, None, Some(path.into()), FileStatus::Added)
    }

    #[test]
    fn docs_only_is_low() {
        let a = f("docs/guide.md", &["# Title", "text"]);
        assert_eq!(decide(EffortSetting::Auto, &[&a]).effort, Effort::Low);
    }

    #[test]
    fn small_plain_change_is_low_and_diff_only() {
        let a = f("src/utils/format.js", &["export const x = 1;"]);
        let d = decide(EffortSetting::Auto, &[&a]);
        assert_eq!(d.effort, Effort::Low);
        assert_eq!(d.scope, ContextScope::DiffOnly);
    }

    #[test]
    fn sql_in_auth_code_is_high() {
        let a = f("src/auth/UserRepository.cs", &["var sql = \"SELECT * FROM users WHERE name = '\" + name + \"'\";", "cmd.Execute(sql);"]);
        let d = decide(EffortSetting::Auto, &[&a]);
        assert_eq!(d.effort, Effort::High);
        assert_eq!(d.intensity, ReviewIntensity::Deep);
    }

    #[test]
    fn explicit_setting_wins() {
        let a = f("docs/guide.md", &["x"]);
        assert_eq!(decide(EffortSetting::High, &[&a]).effort, Effort::High);
    }
}

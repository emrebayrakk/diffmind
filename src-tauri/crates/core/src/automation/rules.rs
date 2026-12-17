//! Rule evaluation and event detection (pure functions, fully unit-tested).

use crate::models::{AutomationRules, ReviewRequest, RequestState, TriggerType};

fn ieq(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn branch_match(pattern: &str, branch: &str) -> bool {
    if let Some(prefix) = pattern.strip_suffix('*') {
        branch.starts_with(prefix)
    } else {
        pattern == branch
    }
}

/// Detect which triggers fire between the previous snapshot and the current one.
pub fn detect_events(prev: Option<&ReviewRequest>, cur: &ReviewRequest, rules: &AutomationRules, first_sync: bool) -> Vec<TriggerType> {
    let t = &rules.triggers;
    let mut ev = vec![];
    if cur.state != RequestState::Open {
        return ev;
    }
    match prev {
        None => {
            if (!first_sync || t.review_existing_on_first_sync) && t.on_opened {
                ev.push(TriggerType::Opened);
            }
        }
        Some(p) => {
            if p.state != RequestState::Open && t.on_reopened {
                ev.push(TriggerType::Reopened);
            }
            if p.draft && !cur.draft && t.on_ready_for_review {
                ev.push(TriggerType::ReadyForReview);
            }
            if p.head_sha != cur.head_sha && t.on_new_commits && !cur.head_sha.is_empty() {
                ev.push(TriggerType::NewCommits);
            }
            if p.target_branch != cur.target_branch && t.on_target_branch_changed {
                ev.push(TriggerType::TargetBranchChanged);
            }
            if t.on_label_added {
                let added: Vec<&String> = cur.labels.iter().filter(|l| !p.labels.iter().any(|o| ieq(o, l))).collect();
                if added.iter().any(|l| t.trigger_labels.is_empty() || t.trigger_labels.iter().any(|x| ieq(x, l))) {
                    ev.push(TriggerType::LabelAdded);
                }
            }
        }
    }
    ev
}

/// Evaluate project rules before any AI request. Returns a skip reason, or None to proceed.
pub fn evaluate(rules: &AutomationRules, r: &ReviewRequest, changed_lines: Option<u64>) -> Option<String> {
    if r.state != RequestState::Open {
        return Some("request is not open".into());
    }
    if rules.ignore_drafts && r.draft {
        return Some("draft requests are ignored".into());
    }
    if rules.ignore_bots && r.author_is_bot {
        return Some(format!("author {} is a bot", r.author));
    }
    if rules.ignored_authors.iter().any(|a| ieq(a, &r.author)) {
        return Some(format!("author {} is ignored", r.author));
    }
    if let Some(l) = r.labels.iter().find(|l| rules.ignored_labels.iter().any(|x| ieq(x, l))) {
        return Some(format!("label \"{l}\" is ignored"));
    }
    if !rules.required_labels.is_empty() && !rules.required_labels.iter().all(|req| r.labels.iter().any(|l| ieq(l, req))) {
        return Some(format!("required labels missing ({})", rules.required_labels.join(", ")));
    }
    if !rules.allowed_target_branches.is_empty() && !rules.allowed_target_branches.iter().any(|b| branch_match(b, &r.target_branch)) {
        return Some(format!("target branch {} is not allowed", r.target_branch));
    }
    if rules.excluded_target_branches.iter().any(|b| branch_match(b, &r.target_branch)) {
        return Some(format!("target branch {} is excluded", r.target_branch));
    }
    if rules.excluded_source_branches.iter().any(|b| branch_match(b, &r.source_branch)) {
        return Some(format!("source branch {} is excluded", r.source_branch));
    }
    if let Some(n) = changed_lines {
        if let Some(min) = rules.min_changed_lines {
            if n < min as u64 {
                return Some(format!("only {n} changed lines (minimum {min})"));
            }
        }
        if let Some(max) = rules.max_changed_lines {
            if n > max as u64 {
                return Some(format!("{n} changed lines exceeds maximum {max}"));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> ReviewRequest {
        ReviewRequest { number: 1, head_sha: "a".into(), target_branch: "main".into(), source_branch: "feat/x".into(), author: "dev".into(), ..Default::default() }
    }

    #[test]
    fn first_sync_is_baseline() {
        let rules = AutomationRules::default();
        assert!(detect_events(None, &req(), &rules, true).is_empty());
        assert_eq!(detect_events(None, &req(), &rules, false), vec![TriggerType::Opened]);
    }

    #[test]
    fn detects_commits_ready_reopen_labels_target() {
        let mut rules = AutomationRules::default();
        rules.triggers.on_label_added = true;
        rules.triggers.trigger_labels = vec!["ai-review".into()];
        rules.triggers.on_target_branch_changed = true;
        let mut prev = req();
        prev.draft = true;
        prev.state = RequestState::Closed;
        let mut cur = req();
        cur.head_sha = "b".into();
        cur.labels = vec!["AI-Review".into()];
        cur.target_branch = "develop".into();
        let ev = detect_events(Some(&prev), &cur, &rules, false);
        assert_eq!(ev, vec![TriggerType::Reopened, TriggerType::ReadyForReview, TriggerType::NewCommits, TriggerType::TargetBranchChanged, TriggerType::LabelAdded]);
    }

    #[test]
    fn disabled_triggers_do_not_fire() {
        let mut rules = AutomationRules::default();
        rules.triggers.on_new_commits = false;
        let prev = req();
        let mut cur = req();
        cur.head_sha = "z".into();
        assert!(detect_events(Some(&prev), &cur, &rules, false).is_empty());
    }

    #[test]
    fn rules() {
        let mut rules = AutomationRules::default();
        let mut r = req();
        assert_eq!(evaluate(&rules, &r, Some(10)), None);
        r.draft = true;
        assert!(evaluate(&rules, &r, None).is_some());
        r.draft = false;
        r.author_is_bot = true;
        assert!(evaluate(&rules, &r, None).is_some());
        r.author_is_bot = false;
        rules.allowed_target_branches = vec!["release/*".into()];
        assert!(evaluate(&rules, &r, None).is_some());
        r.target_branch = "release/1.2".into();
        assert_eq!(evaluate(&rules, &r, None), None);
        rules.required_labels = vec!["review".into()];
        assert!(evaluate(&rules, &r, None).is_some());
        r.labels = vec!["Review".into()];
        assert_eq!(evaluate(&rules, &r, None), None);
        rules.max_changed_lines = Some(100);
        assert!(evaluate(&rules, &r, Some(101)).is_some());
        rules.min_changed_lines = Some(5);
        assert!(evaluate(&rules, &r, Some(2)).is_some());
    }
}

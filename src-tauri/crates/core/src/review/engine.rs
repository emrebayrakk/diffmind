//! Review orchestration: filter → chunk → prompt → AI → parse (bounded repair) → validate →
//! dedupe → (multi-agent) aggregate. Knows nothing about GitHub or GitLab.

use super::aggregate::{aggregate_agents, dedupe, AgreementSummary};
use super::output::{parse, AiReviewOutput};
use super::validate::{validate, ValidationOptions};
use crate::ai::{AiRequest, SharedAi};
use crate::diff::chunker::{plan_chunks, ChunkOptions};
use crate::diff::filter::{FileFilter, FilterDecision};
use super::effort::{decide, Effort};
use crate::models::{AgentReport, ContextScope, EffortSetting, ExecutionMeta, FileCoverage, Finding, FindingSource, ParsedDiff, PromptMode, ReviewIntensity, Severity};
use crate::prompt::{compose, repair_prompt, ComposeInput, ProjectReviewSettings, PromptContext};
use crate::util::estimate_tokens;
use crate::{AppError, Result};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Instant;
use tokio_util::sync::CancellationToken;

pub struct ReviewInput {
    pub diff: ParsedDiff,
    pub contents: HashMap<String, String>,
    pub ctx: PromptContext,
    pub settings: ProjectReviewSettings,
    pub profile_instructions: Option<String>,
    /// Selected prompts (name, content): main prompt first, then extra prompts.
    pub prompts: Vec<(String, String)>,
    pub prompt_mode: PromptMode,
    pub project_rules: Option<String>,
    /// Cached project structure summary + notes.
    pub project_memory: Option<String>,
    /// Previously rejected findings: (fingerprint, "title — path").
    pub rejected: Vec<(String, String)>,
    pub effort: EffortSetting,
    /// Cheaper model for the primary provider when the effort is low.
    pub light_model: Option<String>,
    /// Incremental re-review: only these files are analyzed (others are unchanged since `incremental_from`).
    pub only_files: Option<HashSet<String>>,
    pub incremental_from: Option<String>,
    pub include_patterns: Vec<String>,
    pub exclude_patterns: Vec<String>,
    pub scope: ContextScope,
    pub intensity: ReviewIntensity,
    pub min_severity: Severity,
    pub min_confidence: f64,
    pub categories: Vec<String>,
    pub max_chunks: usize,
    pub lang: crate::i18n::Lang,
}

#[derive(Clone)]
pub struct AgentSpec {
    pub provider: SharedAi,
    pub model: Option<String>,
    /// Separate-pass mode: the prompts for this pass (None = all prompts of the review).
    pub prompts: Option<Vec<(String, String)>>,
    pub label: Option<String>,
}

impl AgentSpec {
    pub fn new(provider: SharedAi, model: Option<String>) -> Self {
        Self { provider, model, prompts: None, label: None }
    }
}

#[derive(Debug, Default)]
pub struct ReviewOutcome {
    pub findings: Vec<Finding>,
    pub summary: String,
    pub overall_risk: String,
    pub files: Vec<FileCoverage>,
    pub limitations: Vec<String>,
    pub general_recommendations: Vec<String>,
    pub test_suggestions: Vec<String>,
    pub agent_reports: Vec<AgentReport>,
    pub agreement: Option<AgreementSummary>,
    /// True when some included files were not analyzed.
    pub partial: bool,
    pub meta: ExecutionMeta,
}

/// Per-call parameters decided once per review.
#[derive(Clone)]
struct CallParams {
    effort: Effort,
    max_output_tokens: u32,
}

#[derive(Default)]
struct Usage {
    estimated: u64,
    input: Option<u64>,
    output: Option<u64>,
}

fn add(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (None, None) => None,
        (x, y) => Some(x.unwrap_or(0) + y.unwrap_or(0)),
    }
}

pub type Progress = std::sync::Arc<dyn Fn(String) + Send + Sync>;

const MAX_REPAIRS: usize = 2;

fn risk_rank(r: &str) -> u8 {
    match r {
        "critical" => 4,
        "high" => 3,
        "medium" => 2,
        "low" => 1,
        _ => 0,
    }
}

struct AgentRun {
    usage: Usage,
    report: AgentReport,
    findings: Vec<Finding>,
    analyzed: BTreeSet<String>,
    unanalyzed: Vec<(String, String)>,
    outputs: Vec<AiReviewOutput>,
}

async fn complete_and_parse(agent: &AgentSpec, system: &str, user: &str, params: &CallParams, usage: &mut Usage, cancel: &CancellationToken) -> Result<AiReviewOutput> {
    let mut last_err = String::new();
    let mut prev_text = String::new();
    for attempt in 0..=MAX_REPAIRS {
        let user_msg = if attempt == 0 {
            user.to_string()
        } else {
            let prev: String = prev_text.chars().take(2000).collect();
            format!("{user}\n\n<previous_invalid_response>\n{prev}\n</previous_invalid_response>\n{}", repair_prompt(&last_err))
        };
        let cap = agent.provider.config().options.max_output_tokens;
        let max_out = Some(cap.map(|c| c.min(params.max_output_tokens)).unwrap_or(params.max_output_tokens));
        usage.estimated += (estimate_tokens(system) + estimate_tokens(&user_msg)) as u64;
        let req = AiRequest { system: system.to_string(), user: user_msg, model: agent.model.clone(), max_output_tokens: max_out, temperature: None, json: true, effort: Some(params.effort) };
        let resp = agent.provider.complete(&req, cancel.clone()).await?;
        usage.input = add(usage.input, resp.input_tokens);
        usage.output = add(usage.output, resp.output_tokens);
        match parse(&resp.text) {
            Ok(o) => return Ok(o),
            Err(e) => {
                last_err = e.to_string();
                prev_text = resp.text;
            }
        }
    }
    Err(AppError::AiOutput(format!("model output invalid after {MAX_REPAIRS} repair attempts: {last_err}")))
}

#[allow(clippy::too_many_arguments)]
async fn run_agent(agent: AgentSpec, input: &ReviewInput, included: &[&crate::models::DiffFile], execution_id: &str, params: CallParams, rejected: &HashSet<String>, cancel: CancellationToken, progress: Progress) -> AgentRun {
    let cfg = agent.provider.config();
    let model = agent.model.clone().or(cfg.model.clone()).unwrap_or_else(|| "default".into());
    let started = Instant::now();
    let source = FindingSource { provider_id: cfg.id.clone(), provider_name: cfg.name.clone(), model: model.clone(), confidence: 0.0 };
    let prompts: &[(String, String)] = agent.prompts.as_deref().unwrap_or(&input.prompts);
    let rejected_labels: Vec<String> = input.rejected.iter().map(|(_, l)| l.clone()).collect();
    let make = |section: &str, label: Option<String>| {
        compose(&ComposeInput {
            ctx: &input.ctx,
            settings: &input.settings,
            project_rules: input.project_rules.as_deref(),
            profile_instructions: input.profile_instructions.as_deref(),
            custom_prompts: prompts,
            project_memory: input.project_memory.as_deref(),
            rejected: &rejected_labels,
            diff_section: section,
            chunk_label: label,
            lang: input.lang,
        })
    };
    let display = match &agent.label {
        Some(l) => format!("{} [{l}]", cfg.name),
        None => cfg.name.clone(),
    };
    // Budget: context window minus output reserve minus fixed prompt overhead.
    let probe = make("", None);
    let overhead = estimate_tokens(&probe.system) + estimate_tokens(&probe.user) + 512;
    let window = agent.provider.context_window() as usize;
    let output_reserve = cfg.options.max_output_tokens.unwrap_or(8192).min((window / 3) as u32) as usize;
    let budget = window.saturating_sub(output_reserve + overhead).max(1000);
    let plan = plan_chunks(included, &input.contents, &ChunkOptions { budget_tokens: budget, max_chunks: input.max_chunks, scope: input.scope, intensity: input.intensity });

    let mut run = AgentRun {
        usage: Usage::default(),
        report: AgentReport {
            provider_id: cfg.id.clone(),
            provider_name: display.clone(),
            model: model.clone(),
            ok: false,
            finding_count: 0,
            discarded_count: 0,
            summary: None,
            error: None,
            duration_ms: 0,
            prompt_label: agent.label.clone(),
            effort: Some(params.effort.as_str().into()),
            estimated_input_tokens: 0,
            input_tokens: None,
            output_tokens: None,
        },
        findings: vec![],
        analyzed: BTreeSet::new(),
        unanalyzed: plan.unanalyzed.clone(),
        outputs: vec![],
    };
    let total = plan.chunks.len();
    let mut errors = vec![];
    for (i, chunk) in plan.chunks.iter().enumerate() {
        if cancel.is_cancelled() {
            errors.push("cancelled".to_string());
            break;
        }
        progress(format!("{}: analyzing chunk {}/{} ({} files)", display, i + 1, total, chunk.files.len()));
        let section: String = chunk.files.iter().map(|f| f.rendered.as_str()).collect();
        let label = (total > 1).then(|| format!("This is part {} of {} of the change set; review only the files shown here.", i + 1, total));
        let prompt = make(&section, label);
        let chunk_files: HashSet<String> = chunk.files.iter().map(|f| f.path.clone()).collect();
        match complete_and_parse(&agent, &prompt.system, &prompt.user, &params, &mut run.usage, &cancel).await {
            Ok(out) => {
                let mut v = validate(&out.findings, &input.diff, &ValidationOptions { min_severity: input.min_severity, min_confidence: input.min_confidence, analyzed_files: chunk_files.clone(), categories: input.categories.clone() }, execution_id, &source, &input.contents);
                // Exact repeats of findings the team rejected before are dropped.
                let before = v.findings.len();
                v.findings.retain(|f| !rejected.contains(&f.fingerprint));
                run.report.discarded_count += v.discarded.len() + (before - v.findings.len());
                if !v.discarded.is_empty() {
                    tracing::info!("{}: discarded {} findings during validation", cfg.name, v.discarded.len());
                }
                run.findings.extend(v.findings);
                for f in &chunk_files {
                    run.analyzed.insert(f.clone());
                }
                run.outputs.push(out);
            }
            Err(AppError::Cancelled) => {
                errors.push("cancelled".into());
                break;
            }
            Err(e) => {
                errors.push(e.to_string());
                for f in &chunk_files {
                    run.unanalyzed.push((f.clone(), format!("{} failed: {}", display, e)));
                }
            }
        }
    }
    // A split file counts as analyzed only if all its parts succeeded.
    let failed: HashSet<String> = run.unanalyzed.iter().map(|(p, _)| p.clone()).collect();
    run.analyzed.retain(|p| !failed.contains(p));
    run.findings = dedupe(std::mem::take(&mut run.findings));
    run.report.ok = !run.outputs.is_empty() && !cancel.is_cancelled();
    run.report.finding_count = run.findings.len();
    run.report.summary = (!run.outputs.is_empty()).then(|| run.outputs.iter().map(|o| o.summary.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n"));
    run.report.error = (!errors.is_empty()).then(|| errors.join("; "));
    run.report.duration_ms = started.elapsed().as_millis() as u64;
    run.report.estimated_input_tokens = run.usage.estimated;
    run.report.input_tokens = run.usage.input;
    run.report.output_tokens = run.usage.output;
    run
}

pub async fn run_review(input: ReviewInput, agents: Vec<AgentSpec>, execution_id: &str, cancel: CancellationToken, progress: Progress) -> Result<ReviewOutcome> {
    if agents.is_empty() {
        return Err(AppError::Invalid("no AI provider configured for this review".into()));
    }
    let filter = FileFilter::new(&input.include_patterns, &input.exclude_patterns);
    let mut coverage: Vec<FileCoverage> = vec![];
    let mut included = vec![];
    let mut skipped_unchanged = 0usize;
    // Owned copy so `input` can be adjusted (effort) while the file list is borrowed.
    let diff_files = input.diff.files.clone();
    for f in &diff_files {
        if let Some(only) = &input.only_files {
            let touched = only.contains(f.path()) || f.old_path.as_ref().is_some_and(|o| only.contains(o));
            if !touched {
                skipped_unchanged += 1;
                coverage.push(FileCoverage { path: f.path().into(), analyzed: false, excluded: true, reason: Some("excluded: unchanged since last review".into()), additions: f.additions, deletions: f.deletions });
                continue;
            }
        }
        match filter.decide(f) {
            FilterDecision::Include => included.push(f),
            FilterDecision::Exclude(reason) => coverage.push(FileCoverage { path: f.path().into(), analyzed: false, excluded: true, reason: Some(format!("excluded: {reason}")), additions: f.additions, deletions: f.deletions }),
        }
    }
    if included.is_empty() {
        let unchanged_only = skipped_unchanged > 0 && skipped_unchanged == input.diff.files.len();
        return Ok(ReviewOutcome {
            meta: ExecutionMeta {
                prompt_names: input.prompts.iter().map(|(n, _)| n.clone()).collect(),
                incremental_from: input.incremental_from.clone(),
                skipped_unchanged_files: skipped_unchanged,
                ..Default::default()
            },
            summary: match (unchanged_only, input.lang == crate::i18n::Lang::Tr) {
                (true, true) => "Son incelemeden beri incelenecek dosyada değişiklik yok; yapay zekâ çağrılmadı.".into(),
                (true, false) => "No reviewable file changed since the last review; the AI was not called.".into(),
                (false, true) => "Dosya filtreleri uygulandıktan sonra incelenecek dosya kalmadı.".into(),
                (false, false) => "No reviewable files after applying file filters.".into(),
            },
            overall_risk: "none".into(),
            files: coverage,
            limitations: vec![if input.lang == crate::i18n::Lang::Tr { "Değişen tüm dosyalar filtrelerle hariç tutuldu, ikili dosya ya da barındırma platformu tarafından sağlanmadı.".into() } else { "All changed files were excluded by filters, binary, or not provided by the hosting platform.".into() }],
            ..Default::default()
        });
    }
    // Effort: decided once from the files that will actually be reviewed.
    let decision = decide(input.effort, &included);
    let mut input = input;
    input.intensity = decision.intensity;
    input.settings.intensity = serde_json::to_value(decision.intensity).ok().and_then(|v| v.as_str().map(String::from));
    // Never widen beyond what the profile allows: DiffOnly from the profile stays DiffOnly.
    if input.scope != ContextScope::DiffOnly {
        input.scope = decision.scope;
    }
    let params = CallParams { effort: decision.effort, max_output_tokens: decision.max_output_tokens };
    let mut agents = agents;
    if decision.effort == Effort::Low {
        if let (Some(light), Some(primary)) = (input.light_model.clone().filter(|m| !m.trim().is_empty()), agents.first_mut()) {
            primary.model = Some(light);
        }
    }
    // Separate prompt mode: one pass per (provider, prompt); findings are merged afterwards.
    if input.prompt_mode == PromptMode::Separate && input.prompts.len() > 1 {
        agents = agents
            .into_iter()
            .flat_map(|a| {
                input.prompts.iter().map(move |p| AgentSpec { prompts: Some(vec![p.clone()]), label: Some(p.0.clone()), ..a.clone() }).collect::<Vec<_>>()
            })
            .collect();
    }
    let rejected: HashSet<String> = input.rejected.iter().map(|(fp, _)| fp.clone()).collect();
    progress(format!("Reviewing {} files with {} agent(s)", included.len(), agents.len()));
    let input = &input;
    let runs = futures::future::join_all(agents.into_iter().map(|a| run_agent(a, input, &included, execution_id, params.clone(), &rejected, cancel.clone(), progress.clone()))).await;
    if cancel.is_cancelled() {
        return Err(AppError::Cancelled);
    }
    let successful: Vec<&AgentRun> = runs.iter().filter(|r| r.report.ok).collect();
    if successful.is_empty() {
        let errs: Vec<String> = runs.iter().filter_map(|r| r.report.error.clone().map(|e| format!("{}: {e}", r.report.provider_name))).collect();
        return Err(AppError::Ai(format!("all AI providers failed — {}", errs.join(" | "))));
    }
    let analyzed_any: BTreeSet<String> = successful.iter().flat_map(|r| r.analyzed.iter().cloned()).collect();
    let mut reasons: HashMap<String, String> = HashMap::new();
    for r in &runs {
        for (p, why) in &r.unanalyzed {
            reasons.entry(p.clone()).or_insert_with(|| why.clone());
        }
    }
    let mut partial = false;
    for f in &included {
        let p = f.path().to_string();
        let analyzed = analyzed_any.contains(&p);
        if !analyzed {
            partial = true;
        }
        coverage.push(FileCoverage { path: p.clone(), analyzed, excluded: false, reason: if analyzed { None } else { Some(reasons.get(&p).cloned().unwrap_or_else(|| "not analyzed".into())) }, additions: f.additions, deletions: f.deletions });
    }
    let multi = runs.len() > 1;
    let (findings, agreement) = if multi {
        let (m, s) = aggregate_agents(runs.iter().filter(|r| r.report.ok).map(|r| r.findings.clone()).collect());
        (m, Some(s))
    } else {
        (runs[0].findings.clone(), None)
    };
    let mut outcome = ReviewOutcome { findings, agreement, partial, ..Default::default() };
    let tr = input.lang == crate::i18n::Lang::Tr;
    let mut risk = "none".to_string();
    let mut summaries = vec![];
    for r in &runs {
        for o in &r.outputs {
            if risk_rank(&o.overall_risk) > risk_rank(&risk) {
                risk = o.overall_risk.clone();
            }
            outcome.general_recommendations.extend(o.general_recommendations.iter().cloned());
            outcome.test_suggestions.extend(o.test_suggestions.iter().cloned());
            outcome.limitations.extend(o.limitations.iter().map(|l| format!("{}: {l}", r.report.provider_name)));
            outcome.limitations.extend(o.parse_warnings.iter().map(|l| format!("{}: {l}", r.report.provider_name)));
        }
        if let Some(s) = &r.report.summary {
            summaries.push(if multi { format!("**{} ({})**: {s}", r.report.provider_name, r.report.model) } else { s.clone() });
        }
        if let Some(e) = &r.report.error {
            outcome.limitations.push(format!("{}: {e}", r.report.provider_name));
        }
        if r.report.discarded_count > 0 {
            outcome.limitations.push(if tr {
                format!("{}: {} bulgu doğrulamada elendi (geçersiz dosya/satır, eşikler)", r.report.provider_name, r.report.discarded_count)
            } else {
                format!("{}: {} finding(s) discarded by validation (invalid file/line, thresholds)", r.report.provider_name, r.report.discarded_count)
            });
        }
    }
    if let Some(a) = &outcome.agreement {
        summaries.push(if tr {
            format!(
                "Çoklu model: {} birleştirilmiş bulgu, {} bulgu birden fazla model tarafından raporlandı, {} önem derecesi anlaşmazlığı. Modellerin uzlaşması bir işarettir, kanıt değildir.",
                a.total, a.confirmed_by_multiple, a.severity_disagreements
            )
        } else {
            format!(
                "Multi-agent: {} merged findings, {} reported by more than one model, {} severity disagreements. Agreement is a signal, not proof.",
                a.total, a.confirmed_by_multiple, a.severity_disagreements
            )
        });
    }
    if partial {
        outcome.limitations.push(if tr { "Kısmi inceleme: bazı dosyalar analiz edilmedi (dosya kapsamına bakın).".into() } else { "Partial review: some files were not analyzed (see file coverage).".into() });
    }
    outcome.general_recommendations.dedup();
    outcome.test_suggestions.dedup();
    outcome.summary = summaries.join("\n\n");
    outcome.overall_risk = risk;
    outcome.files = coverage;
    outcome.meta = ExecutionMeta {
        effort: Some(decision.effort.as_str().into()),
        effort_reason: Some(decision.reason.clone()),
        prompt_names: input.prompts.iter().map(|(n, _)| n.clone()).collect(),
        prompt_mode: Some(input.prompt_mode),
        incremental_from: input.incremental_from.clone().filter(|_| skipped_unchanged > 0 || input.only_files.is_some()),
        skipped_unchanged_files: skipped_unchanged,
        used_project_memory: input.project_memory.as_deref().is_some_and(|m| !m.trim().is_empty()),
        estimated_input_tokens: runs.iter().map(|r| r.usage.estimated).sum(),
        input_tokens: runs.iter().fold(None, |acc, r| add(acc, r.usage.input)),
        output_tokens: runs.iter().fold(None, |acc, r| add(acc, r.usage.output)),
    };
    outcome.agent_reports = runs.into_iter().map(|r| r.report).collect();
    Ok(outcome)
}

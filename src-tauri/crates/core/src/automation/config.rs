//! Resolve the effective review configuration for one review of one project:
//! project overrides → profile (incl. branch/label/file-pattern rules) → global defaults.

use super::Services;
use crate::ai::{self, SharedAi};
use crate::database::{self, prompts, providers};
use crate::models::*;
use crate::security::locality::ensure_allowed;
use crate::util::sha256_hex;
use crate::{AppError, Result};
use globset::Glob;

#[derive(Clone)]
pub struct ResolvedConfig {
    pub settings: ProjectSettings,
    pub profile: Option<ReviewProfile>,
    pub providers: Vec<(AiProviderConfig, Option<String>)>,
    pub prompt: Option<Prompt>,
    /// Extra prompts applied together with `prompt`.
    pub extra_prompts: Vec<Prompt>,
    pub intensity: ReviewIntensity,
    pub scope: ContextScope,
    pub min_severity: Severity,
    pub min_confidence: f64,
    pub categories: Vec<String>,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub comment_format: Option<String>,
    /// Language for AI output and published comments.
    pub lang: crate::i18n::Lang,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReviewOverrides {
    pub profile_id: Option<String>,
    pub provider_ids: Vec<String>,
    pub model: Option<String>,
    pub prompt_id: Option<String>,
    /// Replaces the project's extra prompts for this review.
    pub extra_prompt_ids: Option<Vec<String>>,
    pub effort: Option<EffortSetting>,
    pub prompt_mode: Option<PromptMode>,
}

fn pick_profile_rule(settings: &ProjectSettings, req: Option<&ReviewRequest>, paths: &[String]) -> Option<String> {
    for r in &settings.review.profile_rules {
        let hit = match r.kind.as_str() {
            "target_branch" => req.map(|q| q.target_branch == r.value).unwrap_or(false),
            "label" => req.map(|q| q.labels.iter().any(|l| l.eq_ignore_ascii_case(&r.value))).unwrap_or(false),
            "file_pattern" => Glob::new(&r.value).ok().map(|g| g.compile_matcher()).map(|m| paths.iter().any(|p| m.is_match(p))).unwrap_or(false),
            _ => false,
        };
        if hit {
            return Some(r.profile_id.clone());
        }
    }
    None
}

pub async fn resolve(s: &Services, project_id: &str, req: Option<&ReviewRequest>, paths: &[String], ov: &ReviewOverrides) -> Result<ResolvedConfig> {
    let mut settings = database::projects::get_settings(&s.db, project_id).await?;
    if let Some(ids) = &ov.extra_prompt_ids {
        settings.review.extra_prompt_ids = ids.clone();
    }
    if let Some(e) = ov.effort {
        settings.review.effort = e;
    }
    if let Some(m) = ov.prompt_mode {
        settings.review.prompt_mode = m;
    }
    let app = database::settings::get(&s.db).await?;
    let lang = crate::i18n::Lang::parse(settings.review.language.as_deref().filter(|l| !l.is_empty()).unwrap_or(&app.language));
    let profile_id = ov.profile_id.clone().or_else(|| pick_profile_rule(&settings, req, paths)).or(settings.review.profile_id.clone());
    let profile = match profile_id {
        Some(id) => prompts::get_profile(&s.db, &id).await.ok(),
        None => None,
    };

    // Providers: explicit overrides > project > profile > global default. Multi-agent adds extras.
    let mut ids: Vec<String> = ov.provider_ids.clone();
    if ids.is_empty() {
        if let Some(p) = settings.review.provider_id.clone().or(profile.as_ref().and_then(|p| p.provider_id.clone())) {
            ids.push(p);
        }
        if settings.review.multi_agent_enabled {
            for extra in &settings.review.additional_provider_ids {
                if !ids.contains(extra) {
                    ids.push(extra.clone());
                }
            }
        }
    }
    let mut provider_cfgs = vec![];
    if ids.is_empty() {
        match providers::get_default(&s.db, &s.vault).await? {
            Some(p) => provider_cfgs.push(p),
            None => return Err(AppError::Invalid("no AI provider configured — add one in AI Management".into())),
        }
    } else {
        for id in &ids {
            provider_cfgs.push(providers::get(&s.db, &s.vault, id).await?);
        }
    }
    let primary_model = ov.model.clone().or(settings.review.model.clone()).or(profile.as_ref().and_then(|p| p.model.clone()));
    let providers: Vec<(AiProviderConfig, Option<String>)> = provider_cfgs
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let m = if i == 0 { primary_model.clone().or(p.model.clone()) } else { p.model.clone() };
            (p, m)
        })
        .collect();

    let prompt_id = ov.prompt_id.clone().or(settings.review.prompt_id.clone()).or(profile.as_ref().and_then(|p| p.prompt_id.clone()));
    let prompt = match prompt_id {
        Some(id) => Some(prompts::get(&s.db, &id).await?),
        None => prompts::get_default(&s.db).await?,
    };
    let mut extra_prompts = vec![];
    for id in &settings.review.extra_prompt_ids {
        if prompt.as_ref().is_some_and(|p| &p.id == id) {
            continue;
        }
        if let Ok(p) = prompts::get(&s.db, id).await {
            if p.enabled {
                extra_prompts.push(p);
            }
        }
    }
    let mut exclude = settings.review.excluded_patterns.clone();
    if let Some(p) = &profile {
        exclude.extend(p.excluded_files.iter().cloned());
    }
    let mut categories = settings.review.categories.clone();
    if categories.is_empty() {
        if let Some(p) = &profile {
            categories = p.categories.clone();
        }
    }
    Ok(ResolvedConfig {
        intensity: settings.review.intensity.or(profile.as_ref().map(|p| p.intensity)).unwrap_or_default(),
        scope: profile.as_ref().map(|p| p.context_scope).unwrap_or_default(),
        min_severity: settings.review.min_severity.or(profile.as_ref().map(|p| p.min_severity)).unwrap_or(Severity::Low),
        min_confidence: settings.review.min_confidence.or(profile.as_ref().map(|p| p.min_confidence)).unwrap_or(0.6),
        include: settings.review.included_patterns.clone(),
        comment_format: profile.as_ref().and_then(|p| p.comment_format.clone()),
        lang,
        extra_prompts,
        categories,
        exclude,
        prompt,
        profile,
        providers,
        settings,
    })
}

impl ResolvedConfig {
    /// Build provider adapters after enforcing privacy mode and consent.
    pub async fn build_agents(&self, s: &Services) -> Result<Vec<crate::review::engine::AgentSpec>> {
        let app = database::settings::get(&s.db).await?;
        let mut out = vec![];
        for (cfg, model) in &self.providers {
            if !cfg.enabled {
                return Err(AppError::Invalid(format!("AI provider \"{}\" is disabled", cfg.name)));
            }
            ensure_allowed(cfg, &app)?;
            let key = providers::api_key(&s.db, &s.vault, &cfg.id).await?;
            let provider: SharedAi = ai::build(cfg.clone(), key)?;
            out.push(crate::review::engine::AgentSpec::new(provider, model.clone()));
        }
        Ok(out)
    }

    pub fn prompt_version_label(&self) -> Option<String> {
        let all: Vec<String> = self.prompt.iter().chain(self.extra_prompts.iter()).map(|p| format!("{}@{}", p.id, p.version)).collect();
        (!all.is_empty()).then(|| all.join("+"))
    }

    /// (name, content) of every prompt applied in this review, main prompt first.
    pub fn prompt_pairs(&self) -> Vec<(String, String)> {
        self.prompt.iter().chain(self.extra_prompts.iter()).map(|p| (p.name.clone(), p.content.clone())).collect()
    }

    /// Review fingerprint (spec §11.6): same request + head + effective configuration.
    pub fn fingerprint(&self, platform: Platform, connection_id: Option<&str>, project_id: &str, number: u64, head_sha: &str) -> String {
        let providers: Vec<String> = self.providers.iter().map(|(p, m)| format!("{}:{}", p.id, m.clone().unwrap_or_default())).collect();
        let relevant = serde_json::json!({
            "sev": self.min_severity, "conf": self.min_confidence, "cat": self.categories, "inc": self.include, "exc": self.exclude,
            "int": self.intensity, "scope": self.scope, "lang": self.lang,
            "rules": sha256_hex(&self.settings.review.project_rules), "effort": self.settings.review.effort,
            "mode": self.settings.review.prompt_mode, "light": self.settings.review.light_model,
        });
        sha256_hex(&format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}",
            platform.as_str(),
            connection_id.unwrap_or(""),
            project_id,
            number,
            head_sha,
            self.profile.as_ref().map(|p| format!("{}@{}", p.id, p.version)).unwrap_or_default(),
            self.prompt_version_label().unwrap_or_default(),
            providers.join(","),
            relevant
        ))
    }
}

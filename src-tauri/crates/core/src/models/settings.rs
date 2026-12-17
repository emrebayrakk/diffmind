use super::{Platform, Severity};
use serde::{Deserialize, Serialize};

// ───────────────────────────── Project settings ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ReviewIntensity {
    Light,
    #[default]
    Standard,
    Deep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ContextScope {
    /// Only the diff hunks.
    DiffOnly,
    /// Diff plus a window of surrounding lines from the head version of each file.
    #[default]
    Surrounding,
    /// Whole file content when it fits the budget.
    FullFile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReviewConfig {
    pub enabled: bool,
    pub profile_id: Option<String>,
    /// Overrides for the profile (None = use profile value).
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub prompt_id: Option<String>,
    pub intensity: Option<ReviewIntensity>,
    pub min_severity: Option<Severity>,
    pub min_confidence: Option<f64>,
    pub categories: Vec<String>,
    pub included_patterns: Vec<String>,
    pub excluded_patterns: Vec<String>,
    /// Additional AI providers for multi-agent review (empty = single agent).
    pub additional_provider_ids: Vec<String>,
    pub multi_agent_enabled: bool,
    pub max_concurrent_reviews: u32,
    /// Language for AI output and published comments (None = application language).
    pub language: Option<String>,
    /// Profile overrides selected by target branch / label / file pattern.
    pub profile_rules: Vec<ProfileRule>,
    /// Team rules and conventions for this project, added to every review prompt.
    pub project_rules: String,
    /// Extra prompts applied in addition to the main prompt.
    pub extra_prompt_ids: Vec<String>,
    /// How several prompts are applied.
    pub prompt_mode: PromptMode,
    /// Review effort; `Auto` picks it from the size and risk of each change.
    pub effort: EffortSetting,
    /// Cheaper model used for low-effort reviews of the primary provider (None = same model).
    pub light_model: Option<String>,
    /// On new commits, review only files changed since the last completed review.
    pub incremental: bool,
    /// Add the cached project structure summary to prompts.
    pub use_project_memory: bool,
    /// Tell the model about previously rejected findings and drop exact repeats.
    pub remember_rejections: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PromptMode {
    /// All prompts merged into one pass (fewest tokens).
    #[default]
    Combined,
    /// One pass per prompt; findings merged afterwards (more thorough, more tokens).
    Separate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EffortSetting {
    #[default]
    Auto,
    Low,
    Medium,
    High,
}

impl Default for ReviewConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            profile_id: None,
            provider_id: None,
            model: None,
            prompt_id: None,
            intensity: None,
            min_severity: None,
            min_confidence: None,
            categories: vec![],
            included_patterns: vec![],
            excluded_patterns: vec![],
            additional_provider_ids: vec![],
            multi_agent_enabled: false,
            max_concurrent_reviews: 1,
            language: None,
            profile_rules: vec![],
            project_rules: String::new(),
            extra_prompt_ids: vec![],
            prompt_mode: PromptMode::Combined,
            effort: EffortSetting::Auto,
            light_model: None,
            incremental: true,
            use_project_memory: true,
            remember_rejections: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileRule {
    /// target_branch | label | file_pattern
    pub kind: String,
    pub value: String,
    pub profile_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TriggerConfig {
    pub on_opened: bool,
    pub on_new_commits: bool,
    pub on_reopened: bool,
    pub on_ready_for_review: bool,
    pub on_label_added: bool,
    pub trigger_labels: Vec<String>,
    pub on_target_branch_changed: bool,
    /// Treat requests already open at the first synchronization as "new".
    pub review_existing_on_first_sync: bool,
}

impl Default for TriggerConfig {
    fn default() -> Self {
        Self {
            on_opened: true,
            on_new_commits: true,
            on_reopened: true,
            on_ready_for_review: true,
            on_label_added: false,
            trigger_labels: vec![],
            on_target_branch_changed: false,
            review_existing_on_first_sync: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AutomationRules {
    /// Automatic analysis. Off until the user explicitly enables it for the project.
    pub enabled: bool,
    pub paused: bool,
    pub poll_interval_minutes: u32,
    pub triggers: TriggerConfig,
    pub ignore_drafts: bool,
    pub ignore_bots: bool,
    pub ignored_authors: Vec<String>,
    pub ignored_labels: Vec<String>,
    pub required_labels: Vec<String>,
    pub allowed_target_branches: Vec<String>,
    pub excluded_target_branches: Vec<String>,
    pub excluded_source_branches: Vec<String>,
    pub min_changed_lines: Option<u32>,
    pub max_changed_lines: Option<u32>,
    /// Re-review when new commits arrive on an already reviewed request.
    pub auto_rereview: bool,
}

impl Default for AutomationRules {
    fn default() -> Self {
        Self {
            enabled: false,
            paused: false,
            poll_interval_minutes: 5,
            triggers: TriggerConfig::default(),
            ignore_drafts: true,
            ignore_bots: true,
            ignored_authors: vec![],
            ignored_labels: vec![],
            required_labels: vec![],
            allowed_target_branches: vec![],
            excluded_target_branches: vec![],
            excluded_source_branches: vec![],
            min_changed_lines: None,
            max_changed_lines: Some(5000),
            auto_rereview: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PublishMode {
    #[default]
    Manual,
    Selective,
    FullAuto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeverityAction {
    Publish,
    RequireApproval,
    DoNotPublish,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PublishingPolicy {
    pub mode: PublishMode,
    pub min_confidence: f64,
    /// Selective mode: action per severity.
    pub critical: SeverityAction,
    pub high: SeverityAction,
    pub medium: SeverityAction,
    pub low: SeverityAction,
    pub informational: SeverityAction,
    /// Full-auto mode: severities allowed to be published automatically.
    pub allowed_severities: Vec<Severity>,
    pub max_comments: u32,
    pub publish_summary: bool,
    /// Automatic modes: when nothing is published and nothing needs approval, post a
    /// "reviewed, no issues found" comment so the PR shows it was reviewed.
    pub post_clean_result: bool,
    /// Explicit acknowledgement required to activate any automatic publishing.
    pub auto_publish_acknowledged: bool,
}

impl Default for PublishingPolicy {
    fn default() -> Self {
        Self {
            mode: PublishMode::Manual,
            min_confidence: 0.8,
            critical: SeverityAction::Publish,
            high: SeverityAction::Publish,
            medium: SeverityAction::RequireApproval,
            low: SeverityAction::DoNotPublish,
            informational: SeverityAction::DoNotPublish,
            allowed_severities: vec![Severity::Critical, Severity::High],
            max_comments: 15,
            publish_summary: true,
            post_clean_result: true,
            auto_publish_acknowledged: false,
        }
    }
}

impl PublishingPolicy {
    pub fn action_for(&self, s: Severity) -> SeverityAction {
        match s {
            Severity::Critical => self.critical,
            Severity::High => self.high,
            Severity::Medium => self.medium,
            Severity::Low => self.low,
            Severity::Informational => self.informational,
        }
    }
}

/// Complete per-project configuration. Stored as one JSON document per project so that
/// editing one project can never affect another.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ProjectSettings {
    pub review: ReviewConfig,
    pub automation: AutomationRules,
    pub publishing: PublishingPolicy,
}

// ───────────────────────────── Review profiles ─────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewProfile {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub prompt_id: Option<String>,
    pub categories: Vec<String>,
    pub min_severity: Severity,
    pub min_confidence: f64,
    pub intensity: ReviewIntensity,
    pub context_scope: ContextScope,
    pub excluded_files: Vec<String>,
    pub instructions: Option<String>,
    /// Markdown template for published comments. Variables: {{SEVERITY}} {{TITLE}} {{DESCRIPTION}}
    /// {{IMPACT}} {{RECOMMENDATION}} {{CONFIDENCE}} {{CATEGORY}}
    pub comment_format: Option<String>,
    pub version: i64,
    pub created_at: String,
    pub updated_at: String,
}

// ───────────────────────────── AI providers ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    ClaudeCode,
    GeminiCli,
    CodexCli,
    GenericCli,
    Openai,
    Anthropic,
    Gemini,
    OpenaiCompatible,
    Ollama,
    LmStudio,
    LocalEndpoint,
}

impl ProviderKind {
    pub fn category(&self) -> &'static str {
        match self {
            ProviderKind::ClaudeCode
            | ProviderKind::GeminiCli
            | ProviderKind::CodexCli
            | ProviderKind::GenericCli => "cli",
            ProviderKind::Openai
            | ProviderKind::Anthropic
            | ProviderKind::Gemini
            | ProviderKind::OpenaiCompatible => "api",
            ProviderKind::Ollama | ProviderKind::LmStudio | ProviderKind::LocalEndpoint => "local",
        }
    }
    pub fn needs_api_key(&self) -> bool {
        matches!(
            self,
            ProviderKind::Openai | ProviderKind::Anthropic | ProviderKind::Gemini
        )
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            ProviderKind::ClaudeCode => "claude_code",
            ProviderKind::GeminiCli => "gemini_cli",
            ProviderKind::CodexCli => "codex_cli",
            ProviderKind::GenericCli => "generic_cli",
            ProviderKind::Openai => "openai",
            ProviderKind::Anthropic => "anthropic",
            ProviderKind::Gemini => "gemini",
            ProviderKind::OpenaiCompatible => "openai_compatible",
            ProviderKind::Ollama => "ollama",
            ProviderKind::LmStudio => "lm_studio",
            ProviderKind::LocalEndpoint => "local_endpoint",
        }
    }
    pub fn parse(s: &str) -> crate::Result<Self> {
        serde_json::from_value(serde_json::Value::String(s.to_string()))
            .map_err(|_| crate::AppError::Invalid(format!("unknown provider kind {s}")))
    }
}

/// Where inference actually happens. Only `Local` is allowed in Strict Local Inference Mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Locality {
    /// Endpoint verified to be a loopback address on this machine.
    Local,
    /// Code context is sent to a remote service.
    Remote,
    /// Could not be verified (e.g. LAN host, or a custom CLI) → treated as remote.
    Unverified,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct GenericCliConfig {
    pub executable: String,
    /// Arguments for a review run. Placeholders: {{MODEL}}, {{INPUT_FILE}}.
    pub args: Vec<String>,
    pub version_args: Vec<String>,
    pub auth_status_args: Vec<String>,
    /// stdin | file
    pub input_strategy: String,
    /// text | json
    pub output_format: String,
    /// For json output: dot path of the field holding the model's text (e.g. "result").
    pub output_field: Option<String>,
    /// Extra environment variables passed to the process (non-secret).
    pub env: Vec<(String, String)>,
    pub working_directory: Option<String>,
    /// User acknowledged this CLI may send data to a remote service and may use tools.
    pub remote_acknowledged: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ProviderOptions {
    pub temperature: Option<f64>,
    pub max_output_tokens: Option<u32>,
    pub timeout_secs: Option<u64>,
    pub context_window: Option<u32>,
    pub custom_headers: Vec<(String, String)>,
    /// CLI executable override (otherwise auto-detected on PATH).
    pub executable_path: Option<String>,
    pub generic: Option<GenericCliConfig>,
    /// API providers: send the provider's effort/reasoning parameter (only for models that accept it).
    pub send_effort: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderConfig {
    pub id: String,
    pub name: String,
    pub kind: ProviderKind,
    pub endpoint: Option<String>,
    pub model: Option<String>,
    pub options: ProviderOptions,
    pub enabled: bool,
    pub is_default: bool,
    pub has_credential: bool,
    pub locality: Locality,
    pub created_at: String,
    pub updated_at: String,
}

// ───────────────────────────── Prompts ─────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prompt {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub content: String,
    pub language_filters: Vec<String>,
    pub categories: Vec<String>,
    pub severity_filters: Vec<Severity>,
    pub enabled: bool,
    pub is_default: bool,
    pub builtin: bool,
    pub version: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptVersion {
    pub prompt_id: String,
    pub version: i64,
    pub content: String,
    pub created_at: String,
}

// ───────────────────────────── App settings ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PrivacyMode {
    /// Only loopback-verified local inference engines.
    StrictLocal,
    /// Local CLIs + local engines allowed; remote APIs need consent.
    #[default]
    Standard,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    /// UI and default review language ("tr" or "en").
    pub language: String,
    pub theme: String,
    pub privacy_mode: PrivacyMode,
    pub automation_paused: bool,
    pub global_max_concurrent: u32,
    pub run_in_background: bool,
    pub launch_at_startup: bool,
    pub default_poll_interval_minutes: u32,
    pub cache_source_code: bool,
    pub log_prompts: bool,
    /// Provider ids for which the user consented to send source code to a remote service.
    pub remote_consents: Vec<String>,
    pub max_chunks_per_review: u32,
    pub onboarding_completed: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: "tr".into(),
            theme: "dark".into(),
            privacy_mode: PrivacyMode::Standard,
            automation_paused: false,
            global_max_concurrent: 2,
            run_in_background: true,
            launch_at_startup: false,
            default_poll_interval_minutes: 5,
            cache_source_code: true,
            log_prompts: false,
            remote_consents: vec![],
            max_chunks_per_review: 8,
            onboarding_completed: false,
        }
    }
}

// ───────────────────────────── Jobs & executions ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Pending,
    Fetching,
    Preparing,
    Analyzing,
    Validating,
    AwaitingApproval,
    Publishing,
    Completed,
    PartiallyCompleted,
    Skipped,
    Failed,
    Cancelled,
}

impl JobStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            JobStatus::Pending => "pending",
            JobStatus::Fetching => "fetching",
            JobStatus::Preparing => "preparing",
            JobStatus::Analyzing => "analyzing",
            JobStatus::Validating => "validating",
            JobStatus::AwaitingApproval => "awaiting_approval",
            JobStatus::Publishing => "publishing",
            JobStatus::Completed => "completed",
            JobStatus::PartiallyCompleted => "partially_completed",
            JobStatus::Skipped => "skipped",
            JobStatus::Failed => "failed",
            JobStatus::Cancelled => "cancelled",
        }
    }
    pub fn parse(s: &str) -> Self {
        serde_json::from_value(serde_json::Value::String(s.to_string())).unwrap_or(JobStatus::Failed)
    }
    pub fn is_running(&self) -> bool {
        matches!(
            self,
            JobStatus::Fetching
                | JobStatus::Preparing
                | JobStatus::Analyzing
                | JobStatus::Validating
                | JobStatus::Publishing
        )
    }
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            JobStatus::Completed
                | JobStatus::PartiallyCompleted
                | JobStatus::Skipped
                | JobStatus::Failed
                | JobStatus::Cancelled
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerType {
    Opened,
    Reopened,
    NewCommits,
    ReadyForReview,
    LabelAdded,
    TargetBranchChanged,
    Manual,
}

impl TriggerType {
    pub fn as_str(&self) -> &'static str {
        match self {
            TriggerType::Opened => "opened",
            TriggerType::Reopened => "reopened",
            TriggerType::NewCommits => "new_commits",
            TriggerType::ReadyForReview => "ready_for_review",
            TriggerType::LabelAdded => "label_added",
            TriggerType::TargetBranchChanged => "target_branch_changed",
            TriggerType::Manual => "manual",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationJob {
    pub id: String,
    pub project_id: String,
    pub project_name: Option<String>,
    pub platform: Platform,
    pub request_id: String,
    pub request_number: u64,
    pub request_title: Option<String>,
    pub head_sha: String,
    pub base_sha: Option<String>,
    pub trigger: String,
    pub profile_id: Option<String>,
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub prompt_version: Option<String>,
    pub fingerprint: String,
    pub status: JobStatus,
    pub priority: i64,
    pub created_at: String,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub failure_reason: Option<String>,
    pub execution_id: Option<String>,
    pub logs: Vec<JobLogEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobLogEntry {
    pub ts: String,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileCoverage {
    pub path: String,
    pub analyzed: bool,
    /// Intentionally skipped by filters (not a failure). Derived when read.
    #[serde(default)]
    pub excluded: bool,
    pub reason: Option<String>,
    pub additions: u32,
    pub deletions: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewExecution {
    pub id: String,
    pub job_id: Option<String>,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub request_number: Option<u64>,
    pub request_title: Option<String>,
    pub source: String,
    pub provider_ids: Vec<String>,
    pub models: Vec<String>,
    pub prompt_id: Option<String>,
    pub prompt_version: Option<i64>,
    pub profile_id: Option<String>,
    pub status: String,
    pub summary: Option<String>,
    pub overall_risk: Option<String>,
    pub head_sha: Option<String>,
    pub base_sha: Option<String>,
    pub start_sha: Option<String>,
    pub files: Vec<FileCoverage>,
    pub limitations: Vec<String>,
    pub general_recommendations: Vec<String>,
    pub test_suggestions: Vec<String>,
    pub agent_reports: Vec<AgentReport>,
    pub meta: ExecutionMeta,
    pub error: Option<String>,
    pub started_at: String,
    pub completed_at: Option<String>,
    pub finding_count: i64,
}

/// Per-provider outcome inside a (possibly multi-agent) execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentReport {
    pub provider_id: String,
    pub provider_name: String,
    pub model: String,
    pub ok: bool,
    pub finding_count: usize,
    pub discarded_count: usize,
    pub summary: Option<String>,
    pub error: Option<String>,
    pub duration_ms: u64,
    /// Prompt label when prompts run as separate passes.
    #[serde(default)]
    pub prompt_label: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    /// Estimated prompt tokens sent (≈ characters / 4), including repair retries.
    #[serde(default)]
    pub estimated_input_tokens: u64,
    /// Actual usage when the provider reports it.
    #[serde(default)]
    pub input_tokens: Option<u64>,
    #[serde(default)]
    pub output_tokens: Option<u64>,
}

/// Cost-related metadata of one execution.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ExecutionMeta {
    pub effort: Option<String>,
    pub effort_reason: Option<String>,
    pub prompt_names: Vec<String>,
    pub prompt_mode: Option<PromptMode>,
    /// Head SHA of the previous review when only changed files were re-reviewed.
    pub incremental_from: Option<String>,
    pub skipped_unchanged_files: usize,
    pub used_project_memory: bool,
    pub estimated_input_tokens: u64,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

# DiffMind — Architecture

DiffMind is a local-first desktop application (Tauri 2 + Rust core + React/Vite/JavaScript UI).
There is no DiffMind backend, no telemetry and no remote configuration. The only network
traffic is (a) to the code-hosting servers the user connects (GitHub / GitLab) and (b) to the
AI providers the user configures — and (b) is gated by privacy mode and explicit consent.

## 1. Crates and layers

```
diffmind/
├── src/                      React UI (JavaScript only) — talks to Rust exclusively via Tauri IPC
├── src-tauri/                Tauri app crate "diffmind" (thin shell)
│   ├── src/commands/*.rs     IPC commands — validate input, call core services, never return secrets
│   ├── src/state.rs          AppState (db pool, vault, engine handles)
│   ├── src/tray.rs           System tray + background mode
│   └── crates/core/          "diffmind-core" — ALL domain logic, no Tauri dependency
│       ├── src/models/       Domain models (normalized, platform-independent)
│       ├── src/database/     SQLite (sqlx), migrations, repositories
│       ├── src/security/     Vault (OS keyring), log/secret redaction, locality checks
│       ├── src/diff/         Unified-diff parser, line mapper, file filter, chunker
│       ├── src/hosting/      CodeHostingProvider trait + GitHub + GitLab adapters
│       ├── src/ai/           AiProvider trait + API, local and CLI adapters
│       ├── src/process/      Safe process manager (no shell, timeouts, cancellation, tree kill)
│       ├── src/prompt/       Built-in prompts, variables, layered composition
│       ├── src/review/       Output parsing, validation, dedup, multi-agent aggregation, engine
│       ├── src/automation/   Rule evaluation, event detection, fingerprints, queue, scheduler
│       ├── src/publishing/   Publishing policies, stale-SHA guard, duplicate-comment guard
│       └── src/localrepo/    Local Git repositories via git2 (read-only)
```

Keeping all logic in `diffmind-core` means it is unit/integration-testable without a WebView,
and the Review Engine has no knowledge of GitHub/GitLab APIs (it only sees `ParsedDiff`,
`ReviewRequest` and `LineMapping`).

## 2. Module dependencies

```
commands ──► automation ──► review ──► ai ──► process
    │            │            │        └────► security (locality)
    │            │            ├──► prompt
    │            │            └──► diff (parser, mapper, chunker, filter)
    │            ├──► hosting (trait objects only)
    │            └──► publishing ──► hosting, diff::mapper
    └──► database, security::vault
```
Rules: `review` never imports `hosting::github|gitlab`. `hosting` never imports `ai`.
Credentials are only read inside `security::vault` and passed into adapter constructors.

## 3. Domain models (core/src/models)

| Model | Purpose |
|---|---|
| `Connection` | Hosting account: platform, base URL, username, `credential_ref` (never the token) |
| `Project` | Repository identity = (platform, connection_id, remote_id). Local repos use platform `local` |
| `ProjectSettings` | Review config, automation rules, triggers, publishing policy, filters (JSON, per project) |
| `ReviewProfile` | Reusable provider/model/prompt/categories/thresholds; versioned |
| `AiProviderConfig` | Provider kind (cli/api/local), endpoint, model, `credential_ref`, locality |
| `Prompt` / `PromptVersion` | Custom + built-in prompts, every edit creates a version |
| `ReviewRequest` | Normalized PR/MR (number, SHAs incl. GitLab `start_sha`, branches, draft, labels…) |
| `ParsedDiff` / `DiffFile` / `Hunk` / `DiffLine` | Parsed unified diff with old/new line numbers |
| `LineMapping` | Validated inline position (GitHub: path/line/side/start_line; GitLab: base/start/head SHA, old/new path, old/new line) |
| `AutomationJob` | Durable queue entry with fingerprint, status, trigger, priority |
| `ReviewExecution` | One review run (per provider in multi-agent), analyzed/unanalyzed files |
| `Finding` | Validated finding + mapping + user decision + publish status |
| `PublishedComment` | Audit record of every publish attempt (remote id, body hash, status) |

## 4. Database relationships (SQLite, `migrations/`)

```
connections 1─* projects 1─1 project_settings
                   │ 1─1 automation_rules
                   │ 1─1 sync_checkpoints
                   │ 1─* review_requests 1─* review_executions 1─* review_files
                   │                            │ 1─* findings 1─* published_comments
                   │ 1─* automation_jobs ─────────┘ (execution.job_id)
review_profiles *─1 ai_providers,  review_profiles *─1 prompts 1─* prompt_versions
ai_providers 1─* ai_models
app_settings (key/value), audit_log
review_statistics = SQL VIEW over executions/findings
```
`automation_jobs.fingerprint` has a partial UNIQUE index for active/completed jobs, giving
idempotent enqueueing (no concurrent duplicates, no automatic re-review of the same config+SHA).
Credentials are never stored in SQLite: columns hold only `credential_ref` keys for the OS vault.

## 5. Provider interfaces

```rust
#[async_trait]
pub trait CodeHostingProvider: Send + Sync {
    async fn test_connection(&self) -> Result<ConnectionStatus>;
    async fn list_repositories(&self, filter: &RepositoryFilter) -> Result<Vec<RemoteRepository>>;
    async fn list_review_requests(&self, repo: &RepoRef, filter: &ReviewRequestQuery) -> Result<Vec<ReviewRequest>>;
    async fn get_review_request(&self, repo: &RepoRef, number: u64) -> Result<ReviewRequest>;
    async fn get_diff(&self, repo: &RepoRef, req: &ReviewRequest) -> Result<ParsedDiff>;
    async fn get_file_content(&self, repo: &RepoRef, path: &str, git_ref: &str) -> Result<Option<String>>;
    async fn get_existing_comments(&self, repo: &RepoRef, number: u64) -> Result<Vec<ExistingComment>>;
    async fn publish_review(&self, repo: &RepoRef, req: &PublishReviewRequest) -> Result<PublishReviewResponse>;
}

#[async_trait]
pub trait AiProvider: Send + Sync {
    fn info(&self) -> ProviderInfo;            // kind, model, locality
    async fn status(&self) -> Result<ProviderStatus>;
    async fn list_models(&self) -> Result<Vec<String>>;
    async fn complete(&self, req: &AiRequest, cancel: CancellationToken) -> Result<AiResponse>;
}
```

## 6. Automation workflow

1. Scheduler ticks every 15 s; each project with automation enabled & not paused is polled
   when `now ≥ last_poll + interval` (2/5/10/15/30 min or custom).
2. Poll lists open PRs/MRs (GitHub: ETag conditional request; GitLab: `updated_after` checkpoint).
3. Event detection compares the new snapshot with the stored `review_requests` row:
   opened, reopened, new head SHA, draft→ready, label added, target branch changed.
   The first sync of a project is a baseline (no events) unless "review existing" is enabled.
4. Rules evaluated (drafts, bots, authors, labels, branches, size thresholds, file patterns).
5. Job inserted with a fingerprint (`INSERT … ON CONFLICT DO NOTHING`).
6. Worker pool (global + per-project semaphores) runs: Fetching → Preparing → Analyzing →
   Validating → (Awaiting Approval | Publishing) → Completed / Partially Completed.
7. On restart: in-flight jobs return to Pending; `Publishing` jobs go to Awaiting Approval.
   Nothing is ever auto-published after a restart.

## 7. Security boundaries

| Boundary | Enforcement |
|---|---|
| UI ↔ Rust | UI never receives tokens/API keys; commands return `has_credential: bool` only |
| Secrets at rest | OS credential store (`keyring`: Windows Credential Manager, macOS Keychain, Secret Service) |
| Repository content → AI | Wrapped in `<untrusted_*>` blocks; immutable safety preamble; repo instruction files are never treated as instructions |
| AI output | Untrusted data: strict schema parse, file/line validation against the diff, no actions executed |
| CLI agents | Native process spawn (no shell), env cleared to an allowlist, empty temp working directory, tools disabled (`--tools ""`, MCP disabled, read-only sandbox for Codex), prompt via stdin, timeout + process-tree kill |
| Privacy modes | Strict Local: only loopback-verified endpoints; CLI agents & remote APIs blocked. Remote use requires per-provider consent stored locally and checked in Rust before any request |
| Publishing | Default Manual; auto policies require explicit opt-in; stale-SHA check before publish; never approve/merge; duplicate-comment hash guard; per-comment audit |
| Logs | Redaction of token patterns; no source code or prompts logged |

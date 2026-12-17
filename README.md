# DiffMind

**Local AI-powered code review for GitHub pull requests and GitLab merge requests.**

DiffMind is a desktop app (Tauri 2 + Rust + React/JavaScript). It runs entirely on your computer.
There is no DiffMind server, no account and no telemetry. You connect your own GitHub/GitLab
accounts and your own AI tools: Claude Code, Gemini CLI, Codex CLI, OpenAI, Anthropic,
Gemini API, OpenAI-compatible servers, Ollama or LM Studio. Then you configure, per repository,
how reviews run and whether comments are published.

## Features

| Area | What works |
|---|---|
| Hosting | GitHub.com, GitHub Enterprise Server, GitLab.com, self-managed GitLab. PAT auth stored in the OS credential store. Repo/project listing, PR/MR listing with filters, diff retrieval, existing comments/discussions |
| AI providers | Claude Code CLI, Gemini CLI, Codex CLI, custom CLI, OpenAI, Anthropic, Gemini API, OpenAI-compatible, Ollama, LM Studio, generic local endpoint. Detection, status/auth checks, model listing |
| Review engine | Unified-diff parser, file filters, head-file context extraction, token-aware chunking (file → hunk), strict JSON parsing with bounded repair retries, validation of every finding against the real diff, evidence verification, dedup, multi-agent aggregation |
| Line mapping | Independent Rust mapper: GitHub `path/line/side/start_line`, GitLab `base/start/head SHA + old/new path + old/new line`. Unmappable findings become general comments and are never forced inline |
| Projects | Per-project provider, model, prompt, profile, categories, thresholds, include/exclude globs, branch/label/file-pattern profile rules, multi-agent |
| Automation | Local polling (ETag on GitHub), event detection (opened, reopened, new commits, ready for review, label added, target branch changed), rule evaluation before any AI call, durable SQLite queue with fingerprint idempotency, global and per-project concurrency, pause/resume, retry, cancel, priority, logs, crash recovery |
| Publishing | Manual (default), selective auto-publish, full auto-publish (explicit acknowledgement required). Always `COMMENT`, never approve/merge. Stale-SHA check, duplicate prevention, per-comment status, audit log |
| Privacy | Strict Local Inference mode (only loopback-verified endpoints). Per-provider remote consent enforced in Rust. Credentials never reach the UI, the DB or the logs |
| Local repos | Uncommitted, staged, single commit, branch-vs-branch review via libgit2 (read-only). Works offline with a local model |
| Language | Turkish (default) and English. The selected language is used for the UI **and** for AI output: findings, summaries and the comments published to MRs/PRs. Each project can override its review/comment language |
| UI | Dark/light themes, three-panel review workspace, unified/split diff with syntax highlighting, inline findings, keyboard shortcuts, command palette, automation center, prompt editor with versions and layered preview |

## Requirements

* Rust (stable) and Node.js 20+
* Windows: WebView2 (preinstalled on Windows 10/11) and MSVC build tools
* macOS: Xcode command line tools
* Linux: the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) (webkit2gtk, libsecret)

## Run, test, build

```powershell
npm install
npm run tauri dev
```

```powershell
npm test
```

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --workspace
```

```powershell
npm run tauri build
```

The installer is written to `src-tauri/target/release/bundle/`.

## First use

1. **Settings → Connections**: add GitHub or GitLab (server URL + personal access token).
   * GitHub fine-grained PAT: Metadata (read), Contents (read), Pull requests (read & write; write only to publish).
   * GitLab: `read_api` to review, `api` to publish.
2. **AI management**: add a provider. CLIs use your existing login (`claude`, `gemini`, `codex` must be on PATH).
   For fully private reviews use Ollama or LM Studio on `localhost` and enable *Strict Local Inference* in Settings → Privacy.
3. **Projects → Import repositories**, then open a project to set its provider, prompt, profile, rules,
   automation and publishing policy. Each project's settings are stored separately.
4. Open a pull/merge request and click **Start AI review**, or enable automation so new requests are reviewed automatically.
5. In the review workspace, approve, edit or reject findings and **Publish**.

Automation only runs while DiffMind is running (window open or minimized to the tray). Enable
*Launch at login* to keep it running in the background.

## Language

The default language is **Turkish**. Change it in *Settings → General → Language*. The AI is
instructed (in an immutable prompt layer) to write every human-readable field in that language,
while code, identifiers and file paths stay unchanged. Published comment labels and the summary
comment are localized too. A project can override the language in *Review configuration →
Review & comment language*. UI strings live in `src/i18n/` (English keys, Turkish dictionary).
A test fails if any visible string has no Turkish translation.

Backend messages (errors, job logs and failure reasons, skip reasons, file-coverage notes, progress
events, tray menu) are created in English inside Rust and translated when they are sent to the UI
(`src-tauri/crates/core/src/i18n/messages.rs`). Stored history is therefore shown in the current
language too. Error text returned by external services (GitHub, GitLab, AI APIs) is shown as-is
under a translated prefix. A Rust test scans the sources and fails if a message has no Turkish
pattern.

## Project layout

```
src/                       React UI (JavaScript only)
src-tauri/src/             Tauri shell: IPC commands, tray, background mode
src-tauri/crates/core/     diffmind-core: all domain logic (no Tauri dependency)
  migrations/              SQLite schema
  src/diff                 parser, line mapper, filters, chunker
  src/hosting              GitHub & GitLab adapters (common trait)
  src/ai                   CLI / API / local providers
  src/process              safe process manager
  src/prompt               built-in prompts, layered composition
  src/review               output parsing, validation, dedup, multi-agent engine
  src/automation           rules, polling, queue, runner
  src/publishing           policies, stale/duplicate guards
  src/localrepo            libgit2 local diffs
  tests/                   integration tests (mock GitHub/GitLab/AI servers, fake CLI)
docs/                      architecture & security documentation
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and [docs/SECURITY.md](docs/SECURITY.md).

# DiffMind security & privacy model

## Secrets
* GitHub/GitLab tokens and AI API keys go from the UI straight to a Rust command and into the OS
  credential store (`keyring`, service `com.diffmind.desktop`). SQLite stores only `credential_ref` keys.
* No command returns a secret. The UI sees only `hasCredential: true/false`.
* Secrets are sent in HTTP headers only (never in URLs). Error messages and logs go through
  `security::redact`, which masks known token formats (`ghp_`, `github_pat_`, `glpat-`, `sk-`, `sk-ant-`, `AIza…`)
  and `authorization/token/api-key: value` pairs.
* Export files never contain secrets or consents.

## Network boundaries
* The WebView's CSP allows `connect-src` to IPC only, so the frontend cannot reach GitHub, GitLab
  or AI providers. All traffic goes through Rust.
* The only outbound destinations are the hosting servers and AI providers the user configures.

## AI execution
* **CLI agents** are started without a shell (executable + argument vector), with:
  * a cleared environment rebuilt from an allowlist (PATH, HOME, APPDATA, proxy/CA variables…).
    Loader-hijacking variables (`LD_PRELOAD`, `DYLD_*`, `NODE_OPTIONS`) are refused;
  * an empty temporary working directory, so repository files such as CLAUDE.md, AGENTS.md,
    GEMINI.md and .mcp.json are never loaded and there is nothing to modify;
  * prompts passed on stdin (never as arguments);
  * tools disabled:
    * Claude Code: `--tools "" --strict-mcp-config --disallowedTools "mcp__*" --permission-mode dontAsk --no-session-persistence`;
    * Codex: `exec --sandbox read-only --ephemeral`;
    * Gemini CLI: `--approval-mode default --allowed-mcp-server-names diffmind-no-mcp`;
  * a timeout and a cancellation that kill the whole process tree (`taskkill /T` on Windows,
    process groups on Unix), plus capped output.
* Custom CLIs cannot be verified as read-only or local, so they require explicit user approval
  in their configuration.
* Repository content is wrapped in `<untrusted_*>` sections, and closing tags inside it are
  escaped. An immutable safety preamble and output contract surround every user or custom prompt.
* AI output is untrusted data:
  * it is parsed strictly, with at most 2 repair retries;
  * every file path and line is validated against the parsed diff, and evidence text is checked
    against the code;
  * findings for files that are not in the diff are discarded;
  * AI output can never trigger actions.

## Privacy modes
* **Strict Local Inference**: only providers whose endpoint resolves to a loopback address
  (`localhost`, `127.0.0.1`, `::1`) are allowed. CLI agents and remote APIs are refused in Rust,
  with no fallback. LAN addresses count as *unverified*, not local.
* **Standard**: remote providers need per-provider consent, stored locally and enforced in Rust
  before any request (`security::locality::ensure_allowed`).

## Publishing
* Default policy: manual approval. Automatic policies need an explicit acknowledgement flag,
  which the backend validates.
* Reviews are only ever posted with the `COMMENT` event. DiffMind has no code path that approves,
  requests changes or merges.
* Before publishing, the adapter refetches the request head and refuses if it moved (stale SHA).
  GitLab additionally checks the latest diff version.
* Auto-publish only uses inline findings that:
  * have a validated position and verified evidence;
  * meet the confidence and severity thresholds;
  * stay under the maximum comment count;
  * were not already reported for an earlier commit.
* Duplicate prevention uses a per-request finding fingerprint. Every attempt is recorded in
  `published_comments` and `audit_log`.
* After a restart, jobs that were publishing go back to *Awaiting approval*. Nothing unapproved
  is ever published automatically.

## Local repositories
* libgit2 is used read-only: no checkout, index writes or ref updates.
* Repository code, scripts, hooks and package managers are never executed.

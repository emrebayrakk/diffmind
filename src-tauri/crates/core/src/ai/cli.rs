//! Local CLI agents: Claude Code, Gemini CLI, OpenAI Codex CLI and user-defined CLIs.
//!
//! Flags verified against the official documentation (2026-12):
//! * Claude Code: `-p`, `--output-format json` (text in `.result`, `is_error`), `--model`,
//!   `--tools ""` (disable built-in tools), `--strict-mcp-config` (ignore configured MCP servers),
//!   `--disallowedTools "mcp__*"`, `--permission-mode dontAsk`, `--no-session-persistence`,
//!   `--max-turns`, `claude auth status` (JSON, exit 0 when logged in). Prompt via stdin.
//! * Gemini CLI: `-p` (appended to stdin input), `--output-format json` (text in `.response`),
//!   `-m`, `--approval-mode default`, `--allowed-mcp-server-names`.
//! * Codex CLI: `codex exec --sandbox read-only --skip-git-repo-check --ephemeral -o <file> -m <model> -`
//!   (prompt read from stdin with `-`), `codex login status` (exit 0 when logged in).
//!
//! Every run happens in an empty temporary directory so repository instruction files are never
//! loaded, and the agents have no tools enabled — they only read the prompt we pipe in.

use super::{AiProvider, AiRequest, AiResponse, ProviderStatus};
use crate::models::{AiProviderConfig, GenericCliConfig, Locality, ProviderKind};
use crate::process::{isolated_workspace, resolve_executable, run, run_quick, ProcessSpec};
use crate::{AppError, Result};
use async_trait::async_trait;
use serde_json::Value;
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

const INSTRUCTION: &str = "Follow the code review instructions provided on standard input. Do not use any tools. Respond only with the requested JSON object.";

pub struct CliAgent {
    cfg: AiProviderConfig,
}

pub fn default_executable(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::ClaudeCode => "claude",
        ProviderKind::GeminiCli => "gemini",
        ProviderKind::CodexCli => "codex",
        _ => "",
    }
}

/// Model choices documented by each CLI (users may also type any full model name).
pub fn documented_models(kind: ProviderKind) -> Vec<String> {
    let v: &[&str] = match kind {
        ProviderKind::ClaudeCode => &["sonnet", "opus", "haiku", "fable"],
        ProviderKind::GeminiCli => &["auto", "pro", "flash", "flash-lite"],
        _ => &[],
    };
    v.iter().map(|s| s.to_string()).collect()
}

impl CliAgent {
    pub fn new(cfg: AiProviderConfig) -> Self {
        Self { cfg }
    }

    fn generic(&self) -> Result<&GenericCliConfig> {
        self.cfg.options.generic.as_ref().ok_or_else(|| AppError::Invalid("custom CLI is not configured".into()))
    }

    pub fn executable(&self) -> Option<PathBuf> {
        if self.cfg.kind == ProviderKind::GenericCli {
            return self.cfg.options.generic.as_ref().and_then(|g| resolve_executable(&g.executable));
        }
        if let Some(p) = self.cfg.options.executable_path.as_deref().filter(|p| !p.trim().is_empty()) {
            return resolve_executable(p);
        }
        resolve_executable(default_executable(self.cfg.kind))
    }

    fn full_prompt(req: &AiRequest) -> String {
        format!("{}\n\n{}", req.system, req.user)
    }

    /// Build (args, stdin, output file) for a review run.
    fn build_invocation(&self, model: Option<&str>, effort: Option<&str>, prompt: &str, ws: &std::path::Path) -> Result<(Vec<String>, Option<String>, Option<PathBuf>)> {
        let mut args: Vec<String> = vec![];
        match self.cfg.kind {
            ProviderKind::ClaudeCode => {
                args.extend(
                    [
                        "-p", INSTRUCTION, "--output-format", "json", "--tools", "", "--strict-mcp-config", "--disallowedTools", "mcp__*",
                        "--permission-mode", "dontAsk", "--no-session-persistence", "--max-turns", "3",
                    ]
                    .iter()
                    .map(|s| s.to_string()),
                );
                if let Some(m) = model {
                    args.extend(["--model".to_string(), m.to_string()]);
                }
                // Documented: --effort <low|medium|high|xhigh|max>
                if let Some(e) = effort {
                    args.extend(["--effort".to_string(), e.to_string()]);
                }
                Ok((args, Some(prompt.to_string()), None))
            }
            ProviderKind::GeminiCli => {
                args.extend(
                    ["-p", INSTRUCTION, "--output-format", "json", "--approval-mode", "default", "--allowed-mcp-server-names", "diffmind-no-mcp"]
                        .iter()
                        .map(|s| s.to_string()),
                );
                if let Some(m) = model {
                    args.extend(["-m".to_string(), m.to_string()]);
                }
                Ok((args, Some(prompt.to_string()), None))
            }
            ProviderKind::CodexCli => {
                let out = ws.join("last-message.txt");
                args.extend(["exec", "--sandbox", "read-only", "--skip-git-repo-check", "--ephemeral", "-o"].iter().map(|s| s.to_string()));
                args.push(out.to_string_lossy().into_owned());
                if let Some(m) = model {
                    args.extend(["-m".to_string(), m.to_string()]);
                }
                // Documented config key, overridden per run with `-c key=value`.
                if let Some(e) = effort {
                    args.extend(["-c".to_string(), format!("model_reasoning_effort={e}")]);
                }
                args.push("-".into());
                Ok((args, Some(prompt.to_string()), Some(out)))
            }
            ProviderKind::GenericCli => {
                let g = self.generic()?;
                let input_file = ws.join("review-input.txt");
                let use_file = g.input_strategy == "file";
                if use_file {
                    std::fs::write(&input_file, prompt)?;
                }
                for a in &g.args {
                    if (a.contains("{{MODEL}}") && model.is_none()) || (a.contains("{{EFFORT}}") && effort.is_none()) {
                        continue;
                    }
                    args.push(a.replace("{{MODEL}}", model.unwrap_or("")).replace("{{EFFORT}}", effort.unwrap_or("")).replace("{{INPUT_FILE}}", &input_file.to_string_lossy()));
                }
                Ok((args, if use_file { None } else { Some(prompt.to_string()) }, None))
            }
            _ => Err(AppError::Invalid("not a CLI provider".into())),
        }
    }

    /// Token usage reported in Claude Code's JSON result, when present.
    fn claude_usage(stdout: &str) -> (Option<u64>, Option<u64>) {
        let Ok(v) = serde_json::from_str::<Value>(stdout.trim()) else { return (None, None) };
        let u = v.get("usage");
        let input = u.map(|u| ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"].iter().filter_map(|k| u.get(*k).and_then(|x| x.as_u64())).sum::<u64>()).filter(|n| *n > 0);
        (input, u.and_then(|u| u.get("output_tokens")).and_then(|x| x.as_u64()))
    }

    fn parse_output(&self, stdout: &str, out_file: Option<&PathBuf>) -> Result<String> {
        match self.cfg.kind {
            ProviderKind::ClaudeCode => {
                let v: Value = serde_json::from_str(stdout.trim()).map_err(|_| AppError::Ai(format!("Claude Code returned non-JSON output: {}", head(stdout))))?;
                if v.get("is_error").and_then(|x| x.as_bool()).unwrap_or(false) {
                    return Err(AppError::Ai(format!("Claude Code: {}", v.get("result").and_then(|x| x.as_str()).unwrap_or("error"))));
                }
                Ok(v.get("result").and_then(|x| x.as_str()).unwrap_or_default().to_string())
            }
            ProviderKind::GeminiCli => {
                let v: Value = serde_json::from_str(stdout.trim()).map_err(|_| AppError::Ai(format!("Gemini CLI returned non-JSON output: {}", head(stdout))))?;
                if let Some(e) = v.get("error").filter(|e| !e.is_null()) {
                    return Err(AppError::Ai(format!("Gemini CLI: {}", e.get("message").and_then(|m| m.as_str()).map(String::from).unwrap_or_else(|| e.to_string()))));
                }
                Ok(v.get("response").and_then(|x| x.as_str()).unwrap_or_default().to_string())
            }
            ProviderKind::CodexCli => match out_file.and_then(|p| std::fs::read_to_string(p).ok()) {
                Some(s) if !s.trim().is_empty() => Ok(s),
                _ => Ok(stdout.to_string()),
            },
            ProviderKind::GenericCli => {
                let g = self.generic()?;
                if g.output_format == "json" {
                    let v: Value = serde_json::from_str(stdout.trim()).map_err(|_| AppError::Ai("custom CLI did not return JSON".into()))?;
                    match g.output_field.as_deref().filter(|f| !f.is_empty()) {
                        Some(path) => {
                            let ptr = format!("/{}", path.replace('.', "/"));
                            Ok(v.pointer(&ptr).map(|x| x.as_str().map(String::from).unwrap_or_else(|| x.to_string())).unwrap_or_default())
                        }
                        None => Ok(v.to_string()),
                    }
                } else {
                    Ok(stdout.to_string())
                }
            }
            _ => Err(AppError::Invalid("not a CLI provider".into())),
        }
    }
}

fn head(s: &str) -> String {
    crate::security::redact::redact(&s.chars().take(300).collect::<String>())
}

#[async_trait]
impl AiProvider for CliAgent {
    fn config(&self) -> &AiProviderConfig {
        &self.cfg
    }

    async fn status(&self) -> Result<ProviderStatus> {
        let locality = if self.cfg.kind == ProviderKind::GenericCli { Locality::Unverified } else { Locality::Remote };
        let Some(exe) = self.executable() else {
            return Ok(ProviderStatus {
                available: false,
                installed: Some(false),
                locality: Some(locality),
                message: Some(format!("{} was not found on PATH. Install it or set the executable path.", if self.cfg.kind == ProviderKind::GenericCli { "The executable" } else { default_executable(self.cfg.kind) })),
                models: documented_models(self.cfg.kind),
                ..Default::default()
            });
        };
        let version_args: Vec<String> = match self.cfg.kind {
            ProviderKind::GenericCli => self.generic().map(|g| g.version_args.clone()).unwrap_or_default(),
            _ => vec!["--version".into()],
        };
        let version = if version_args.is_empty() {
            None
        } else {
            let a: Vec<&str> = version_args.iter().map(String::as_str).collect();
            run_quick(&exe, &a, 20).await.ok().map(|o| o.stdout.lines().next().unwrap_or_default().trim().to_string()).filter(|s| !s.is_empty())
        };
        let (authenticated, auth_detail) = match self.cfg.kind {
            ProviderKind::ClaudeCode => match run_quick(&exe, &["auth", "status"], 20).await {
                Ok(o) => {
                    let method = serde_json::from_str::<Value>(o.stdout.trim()).ok().and_then(|v| v.get("authMethod").and_then(|m| m.as_str()).map(String::from));
                    (Some(o.success()), method.map(|m| format!("auth method: {m}")))
                }
                Err(e) => (None, Some(format!("could not query auth status: {e}"))),
            },
            ProviderKind::CodexCli => match run_quick(&exe, &["login", "status"], 20).await {
                Ok(o) => (Some(o.success()), Some(o.stdout.lines().next().unwrap_or_default().trim().to_string()).filter(|s| !s.is_empty())),
                Err(e) => (None, Some(format!("could not query login status: {e}"))),
            },
            ProviderKind::GenericCli => match self.generic().ok().map(|g| g.auth_status_args.clone()).filter(|a| !a.is_empty()) {
                Some(a) => {
                    let a: Vec<&str> = a.iter().map(String::as_str).collect();
                    match run_quick(&exe, &a, 20).await {
                        Ok(o) => (Some(o.success()), None),
                        Err(e) => (None, Some(e.to_string())),
                    }
                }
                None => (None, Some("no auth status command configured".into())),
            },
            // Gemini CLI documents no non-interactive auth status command.
            _ => (None, Some("no documented status command; verified on first review".into())),
        };
        Ok(ProviderStatus {
            available: authenticated != Some(false),
            installed: Some(true),
            executable_path: Some(exe.to_string_lossy().into_owned()),
            version,
            authenticated,
            auth_detail,
            locality: Some(locality),
            message: Some(match self.cfg.kind {
                ProviderKind::GenericCli => "Custom CLI: DiffMind cannot verify where it sends data or whether it is read-only.".into(),
                _ => "This CLI runs locally but sends the review prompt (including code) to its remote model provider.".into(),
            }),
            models: documented_models(self.cfg.kind),
        })
    }

    async fn list_models(&self) -> Result<Vec<String>> {
        Ok(documented_models(self.cfg.kind))
    }

    async fn complete(&self, req: &AiRequest, cancel: CancellationToken) -> Result<AiResponse> {
        let exe = self.executable().ok_or_else(|| AppError::Process(format!("{} executable not found", self.cfg.name)))?;
        let ws = isolated_workspace()?;
        let model = self.model_for(req);
        let prompt = Self::full_prompt(req);
        let effort = req.effort.map(|e| e.as_str());
        let (args, stdin, out_file) = self.build_invocation(model.as_deref(), effort, &prompt, ws.path())?;
        let env = match self.cfg.kind {
            ProviderKind::GenericCli => self.generic()?.env.clone(),
            _ => vec![],
        };
        let cwd = match self.cfg.kind {
            ProviderKind::GenericCli => self.generic()?.working_directory.clone().filter(|d| !d.is_empty()).map(PathBuf::from).unwrap_or_else(|| ws.path().to_path_buf()),
            _ => ws.path().to_path_buf(),
        };
        let out = run(ProcessSpec { program: exe, args, stdin, cwd: Some(cwd), env, timeout: self.timeout() }, cancel).await?;
        if !out.success() && !(self.cfg.kind == ProviderKind::ClaudeCode && !out.stdout.trim().is_empty()) {
            let detail = if out.stderr.trim().is_empty() { head(&out.stdout) } else { head(&out.stderr) };
            let lower = detail.to_lowercase();
            if lower.contains("login") || lower.contains("auth") || lower.contains("api key") {
                return Err(AppError::Auth(format!("{} is not authenticated: {detail}", self.cfg.name)));
            }
            return Err(AppError::Process(format!("{} exited with {:?}: {detail}", self.cfg.name, out.status)));
        }
        if out.truncated {
            return Err(AppError::Ai(format!("{} produced too much output", self.cfg.name)));
        }
        let text = self.parse_output(&out.stdout, out_file.as_ref())?;
        if text.trim().is_empty() {
            return Err(AppError::Ai(format!("{} returned an empty response", self.cfg.name)));
        }
        let (input_tokens, output_tokens) = if self.cfg.kind == ProviderKind::ClaudeCode { Self::claude_usage(&out.stdout) } else { (None, None) };
        Ok(AiResponse { text, model: model.unwrap_or_else(|| "default".into()), duration: out.duration, input_tokens, output_tokens })
    }
}

/// Detect the well-known CLI agents on PATH (for onboarding / "detect" button).
pub async fn detect_all() -> Vec<(ProviderKind, Option<String>, Option<String>)> {
    let mut out = vec![];
    for kind in [ProviderKind::ClaudeCode, ProviderKind::GeminiCli, ProviderKind::CodexCli] {
        let exe = resolve_executable(default_executable(kind));
        let version = match &exe {
            Some(p) => run_quick(p, &["--version"], 15).await.ok().map(|o| o.stdout.lines().next().unwrap_or_default().trim().to_string()),
            None => None,
        };
        out.push((kind, exe.map(|p| p.to_string_lossy().into_owned()), version));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ProviderOptions;

    fn cfg(kind: ProviderKind) -> AiProviderConfig {
        AiProviderConfig { id: "x".into(), name: "x".into(), kind, endpoint: None, model: None, options: ProviderOptions::default(), enabled: true, is_default: false, has_credential: false, locality: Locality::Remote, created_at: String::new(), updated_at: String::new() }
    }

    #[test]
    fn claude_invocation_disables_tools_and_uses_stdin() {
        let a = CliAgent::new(cfg(ProviderKind::ClaudeCode));
        let (args, stdin, _) = a.build_invocation(Some("sonnet"), Some("low"), "BIG PROMPT", std::path::Path::new(".")).unwrap();
        assert!(args.windows(2).any(|w| w[0] == "--effort" && w[1] == "low"));
        assert!(args.windows(2).any(|w| w[0] == "--tools" && w[1].is_empty()));
        assert!(args.contains(&"--strict-mcp-config".to_string()));
        assert!(args.windows(2).any(|w| w[0] == "--model" && w[1] == "sonnet"));
        assert!(!args.iter().any(|a| a.contains("BIG PROMPT")), "prompt must not be on the command line");
        assert_eq!(stdin.as_deref(), Some("BIG PROMPT"));
    }

    #[test]
    fn codex_invocation_is_read_only() {
        let a = CliAgent::new(cfg(ProviderKind::CodexCli));
        let (args, stdin, out) = a.build_invocation(None, Some("high"), "P", std::path::Path::new("/tmp/ws")).unwrap();
        assert!(args.windows(2).any(|w| w[0] == "-c" && w[1] == "model_reasoning_effort=high"));
        assert!(args.windows(2).any(|w| w[0] == "--sandbox" && w[1] == "read-only"));
        assert_eq!(args.last().unwrap(), "-");
        assert!(out.is_some());
        assert_eq!(stdin.as_deref(), Some("P"));
    }

    #[test]
    fn parses_claude_and_gemini_json() {
        let a = CliAgent::new(cfg(ProviderKind::ClaudeCode));
        assert_eq!(a.parse_output(r#"{"type":"result","is_error":false,"result":"{\"x\":1}"}"#, None).unwrap(), "{\"x\":1}");
        assert!(a.parse_output(r#"{"is_error":true,"result":"Credit balance too low"}"#, None).is_err());
        let g = CliAgent::new(cfg(ProviderKind::GeminiCli));
        assert_eq!(g.parse_output(r#"{"response":"ok","stats":{}}"#, None).unwrap(), "ok");
        assert_eq!(CliAgent::claude_usage(r#"{"result":"x","usage":{"input_tokens":100,"cache_read_input_tokens":900,"output_tokens":50}}"#), (Some(1000), Some(50)));
    }
}

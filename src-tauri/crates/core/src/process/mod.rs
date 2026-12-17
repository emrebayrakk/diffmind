//! Safe process manager for CLI agents.
//!
//! * Never uses a shell: executable and arguments are passed separately.
//! * Environment is cleared and rebuilt from an allowlist, so application secrets can never
//!   leak into child processes.
//! * Large inputs go through stdin (never command-line arguments).
//! * Timeouts and cancellation kill the whole process tree.
//! * Output is capped to protect memory.

use crate::{AppError, Result};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

const MAX_OUTPUT: usize = 16 * 1024 * 1024;

/// Environment variables a CLI legitimately needs to locate its own config/auth and run.
const ENV_ALLOWLIST: &[&str] = &[
    "PATH", "PATHEXT", "HOME", "USERPROFILE", "HOMEDRIVE", "HOMEPATH", "APPDATA", "LOCALAPPDATA", "PROGRAMDATA",
    "SYSTEMROOT", "SystemRoot", "WINDIR", "COMSPEC", "TEMP", "TMP", "TMPDIR", "USER", "USERNAME", "LOGNAME", "SHELL",
    "LANG", "LC_ALL", "LC_CTYPE", "TERM", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_RUNTIME_DIR",
    "XDG_STATE_HOME", "DBUS_SESSION_BUS_ADDRESS", "NUMBER_OF_PROCESSORS", "PROCESSOR_ARCHITECTURE", "OS",
    "PROGRAMFILES", "ProgramFiles", "ProgramFiles(x86)", "CommonProgramFiles", "SSL_CERT_FILE", "SSL_CERT_DIR",
    "NODE_EXTRA_CA_CERTS", "HTTPS_PROXY", "HTTP_PROXY", "NO_PROXY", "https_proxy", "http_proxy", "no_proxy",
];

#[derive(Debug, Clone)]
pub struct ProcessSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub stdin: Option<String>,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    pub timeout: Duration,
}

#[derive(Debug, Clone)]
pub struct ProcessOutput {
    pub status: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub duration: Duration,
    pub truncated: bool,
}

impl ProcessOutput {
    pub fn success(&self) -> bool {
        self.status == Some(0)
    }
}

/// Resolve an executable by explicit path or PATH lookup.
pub fn resolve_executable(name_or_path: &str) -> Option<PathBuf> {
    let p = Path::new(name_or_path);
    if p.is_absolute() || name_or_path.contains('/') || name_or_path.contains('\\') {
        return p.exists().then(|| p.to_path_buf());
    }
    which::which(name_or_path).ok()
}

fn allowed_env() -> Vec<(String, String)> {
    std::env::vars().filter(|(k, _)| ENV_ALLOWLIST.iter().any(|a| a.eq_ignore_ascii_case(k))).collect()
}

/// Validate user-provided environment overrides: no secrets of ours, no loader hijacking.
fn sanitize_extra_env(extra: &[(String, String)]) -> Result<Vec<(String, String)>> {
    const BLOCKED: &[&str] = &["LD_PRELOAD", "LD_LIBRARY_PATH", "DYLD_INSERT_LIBRARIES", "DYLD_LIBRARY_PATH", "NODE_OPTIONS"];
    for (k, _) in extra {
        if k.is_empty() || k.contains('=') || k.contains('\0') {
            return Err(AppError::Invalid(format!("invalid environment variable name: {k:?}")));
        }
        if BLOCKED.iter().any(|b| b.eq_ignore_ascii_case(k)) {
            return Err(AppError::Invalid(format!("environment variable {k} is not allowed")));
        }
    }
    Ok(extra.to_vec())
}

#[cfg(windows)]
fn kill_tree(pid: u32) {
    // taskkill /T terminates child processes started by the CLI (e.g. node workers).
    let _ = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(unix)]
fn kill_tree(pid: u32) {
    // The child is started in its own process group; kill the group.
    unsafe_kill_group(pid);
}

#[cfg(unix)]
fn unsafe_kill_group(pid: u32) {
    let _ = std::process::Command::new("kill").args(["-KILL", &format!("-{pid}")]).status();
}

pub async fn run(spec: ProcessSpec, cancel: CancellationToken) -> Result<ProcessOutput> {
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args)
        .env_clear()
        .envs(allowed_env())
        .envs(sanitize_extra_env(&spec.env)?)
        .stdin(if spec.stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(cwd) = &spec.cwd {
        cmd.current_dir(cwd);
    }
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        cmd.process_group(0);
    }
    let started = Instant::now();
    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::Process(format!("failed to start {}: {e}", spec.program.display())))?;
    let pid = child.id();

    if let Some(input) = spec.stdin.clone() {
        if let Some(mut stdin) = child.stdin.take() {
            tokio::spawn(async move {
                let _ = stdin.write_all(input.as_bytes()).await;
                let _ = stdin.shutdown().await;
            });
        }
    }
    let mut out = child.stdout.take().expect("stdout piped");
    let mut err = child.stderr.take().expect("stderr piped");
    let read_out = tokio::spawn(async move {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 16384];
        let mut truncated = false;
        loop {
            match out.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if buf.len() + n > MAX_OUTPUT {
                        truncated = true;
                        continue;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
            }
        }
        (buf, truncated)
    });
    let read_err = tokio::spawn(async move {
        let mut buf = Vec::new();
        let _ = (&mut err).take(1024 * 1024).read_to_end(&mut buf).await;
        buf
    });

    let status = tokio::select! {
        s = child.wait() => s.map_err(|e| AppError::Process(e.to_string()))?,
        _ = tokio::time::sleep(spec.timeout) => {
            if let Some(pid) = pid { kill_tree(pid); }
            let _ = child.kill().await;
            return Err(AppError::Timeout(spec.timeout.as_secs()));
        }
        _ = cancel.cancelled() => {
            if let Some(pid) = pid { kill_tree(pid); }
            let _ = child.kill().await;
            return Err(AppError::Cancelled);
        }
    };
    let (stdout, truncated) = read_out.await.unwrap_or_default();
    let stderr = read_err.await.unwrap_or_default();
    Ok(ProcessOutput {
        status: status.code(),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: crate::security::redact::redact(&String::from_utf8_lossy(&stderr)),
        duration: started.elapsed(),
        truncated,
    })
}

/// Run a short informational command (e.g. `--version`).
pub async fn run_quick(program: &Path, args: &[&str], secs: u64) -> Result<ProcessOutput> {
    run(
        ProcessSpec {
            program: program.to_path_buf(),
            args: args.iter().map(|s| s.to_string()).collect(),
            stdin: None,
            cwd: Some(std::env::temp_dir()),
            env: vec![],
            timeout: Duration::from_secs(secs),
        },
        CancellationToken::new(),
    )
    .await
}

/// Isolated, empty working directory for a CLI review run, so the agent cannot read or follow
/// repository instruction files (CLAUDE.md, AGENTS.md, GEMINI.md, .mcp.json …) and has nothing
/// to modify. Removed on drop.
pub fn isolated_workspace() -> Result<tempfile::TempDir> {
    tempfile::Builder::new().prefix("diffmind-review-").tempdir().map_err(|e| AppError::Process(format!("cannot create workspace: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_loader_env() {
        assert!(sanitize_extra_env(&[("LD_PRELOAD".into(), "x".into())]).is_err());
        assert!(sanitize_extra_env(&[("A=B".into(), "x".into())]).is_err());
        assert!(sanitize_extra_env(&[("MY_FLAG".into(), "1".into())]).is_ok());
    }

    #[test]
    fn env_allowlist_excludes_secrets() {
        std::env::set_var("DIFFMIND_TEST_SECRET_TOKEN", "x");
        assert!(!allowed_env().iter().any(|(k, _)| k == "DIFFMIND_TEST_SECRET_TOKEN"));
    }
}

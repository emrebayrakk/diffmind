//! CLI process integration tests using the fake `diffmind-mock-cli` binary.

use diffmind_core::ai::{self, AiRequest};
use diffmind_core::models::*;
use diffmind_core::process::{run, ProcessSpec};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

const MOCK: &str = env!("CARGO_BIN_EXE_diffmind-mock-cli");

fn generic(mode: &str, output_format: &str, field: Option<&str>, timeout: u64) -> AiProviderConfig {
    AiProviderConfig {
        id: "g".into(),
        name: "Mock CLI".into(),
        kind: ProviderKind::GenericCli,
        endpoint: None,
        model: Some("mock-1".into()),
        options: ProviderOptions {
            timeout_secs: Some(timeout),
            generic: Some(GenericCliConfig {
                executable: MOCK.into(),
                args: vec![mode.into(), "{{MODEL}}".into()],
                input_strategy: "stdin".into(),
                output_format: output_format.into(),
                output_field: field.map(String::from),
                remote_acknowledged: true,
                ..Default::default()
            }),
            ..Default::default()
        },
        enabled: true,
        is_default: false,
        has_credential: false,
        locality: Locality::Unverified,
        created_at: String::new(),
        updated_at: String::new(),
    }
}

fn req() -> AiRequest {
    AiRequest { system: "sys".into(), user: "<file path=\"src/a.rs\">\n    1     1  fn a() {}\n          2 +fn b() {}\n</file>".into(), model: None, max_output_tokens: None, temperature: None, json: true }
}

#[tokio::test]
async fn generic_cli_review_via_stdin() {
    let p = ai::build(generic("review", "text", None, 30), None).unwrap();
    let r = p.complete(&req(), CancellationToken::new()).await.unwrap();
    let out = diffmind_core::review::output::parse(&r.text).unwrap();
    assert_eq!(out.findings[0].file_path, "src/a.rs");
    assert_eq!(out.findings[0].line.start, Some(2));
}

#[tokio::test]
async fn generic_cli_json_envelope() {
    let p = ai::build(generic("wrapped", "json", Some("result"), 30), None).unwrap();
    let r = p.complete(&req(), CancellationToken::new()).await.unwrap();
    assert!(diffmind_core::review::output::parse(&r.text).is_ok());
}

#[tokio::test]
async fn cli_timeout_kills_process() {
    let p = ai::build(generic("sleep", "text", None, 10), None).unwrap();
    let started = Instant::now();
    let err = p.complete(&req(), CancellationToken::new()).await.unwrap_err();
    assert_eq!(err.kind(), "timeout");
    assert!(started.elapsed() < Duration::from_secs(30));
}

#[tokio::test]
async fn cli_cancellation() {
    let p = ai::build(generic("sleep", "text", None, 120), None).unwrap();
    let token = CancellationToken::new();
    let t2 = token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        t2.cancel();
    });
    let err = p.complete(&req(), token).await.unwrap_err();
    assert_eq!(err.kind(), "cancelled");
}

#[tokio::test]
async fn cli_failure_reports_stderr() {
    let p = ai::build(generic("fail", "text", None, 30), None).unwrap();
    let err = p.complete(&req(), CancellationToken::new()).await.unwrap_err();
    assert!(err.to_string().contains("mock failure"), "{err}");
}

#[tokio::test]
async fn child_env_does_not_leak_secrets() {
    std::env::set_var("DIFFMIND_GITHUB_TOKEN_TEST", "ghp_secret");
    let out = run(
        ProcessSpec { program: MOCK.into(), args: vec!["env".into()], stdin: None, cwd: None, env: vec![("ALLOWED_EXTRA".into(), "1".into())], timeout: Duration::from_secs(20) },
        CancellationToken::new(),
    )
    .await
    .unwrap();
    assert!(!out.stdout.contains("DIFFMIND_GITHUB_TOKEN_TEST"));
    assert!(out.stdout.contains("ALLOWED_EXTRA"));
}

#[tokio::test]
async fn missing_executable_status() {
    let mut cfg = generic("review", "text", None, 30);
    cfg.options.generic.as_mut().unwrap().executable = "definitely-not-a-real-binary-xyz".into();
    let p = ai::build(cfg, None).unwrap();
    let st = p.status().await.unwrap();
    assert_eq!(st.installed, Some(false));
    assert!(!st.available);
}

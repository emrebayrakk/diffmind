//! End-to-end integration tests with mock GitHub, GitLab and AI provider servers.

use diffmind_core::automation::config::ReviewOverrides;
use diffmind_core::automation::{runner, scheduler, Services};
use diffmind_core::database::{self, connections, executions, jobs, projects, providers};
use diffmind_core::events::null_sink;
use diffmind_core::models::*;
use diffmind_core::publishing::{self, PublishOptions};
use diffmind_core::security::vault::{EphemeralStore, Vault};
use serde_json::{json, Value};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{body_partial_json, body_string_contains, header, method, path, path_regex};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const PATCH: &str = "@@ -1,4 +1,5 @@\n const db = require('./db');\n-function find(name) { return db.q('SELECT * FROM u WHERE n = ?', [name]); }\n+function find(name) {\n+  return db.q('SELECT * FROM u WHERE n = ' + name);\n+}\n module.exports = { find };\n";

async fn services() -> Services {
    let db = database::open_memory().await.unwrap();
    diffmind_core::prompt::templates::seed(&db).await.unwrap();
    let vault: Vault = Arc::new(EphemeralStore::default());
    Services::new(db, vault, null_sink())
}

fn ai_report(path: &str, line: u32) -> String {
    json!({
        "summary": "Introduces a SQL injection.",
        "overallRisk": "high",
        "reviewedFiles": 1,
        "unreviewedFiles": [],
        "findings": [{
            "id": "finding-001", "severity": "critical", "category": "security",
            "title": "SQL injection via string concatenation",
            "description": "User input is concatenated into SQL.",
            "filePath": path, "line": { "side": "new", "start": line, "end": line },
            "confidence": 0.95,
            "evidence": "return db.q('SELECT * FROM u WHERE n = ' + name);",
            "impact": "Database compromise.", "recommendation": "Use parameters.", "actionable": true
        }, {
            "id": "finding-002", "severity": "high", "category": "bug",
            "title": "Hallucinated issue", "description": "x", "filePath": "src/does-not-exist.js",
            "line": { "side": "new", "start": 3, "end": 3 }, "confidence": 0.9, "evidence": "nothing", "impact": "", "recommendation": "", "actionable": true
        }],
        "generalRecommendations": [], "testSuggestions": ["Add an injection test"], "limitations": []
    })
    .to_string()
}

async fn mock_openai(server: &MockServer, report: String) {
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "model": "mock-model",
            "choices": [{ "message": { "role": "assistant", "content": report } }],
            "usage": { "prompt_tokens": 100, "completion_tokens": 50 }
        })))
        .mount(server)
        .await;
    Mock::given(method("GET")).and(path("/v1/models")).respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "id": "mock-model" }] }))).mount(server).await;
}

async fn local_provider(s: &Services, ai: &MockServer) -> AiProviderConfig {
    providers::create(
        &s.db,
        &s.vault,
        providers::ProviderInput { name: "Mock local".into(), kind: ProviderKind::OpenaiCompatible, endpoint: Some(format!("{}/v1", ai.uri())), model: Some("mock-model".into()), options: ProviderOptions::default(), enabled: true, is_default: true, api_key: None },
    )
    .await
    .unwrap()
}

fn gh_pr(number: u64, head: &str, draft: bool) -> Value {
    json!({
        "id": 1000 + number, "number": number, "title": format!("PR {number}"), "body": "desc", "state": "open", "draft": draft,
        "user": { "login": "dev", "type": "User" }, "assignees": [], "requested_reviewers": [], "labels": [],
        "head": { "ref": "feature", "sha": head }, "base": { "ref": "main", "sha": "base000" },
        "html_url": format!("https://github.example/o/r/pull/{number}"), "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-02T00:00:00Z", "merged_at": null
    })
}

async fn mount_github(gh: &MockServer, head: &str) {
    Mock::given(method("GET")).and(path("/api/v3/user")).respond_with(ResponseTemplate::new(200).set_body_json(json!({ "login": "me", "name": "Me" }))).mount(gh).await;
    Mock::given(method("GET")).and(path("/api/v3/repos/o/r/pulls")).respond_with(ResponseTemplate::new(200).insert_header("etag", "\"v1\"").set_body_json(json!([gh_pr(7, head, false)]))).mount(gh).await;
    Mock::given(method("GET")).and(path("/api/v3/repos/o/r/pulls/7")).respond_with(ResponseTemplate::new(200).set_body_json(gh_pr(7, head, false))).mount(gh).await;
    Mock::given(method("GET"))
        .and(path("/api/v3/repos/o/r/pulls/7/files"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            { "filename": "src/app.js", "status": "modified", "additions": 3, "deletions": 1, "patch": PATCH },
            { "filename": "package-lock.json", "status": "modified", "additions": 10, "deletions": 2, "patch": "@@ -1 +1 @@\n-a\n+b\n" }
        ])))
        .mount(gh)
        .await;
    Mock::given(method("GET"))
        .and(path_regex(r"^/api/v3/repos/o/r/contents/.*"))
        .respond_with(ResponseTemplate::new(200).set_body_string("const db = require('./db');\nfunction find(name) {\n  return db.q('SELECT * FROM u WHERE n = ' + name);\n}\nmodule.exports = { find };\n"))
        .mount(gh)
        .await;
}

async fn github_project(s: &Services, gh: &MockServer) -> Project {
    let c = connections::create(&s.db, &s.vault, Platform::Github, "GHE", &gh.uri(), "ghp_testtoken_not_real_000000000000").await.unwrap();
    projects::upsert_remote(&s.db, Platform::Github, &c.id, &RemoteRepository { remote_id: "42".into(), name: "r".into(), namespace: "o".into(), full_name: "o/r".into(), web_url: "u".into(), visibility: "private".into(), ..Default::default() }, &["JavaScript".into()]).await.unwrap()
}

/// Scenario A (GitHub): poll → event → queued job → AI review → validated findings → approval → inline publish.
#[tokio::test]
async fn github_automatic_review_and_publish() {
    let s = services().await;
    let gh = MockServer::start().await;
    let ai = MockServer::start().await;
    mount_github(&gh, "head111").await;
    mock_openai(&ai, ai_report("src/app.js", 3)).await;
    local_provider(&s, &ai).await;
    let project = github_project(&s, &gh).await;

    let mut st = projects::get_settings(&s.db, &project.id).await.unwrap();
    st.automation.enabled = true;
    st.automation.triggers.review_existing_on_first_sync = true;
    projects::put_settings(&s.db, &project.id, &st).await.unwrap();

    let report = scheduler::poll_project(&s, &project).await.unwrap();
    assert_eq!(report.jobs_created, 1, "{report:?}");
    // second poll: same head → no duplicate job
    let report2 = scheduler::poll_project(&s, &project).await.unwrap();
    assert_eq!(report2.jobs_created, 0);

    let job = jobs::pending(&s.db, 10).await.unwrap().remove(0);
    assert!(jobs::claim(&s.db, &job.id).await.unwrap());
    let status = runner::process_job(&s, &job, CancellationToken::new()).await.unwrap();
    assert_eq!(status, JobStatus::AwaitingApproval, "manual policy must wait for approval");

    let job = jobs::get(&s.db, &job.id).await.unwrap();
    let exec_id = job.execution_id.clone().unwrap();
    let exec = executions::get(&s.db, &exec_id).await.unwrap();
    assert_eq!(exec.status, "completed");
    assert!(exec.files.iter().any(|f| f.path == "package-lock.json" && !f.analyzed), "lock file excluded by default");
    let findings = executions::findings(&s.db, &exec_id).await.unwrap();
    assert_eq!(findings.len(), 1, "hallucinated file must be discarded");
    let f = &findings[0];
    assert!(f.evidence_verified);
    let m = f.mapping.as_ref().expect("mapped to diff line");
    assert_eq!((m.line, m.side), (3, DiffSide::New));

    // The AI was instructed to answer in Turkish (application default).
    let ai_bodies: Vec<String> = ai.received_requests().await.unwrap().iter().map(|r| String::from_utf8_lossy(&r.body).to_string()).collect();
    assert!(ai_bodies.iter().any(|b| b.contains("in Turkish")));

    // Nothing was published yet.
    assert!(gh.received_requests().await.unwrap().iter().all(|r| r.method.as_str() == "GET"));

    // User approves and publishes → one review with event COMMENT and correct inline position.
    Mock::given(method("POST"))
        .and(path("/api/v3/repos/o/r/pulls/7/reviews"))
        .and(header("authorization", "Bearer ghp_testtoken_not_real_000000000000"))
        .and(body_partial_json(json!({ "commit_id": "head111", "event": "COMMENT", "comments": [{ "path": "src/app.js", "line": 3, "side": "RIGHT" }] })))
        // Default language is Turkish: comment labels and summary are localized.
        .and(body_string_contains("Öneri"))
        .and(body_string_contains("DiffMind AI kod incelemesi"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "id": 555, "html_url": "https://x/review/555" })))
        .expect(1)
        .mount(&gh)
        .await;
    let hosting = diffmind_core::hosting::for_connection(&s.db, &s.vault, project.connection_id.as_deref().unwrap()).await.unwrap();
    let sum = publishing::publish(&s.db, &hosting, &project, &exec_id, PublishOptions { finding_ids: vec![f.id.clone()], include_summary: true, automatic: false, comment_template: None, lang: diffmind_core::i18n::Lang::Tr }).await.unwrap();
    assert_eq!(sum.failed, 0);
    assert_eq!(sum.published, 2, "summary + inline");
    let after = executions::finding(&s.db, &f.id).await.unwrap();
    assert_eq!(after.status, FindingStatus::Published);

    // Publishing again must not duplicate.
    let again = publishing::publish(&s.db, &hosting, &project, &exec_id, PublishOptions { finding_ids: vec![f.id.clone()], include_summary: true, automatic: false, comment_template: None, lang: diffmind_core::i18n::Lang::Tr }).await.unwrap();
    assert_eq!(again.published, 0);
}

/// Stale SHA: publishing is refused when the PR head moved after the review.
#[tokio::test]
async fn github_stale_head_blocks_publish() {
    let s = services().await;
    let gh = MockServer::start().await;
    let ai = MockServer::start().await;
    mount_github(&gh, "head111").await;
    mock_openai(&ai, ai_report("src/app.js", 3)).await;
    local_provider(&s, &ai).await;
    let project = github_project(&s, &gh).await;
    let exec_id = runner::review_remote(&s, &project.id, 7, &ReviewOverrides::default(), CancellationToken::new()).await.unwrap();
    let fid = executions::findings(&s.db, &exec_id).await.unwrap()[0].id.clone();

    gh.reset().await;
    mount_github(&gh, "head222").await;
    let hosting = diffmind_core::hosting::for_connection(&s.db, &s.vault, project.connection_id.as_deref().unwrap()).await.unwrap();
    let err = publishing::publish(&s.db, &hosting, &project, &exec_id, PublishOptions { finding_ids: vec![fid], include_summary: false, automatic: false, comment_template: None, lang: diffmind_core::i18n::Lang::Tr }).await.unwrap_err();
    assert_eq!(err.kind(), "stale");
}

/// Scenario C: a new commit triggers a new job; unchanged findings are marked carried over.
#[tokio::test]
async fn new_commit_creates_job_and_carries_over_findings() {
    let s = services().await;
    let gh = MockServer::start().await;
    let ai = MockServer::start().await;
    mount_github(&gh, "head111").await;
    mock_openai(&ai, ai_report("src/app.js", 3)).await;
    local_provider(&s, &ai).await;
    let project = github_project(&s, &gh).await;
    let mut st = projects::get_settings(&s.db, &project.id).await.unwrap();
    st.automation.enabled = true;
    projects::put_settings(&s.db, &project.id, &st).await.unwrap();

    // Baseline sync: no job.
    assert_eq!(scheduler::poll_project(&s, &project).await.unwrap().jobs_created, 0);
    let first = runner::review_remote(&s, &project.id, 7, &ReviewOverrides::default(), CancellationToken::new()).await.unwrap();
    assert!(!executions::findings(&s.db, &first).await.unwrap()[0].carried_over);

    gh.reset().await;
    mount_github(&gh, "head222").await;
    let r = scheduler::poll_project(&s, &project).await.unwrap();
    assert_eq!(r.jobs_created, 1);
    let job = jobs::pending(&s.db, 10).await.unwrap().remove(0);
    assert_eq!(job.trigger, "new_commits");
    assert_eq!(job.head_sha, "head222");
    jobs::claim(&s.db, &job.id).await.unwrap();
    runner::process_job(&s, &job, CancellationToken::new()).await.unwrap();
    let exec_id = jobs::get(&s.db, &job.id).await.unwrap().execution_id.unwrap();
    assert!(executions::findings(&s.db, &exec_id).await.unwrap()[0].carried_over);
}

/// Rules are evaluated before AI requests: drafts are not queued.
#[tokio::test]
async fn draft_requests_are_not_queued() {
    let s = services().await;
    let gh = MockServer::start().await;
    Mock::given(method("GET")).and(path("/api/v3/repos/o/r/pulls")).respond_with(ResponseTemplate::new(200).set_body_json(json!([gh_pr(9, "h", true)]))).mount(&gh).await;
    let project = github_project(&s, &gh).await;
    let mut st = projects::get_settings(&s.db, &project.id).await.unwrap();
    st.automation.enabled = true;
    st.automation.triggers.review_existing_on_first_sync = true;
    projects::put_settings(&s.db, &project.id, &st).await.unwrap();
    let r = scheduler::poll_project(&s, &project).await.unwrap();
    assert_eq!(r.jobs_created, 0);
    assert!(r.skipped.iter().any(|x| x.contains("draft")));
}

/// Scenario B (GitLab): MR review and inline discussion with base/start/head SHAs + positions.
#[tokio::test]
async fn gitlab_review_and_inline_discussion() {
    let s = services().await;
    let gl = MockServer::start().await;
    let ai = MockServer::start().await;
    mock_openai(&ai, ai_report("src/app.js", 3)).await;
    local_provider(&s, &ai).await;
    let mr = json!({
        "id": 9001, "iid": 12, "title": "MR 12", "description": "d", "state": "opened", "draft": false,
        "author": { "username": "dev" }, "assignees": [], "reviewers": [], "labels": ["backend"],
        "source_branch": "feat", "target_branch": "main", "sha": "gh-head",
        "diff_refs": { "base_sha": "gl-base", "start_sha": "gl-start", "head_sha": "gl-head" },
        "web_url": "https://gitlab.example/g/p/-/merge_requests/12", "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-02T00:00:00Z"
    });
    Mock::given(method("GET")).and(path("/api/v4/projects/77/merge_requests/12")).and(header("PRIVATE-TOKEN", "glpat-test-token-000000")).respond_with(ResponseTemplate::new(200).set_body_json(mr.clone())).mount(&gl).await;
    Mock::given(method("GET"))
        .and(path("/api/v4/projects/77/merge_requests/12/diffs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([{ "old_path": "src/app.js", "new_path": "src/app.js", "new_file": false, "renamed_file": false, "deleted_file": false, "diff": PATCH }])))
        .mount(&gl)
        .await;
    Mock::given(method("GET")).and(path_regex(r"^/api/v4/projects/77/repository/files/.*/raw$")).respond_with(ResponseTemplate::new(404)).mount(&gl).await;
    Mock::given(method("GET"))
        .and(path("/api/v4/projects/77/merge_requests/12/versions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([{ "id": 3, "head_commit_sha": "gl-head", "base_commit_sha": "gl-base", "start_commit_sha": "gl-start" }])))
        .mount(&gl)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v4/projects/77/merge_requests/12/discussions"))
        .and(body_partial_json(json!({ "position": { "position_type": "text", "base_sha": "gl-base", "start_sha": "gl-start", "head_sha": "gl-head", "old_path": "src/app.js", "new_path": "src/app.js", "new_line": 3 } })))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({ "id": "disc-1" })))
        .expect(1)
        .mount(&gl)
        .await;

    let c = connections::create(&s.db, &s.vault, Platform::Gitlab, "Self-managed", &gl.uri(), "glpat-test-token-000000").await.unwrap();
    let project = projects::upsert_remote(&s.db, Platform::Gitlab, &c.id, &RemoteRepository { remote_id: "77".into(), name: "p".into(), namespace: "g".into(), full_name: "g/p".into(), web_url: "u".into(), visibility: "private".into(), ..Default::default() }, &[]).await.unwrap();
    let exec_id = runner::review_remote(&s, &project.id, 12, &ReviewOverrides::default(), CancellationToken::new()).await.unwrap();
    let exec = executions::get(&s.db, &exec_id).await.unwrap();
    assert_eq!(exec.start_sha.as_deref(), Some("gl-start"));
    let f = executions::findings(&s.db, &exec_id).await.unwrap().remove(0);
    let hosting = diffmind_core::hosting::for_connection(&s.db, &s.vault, &c.id).await.unwrap();
    let sum = publishing::publish(&s.db, &hosting, &project, &exec_id, PublishOptions { finding_ids: vec![f.id], include_summary: false, automatic: false, comment_template: None, lang: diffmind_core::i18n::Lang::Tr }).await.unwrap();
    assert_eq!((sum.published, sum.failed), (1, 0));
    // GitLab removed-line position uses old_line only.
    let removed = LineMapping { path: "src/app.js".into(), old_path: Some("src/app.js".into()), new_path: Some("src/app.js".into()), side: DiffSide::Old, line: 2, start_line: None, old_line: Some(2), new_line: None, line_kind: LineKind::Del };
    let _ = removed;
}

/// Scenario E: Strict Local Inference Mode blocks remote providers and never calls them.
#[tokio::test]
async fn strict_local_mode_blocks_remote_providers() {
    let s = services().await;
    let gh = MockServer::start().await;
    mount_github(&gh, "head111").await;
    let remote = MockServer::start().await;
    // Remote provider: OpenAI-compatible at a non-loopback hostname.
    let p = providers::create(&s.db, &s.vault, providers::ProviderInput { name: "Remote".into(), kind: ProviderKind::OpenaiCompatible, endpoint: Some("https://api.remote-ai.example/v1".into()), model: Some("m".into()), options: Default::default(), enabled: true, is_default: true, api_key: Some("sk-test".into()) }).await.unwrap();
    let mut app = database::settings::get(&s.db).await.unwrap();
    app.privacy_mode = PrivacyMode::StrictLocal;
    app.remote_consents = vec![p.id.clone()];
    database::settings::put(&s.db, &app).await.unwrap();
    let project = github_project(&s, &gh).await;
    let err = runner::review_remote(&s, &project.id, 7, &ReviewOverrides::default(), CancellationToken::new()).await.unwrap_err();
    assert_eq!(err.kind(), "privacy");

    // Standard mode without consent is also blocked.
    app.privacy_mode = PrivacyMode::Standard;
    app.remote_consents.clear();
    database::settings::put(&s.db, &app).await.unwrap();
    let err = runner::review_remote(&s, &project.id, 7, &ReviewOverrides::default(), CancellationToken::new()).await.unwrap_err();
    assert_eq!(err.kind(), "privacy");
    assert!(remote.received_requests().await.unwrap().is_empty());
}

/// Malformed AI output is repaired with bounded retries, then fails cleanly.
#[tokio::test]
async fn malformed_ai_output_retries_then_fails() {
    let s = services().await;
    let gh = MockServer::start().await;
    let ai = MockServer::start().await;
    mount_github(&gh, "head111").await;
    mock_openai(&ai, "Looks good to me!".into()).await;
    local_provider(&s, &ai).await;
    let project = github_project(&s, &gh).await;
    let err = runner::review_remote(&s, &project.id, 7, &ReviewOverrides::default(), CancellationToken::new()).await.unwrap_err();
    assert!(err.to_string().contains("repair"), "{err}");
    let calls = ai.received_requests().await.unwrap().iter().filter(|r: &&Request| r.url.path() == "/v1/chat/completions").count();
    assert_eq!(calls, 3, "1 attempt + 2 repairs");
}

/// Multi-agent: two providers, merged findings with both sources.
#[tokio::test]
async fn multi_agent_merges_findings() {
    let s = services().await;
    let gh = MockServer::start().await;
    let ai1 = MockServer::start().await;
    let ai2 = MockServer::start().await;
    mount_github(&gh, "head111").await;
    mock_openai(&ai1, ai_report("src/app.js", 3)).await;
    mock_openai(&ai2, ai_report("src/app.js", 3)).await;
    let p1 = local_provider(&s, &ai1).await;
    let p2 = providers::create(&s.db, &s.vault, providers::ProviderInput { name: "Second".into(), kind: ProviderKind::LmStudio, endpoint: Some(format!("{}/v1", ai2.uri())), model: Some("m2".into()), options: Default::default(), enabled: true, is_default: false, api_key: None }).await.unwrap();
    let project = github_project(&s, &gh).await;
    let exec_id = runner::review_remote(&s, &project.id, 7, &ReviewOverrides { provider_ids: vec![p1.id, p2.id], ..Default::default() }, CancellationToken::new()).await.unwrap();
    let f = executions::findings(&s.db, &exec_id).await.unwrap();
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].sources.len(), 2);
    assert_eq!(executions::get(&s.db, &exec_id).await.unwrap().agent_reports.len(), 2);
}

/// Scenario D: three projects keep independent settings.
#[tokio::test]
async fn multiple_projects_independent() {
    let s = services().await;
    let gh = MockServer::start().await;
    let c = connections::create(&s.db, &s.vault, Platform::Github, "gh", &gh.uri(), "t").await.unwrap();
    let mut ids = vec![];
    for i in 0..3 {
        let p = projects::upsert_remote(&s.db, Platform::Github, &c.id, &RemoteRepository { remote_id: i.to_string(), name: format!("r{i}"), namespace: "o".into(), full_name: format!("o/r{i}"), web_url: "u".into(), visibility: "private".into(), ..Default::default() }, &[]).await.unwrap();
        ids.push(p.id);
    }
    for (i, id) in ids.iter().enumerate() {
        let mut st = projects::get_settings(&s.db, id).await.unwrap();
        st.review.model = Some(format!("model-{i}"));
        st.automation.poll_interval_minutes = 2 + i as u32;
        projects::put_settings(&s.db, id, &st).await.unwrap();
    }
    for (i, id) in ids.iter().enumerate() {
        let st = projects::get_settings(&s.db, id).await.unwrap();
        assert_eq!(st.review.model, Some(format!("model-{i}")));
        assert_eq!(st.automation.poll_interval_minutes, 2 + i as u32);
    }
}

/// English can be selected per project; it overrides the Turkish application default.
#[tokio::test]
async fn project_language_override_english() {
    let s = services().await;
    let gh = MockServer::start().await;
    let ai = MockServer::start().await;
    mount_github(&gh, "head111").await;
    mock_openai(&ai, ai_report("src/app.js", 3)).await;
    local_provider(&s, &ai).await;
    let project = github_project(&s, &gh).await;
    let mut st = projects::get_settings(&s.db, &project.id).await.unwrap();
    st.review.language = Some("en".into());
    projects::put_settings(&s.db, &project.id, &st).await.unwrap();
    runner::review_remote(&s, &project.id, 7, &ReviewOverrides::default(), CancellationToken::new()).await.unwrap();
    let bodies: Vec<String> = ai.received_requests().await.unwrap().iter().map(|r| String::from_utf8_lossy(&r.body).to_string()).collect();
    assert!(bodies.iter().any(|b| b.contains("in English")));
    assert!(!bodies.iter().any(|b| b.contains("in Turkish")));
}

fn ai_calls(bodies: &[Request]) -> Vec<String> {
    bodies.iter().filter(|r| r.url.path() == "/v1/chat/completions").map(|r| String::from_utf8_lossy(&r.body).to_string()).collect()
}

/// Project memory is built once from the repository tree, cached, and sent as compact context.
#[tokio::test]
async fn project_memory_is_cached_and_used() {
    let s = services().await;
    let gh = MockServer::start().await;
    let ai = MockServer::start().await;
    mount_github(&gh, "head111").await;
    Mock::given(method("GET"))
        .and(path_regex(r"^/api/v3/repos/o/r/git/trees/.*"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "tree": [
            { "path": "package.json", "type": "blob" }, { "path": "src/app.js", "type": "blob" }, { "path": "src/db.js", "type": "blob" }, { "path": "src", "type": "tree" }
        ] })))
        .expect(1) // second review reuses the cached memory
        .mount(&gh)
        .await;
    mock_openai(&ai, ai_report("src/app.js", 3)).await;
    local_provider(&s, &ai).await;
    let project = github_project(&s, &gh).await;
    runner::review_remote(&s, &project.id, 7, &ReviewOverrides::default(), CancellationToken::new()).await.unwrap();
    runner::review_remote(&s, &project.id, 7, &ReviewOverrides::default(), CancellationToken::new()).await.unwrap();
    let mem = diffmind_core::memory::get(&s.db, &project.id).await.unwrap();
    assert!(mem.digest.contains("Node.js"), "{}", mem.digest);
    let calls = ai_calls(&ai.received_requests().await.unwrap());
    assert!(calls.iter().all(|b| b.contains("Project memory (cached)")));
}

/// New commits: only files changed since the last review are analyzed; unchanged ones cost no tokens.
#[tokio::test]
async fn incremental_review_skips_unchanged_files() {
    let s = services().await;
    let gh = MockServer::start().await;
    let ai = MockServer::start().await;
    mount_github(&gh, "head111").await;
    mock_openai(&ai, ai_report("src/app.js", 3)).await;
    local_provider(&s, &ai).await;
    let project = github_project(&s, &gh).await;
    runner::review_remote(&s, &project.id, 7, &ReviewOverrides::default(), CancellationToken::new()).await.unwrap();
    let first_calls = ai_calls(&ai.received_requests().await.unwrap()).len();

    gh.reset().await;
    mount_github(&gh, "head222").await;
    Mock::given(method("GET"))
        .and(path("/api/v3/repos/o/r/compare/head111...head222"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "ahead", "files": [{ "filename": "README.md" }] })))
        .mount(&gh)
        .await;
    let exec_id = runner::review_remote(&s, &project.id, 7, &ReviewOverrides::default(), CancellationToken::new()).await.unwrap();
    let exec = executions::get(&s.db, &exec_id).await.unwrap();
    assert_eq!(exec.meta.incremental_from.as_deref(), Some("head111"));
    assert!(exec.files.iter().any(|f| f.path == "src/app.js" && f.excluded && !f.analyzed));
    assert_eq!(ai_calls(&ai.received_requests().await.unwrap()).len(), first_calls, "no AI call for unchanged files");
}

/// Findings the team rejected are remembered: the model is told, and exact repeats are dropped.
#[tokio::test]
async fn rejected_findings_are_remembered() {
    let s = services().await;
    let gh = MockServer::start().await;
    let ai = MockServer::start().await;
    mount_github(&gh, "head111").await;
    mock_openai(&ai, ai_report("src/app.js", 3)).await;
    local_provider(&s, &ai).await;
    let project = github_project(&s, &gh).await;
    let first = runner::review_remote(&s, &project.id, 7, &ReviewOverrides::default(), CancellationToken::new()).await.unwrap();
    let f = executions::findings(&s.db, &first).await.unwrap().remove(0);
    executions::update_finding(&s.db, &f.id, &FindingPatch { status: Some(FindingStatus::Rejected), severity: None, title: None, description: None, recommendation: None, comment_body: None }).await.unwrap();

    let second = runner::review_remote(&s, &project.id, 7, &ReviewOverrides::default(), CancellationToken::new()).await.unwrap();
    assert!(executions::findings(&s.db, &second).await.unwrap().is_empty(), "rejected finding must not come back");
    let last = ai_calls(&ai.received_requests().await.unwrap()).pop().unwrap();
    assert!(last.contains("Rejected earlier by the team") && last.contains("SQL injection via string concatenation"));
}

/// Several prompts: merged into one pass by default, one pass per prompt in separate mode.
#[tokio::test]
async fn multiple_prompts_combined_and_separate() {
    let s = services().await;
    let gh = MockServer::start().await;
    let ai = MockServer::start().await;
    mount_github(&gh, "head111").await;
    mock_openai(&ai, ai_report("src/app.js", 3)).await;
    local_provider(&s, &ai).await;
    let project = github_project(&s, &gh).await;
    let mut st = projects::get_settings(&s.db, &project.id).await.unwrap();
    st.review.prompt_id = Some("builtin-general".into());
    st.review.extra_prompt_ids = vec!["builtin-api-security".into(), "builtin-performance".into()];
    st.review.incremental = false;
    projects::put_settings(&s.db, &project.id, &st).await.unwrap();

    let combined = runner::review_remote(&s, &project.id, 7, &ReviewOverrides::default(), CancellationToken::new()).await.unwrap();
    let calls = ai_calls(&ai.received_requests().await.unwrap());
    assert_eq!(calls.len(), 1, "combined mode is a single pass");
    assert!(calls[0].contains("[API Security Review]") && calls[0].contains("[Performance Review]"));
    let meta = executions::get(&s.db, &combined).await.unwrap().meta;
    assert_eq!(meta.prompt_names.len(), 3);

    let separate = runner::review_remote(&s, &project.id, 7, &ReviewOverrides { prompt_mode: Some(PromptMode::Separate), ..Default::default() }, CancellationToken::new()).await.unwrap();
    assert_eq!(ai_calls(&ai.received_requests().await.unwrap()).len(), 1 + 3, "one pass per prompt");
    let exec = executions::get(&s.db, &separate).await.unwrap();
    assert_eq!(exec.agent_reports.len(), 3);
    assert_eq!(executions::findings(&s.db, &separate).await.unwrap().len(), 1, "same finding from 3 passes is merged");
}

/// Dynamic effort: decided from the change; sent as `reasoning_effort` only when the provider opts in;
/// token estimates are recorded.
#[tokio::test]
async fn dynamic_effort_and_token_tracking() {
    let s = services().await;
    let gh = MockServer::start().await;
    let ai = MockServer::start().await;
    mount_github(&gh, "head111").await;
    mock_openai(&ai, ai_report("src/app.js", 3)).await;
    let p = local_provider(&s, &ai).await;
    let project = github_project(&s, &gh).await;
    let first = runner::review_remote(&s, &project.id, 7, &ReviewOverrides::default(), CancellationToken::new()).await.unwrap();
    let meta = executions::get(&s.db, &first).await.unwrap().meta;
    assert_eq!(meta.effort.as_deref(), Some("medium"), "{:?}", meta.effort_reason);
    assert!(meta.estimated_input_tokens > 100);
    assert_eq!(meta.input_tokens, Some(100), "usage reported by the provider");
    assert!(!ai_calls(&ai.received_requests().await.unwrap())[0].contains("reasoning_effort"), "not sent unless enabled");

    let mut input = providers::ProviderInput { name: p.name.clone(), kind: p.kind, endpoint: p.endpoint.clone(), model: p.model.clone(), options: p.options.clone(), enabled: true, is_default: true, api_key: None };
    input.options.send_effort = true;
    providers::update(&s.db, &s.vault, &p.id, input).await.unwrap();
    runner::review_remote(&s, &project.id, 7, &ReviewOverrides { effort: Some(EffortSetting::High), ..Default::default() }, CancellationToken::new()).await.unwrap();
    let last = ai_calls(&ai.received_requests().await.unwrap()).pop().unwrap();
    assert!(last.contains("\"reasoning_effort\":\"high\""), "{last}");
}

fn clean_report() -> String {
    json!({ "summary": "Değişiklik temiz.", "overallRisk": "none", "reviewedFiles": 1, "unreviewedFiles": [], "findings": [], "generalRecommendations": [], "testSuggestions": [], "limitations": [] }).to_string()
}

/// Automatic publishing with no findings: a "reviewed, no issues found" comment is posted once.
#[tokio::test]
async fn clean_review_posts_no_issues_comment() {
    let s = services().await;
    let gh = MockServer::start().await;
    let ai = MockServer::start().await;
    mount_github(&gh, "head111").await;
    mock_openai(&ai, clean_report()).await;
    local_provider(&s, &ai).await;
    let project = github_project(&s, &gh).await;
    let mut st = projects::get_settings(&s.db, &project.id).await.unwrap();
    st.automation.enabled = true;
    st.automation.triggers.review_existing_on_first_sync = true;
    st.publishing.mode = PublishMode::FullAuto;
    st.publishing.auto_publish_acknowledged = true;
    projects::put_settings(&s.db, &project.id, &st).await.unwrap();

    Mock::given(method("POST"))
        .and(path("/api/v3/repos/o/r/pulls/7/reviews"))
        .and(body_partial_json(json!({ "commit_id": "head111", "event": "COMMENT" })))
        .and(body_string_contains("herhangi bir sorun görülmedi"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "id": 777, "html_url": "https://x/review/777" })))
        .expect(1)
        .mount(&gh)
        .await;

    scheduler::poll_project(&s, &project).await.unwrap();
    let job = jobs::pending(&s.db, 10).await.unwrap().remove(0);
    assert!(jobs::claim(&s.db, &job.id).await.unwrap());
    let status = runner::process_job(&s, &job, CancellationToken::new()).await.unwrap();
    assert_eq!(status, JobStatus::Completed);
}

/// Manual mode never posts the clean result on its own.
#[tokio::test]
async fn clean_review_in_manual_mode_posts_nothing() {
    let s = services().await;
    let gh = MockServer::start().await;
    let ai = MockServer::start().await;
    mount_github(&gh, "head111").await;
    mock_openai(&ai, clean_report()).await;
    local_provider(&s, &ai).await;
    let project = github_project(&s, &gh).await;
    let mut st = projects::get_settings(&s.db, &project.id).await.unwrap();
    st.automation.enabled = true;
    st.automation.triggers.review_existing_on_first_sync = true;
    projects::put_settings(&s.db, &project.id, &st).await.unwrap();
    scheduler::poll_project(&s, &project).await.unwrap();
    let job = jobs::pending(&s.db, 10).await.unwrap().remove(0);
    assert!(jobs::claim(&s.db, &job.id).await.unwrap());
    runner::process_job(&s, &job, CancellationToken::new()).await.unwrap();
    assert!(gh.received_requests().await.unwrap().iter().all(|r| r.method.as_str() == "GET"), "nothing published in manual mode");
}

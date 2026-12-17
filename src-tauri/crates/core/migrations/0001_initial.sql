-- DiffMind initial schema. Credentials are never stored here: only vault reference keys.
PRAGMA foreign_keys = ON;

CREATE TABLE connections (
    id              TEXT PRIMARY KEY,
    platform        TEXT NOT NULL CHECK (platform IN ('github','gitlab')),
    name            TEXT NOT NULL,
    base_url        TEXT NOT NULL,
    username        TEXT,
    credential_ref  TEXT NOT NULL,
    status          TEXT NOT NULL DEFAULT 'unknown',
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);

CREATE TABLE projects (
    id              TEXT PRIMARY KEY,
    platform        TEXT NOT NULL CHECK (platform IN ('github','gitlab','local')),
    connection_id   TEXT REFERENCES connections(id) ON DELETE CASCADE,
    remote_id       TEXT NOT NULL,
    name            TEXT NOT NULL,
    namespace       TEXT NOT NULL DEFAULT '',
    default_branch  TEXT,
    web_url         TEXT,
    description     TEXT,
    languages_json  TEXT NOT NULL DEFAULT '[]',
    visibility      TEXT,
    favorite        INTEGER NOT NULL DEFAULT 0,
    local_path      TEXT,
    created_at      TEXT NOT NULL,
    last_synced_at  TEXT
);
CREATE UNIQUE INDEX ux_projects_identity ON projects(platform, IFNULL(connection_id, ''), remote_id);

CREATE TABLE project_settings (
    project_id      TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
    settings_json   TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);

CREATE TABLE automation_rules (
    project_id      TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
    enabled         INTEGER NOT NULL DEFAULT 0,
    paused          INTEGER NOT NULL DEFAULT 0,
    poll_interval_minutes INTEGER NOT NULL DEFAULT 5,
    rules_json      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);

CREATE TABLE sync_checkpoints (
    project_id      TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
    last_polled_at  TEXT,
    last_success_at TEXT,
    updated_cursor  TEXT,
    etag            TEXT,
    baseline_done   INTEGER NOT NULL DEFAULT 0,
    last_error      TEXT
);

CREATE TABLE ai_providers (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    kind            TEXT NOT NULL,
    endpoint        TEXT,
    model           TEXT,
    credential_ref  TEXT,
    options_json    TEXT NOT NULL DEFAULT '{}',
    enabled         INTEGER NOT NULL DEFAULT 1,
    is_default      INTEGER NOT NULL DEFAULT 0,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);

CREATE TABLE ai_models (
    id              TEXT PRIMARY KEY,
    provider_id     TEXT NOT NULL REFERENCES ai_providers(id) ON DELETE CASCADE,
    name            TEXT NOT NULL,
    fetched_at      TEXT NOT NULL,
    UNIQUE(provider_id, name)
);

CREATE TABLE prompts (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    description     TEXT,
    content         TEXT NOT NULL,
    language_filters_json TEXT NOT NULL DEFAULT '[]',
    categories_json TEXT NOT NULL DEFAULT '[]',
    severity_filters_json TEXT NOT NULL DEFAULT '[]',
    enabled         INTEGER NOT NULL DEFAULT 1,
    is_default      INTEGER NOT NULL DEFAULT 0,
    builtin         INTEGER NOT NULL DEFAULT 0,
    version         INTEGER NOT NULL DEFAULT 1,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);

CREATE TABLE prompt_versions (
    prompt_id       TEXT NOT NULL REFERENCES prompts(id) ON DELETE CASCADE,
    version         INTEGER NOT NULL,
    content         TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    PRIMARY KEY (prompt_id, version)
);

CREATE TABLE review_profiles (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    description     TEXT,
    provider_id     TEXT REFERENCES ai_providers(id) ON DELETE SET NULL,
    model           TEXT,
    prompt_id       TEXT REFERENCES prompts(id) ON DELETE SET NULL,
    categories_json TEXT NOT NULL DEFAULT '[]',
    min_severity    TEXT NOT NULL DEFAULT 'low',
    min_confidence  REAL NOT NULL DEFAULT 0.6,
    intensity       TEXT NOT NULL DEFAULT 'standard',
    context_scope   TEXT NOT NULL DEFAULT 'surrounding',
    excluded_files_json TEXT NOT NULL DEFAULT '[]',
    instructions    TEXT,
    comment_format  TEXT,
    version         INTEGER NOT NULL DEFAULT 1,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);

CREATE TABLE review_requests (
    id              TEXT PRIMARY KEY,
    project_id      TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    remote_id       TEXT NOT NULL,
    number          INTEGER NOT NULL,
    title           TEXT NOT NULL,
    author          TEXT NOT NULL,
    state           TEXT NOT NULL,
    draft           INTEGER NOT NULL DEFAULT 0,
    source_branch   TEXT NOT NULL,
    target_branch   TEXT NOT NULL,
    head_sha        TEXT NOT NULL,
    base_sha        TEXT,
    start_sha       TEXT,
    labels_json     TEXT NOT NULL DEFAULT '[]',
    web_url         TEXT,
    data_json       TEXT NOT NULL,
    remote_updated_at TEXT,
    synced_at       TEXT NOT NULL,
    UNIQUE(project_id, number)
);
CREATE INDEX ix_review_requests_project ON review_requests(project_id, state);

CREATE TABLE automation_jobs (
    id              TEXT PRIMARY KEY,
    project_id      TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    platform        TEXT NOT NULL,
    request_id      TEXT NOT NULL,
    request_number  INTEGER NOT NULL,
    head_sha        TEXT NOT NULL,
    base_sha        TEXT,
    trigger         TEXT NOT NULL,
    profile_id      TEXT,
    provider_id     TEXT,
    model           TEXT,
    prompt_version  TEXT,
    fingerprint     TEXT NOT NULL,
    status          TEXT NOT NULL,
    priority        INTEGER NOT NULL DEFAULT 0,
    created_at      TEXT NOT NULL,
    started_at      TEXT,
    completed_at    TEXT,
    failure_reason  TEXT,
    execution_id    TEXT,
    attempts        INTEGER NOT NULL DEFAULT 0,
    logs_json       TEXT NOT NULL DEFAULT '[]'
);
-- Idempotency: at most one non-failed/non-cancelled/non-skipped job per fingerprint.
CREATE UNIQUE INDEX ux_jobs_fingerprint_active ON automation_jobs(fingerprint)
    WHERE status NOT IN ('failed','cancelled','skipped');
CREATE INDEX ix_jobs_status ON automation_jobs(status, priority DESC, created_at);
CREATE INDEX ix_jobs_project ON automation_jobs(project_id, created_at DESC);

CREATE TABLE review_executions (
    id              TEXT PRIMARY KEY,
    job_id          TEXT REFERENCES automation_jobs(id) ON DELETE SET NULL,
    project_id      TEXT REFERENCES projects(id) ON DELETE CASCADE,
    request_number  INTEGER,
    request_title   TEXT,
    source          TEXT NOT NULL,
    provider_ids_json TEXT NOT NULL DEFAULT '[]',
    models_json     TEXT NOT NULL DEFAULT '[]',
    prompt_id       TEXT,
    prompt_version  INTEGER,
    profile_id      TEXT,
    status          TEXT NOT NULL,
    summary         TEXT,
    overall_risk    TEXT,
    head_sha        TEXT,
    base_sha        TEXT,
    start_sha       TEXT,
    limitations_json TEXT NOT NULL DEFAULT '[]',
    recommendations_json TEXT NOT NULL DEFAULT '[]',
    test_suggestions_json TEXT NOT NULL DEFAULT '[]',
    agent_reports_json TEXT NOT NULL DEFAULT '[]',
    diff_cache_json TEXT,
    error           TEXT,
    started_at      TEXT NOT NULL,
    completed_at    TEXT
);
CREATE INDEX ix_exec_project ON review_executions(project_id, request_number, started_at DESC);

CREATE TABLE review_files (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    execution_id    TEXT NOT NULL REFERENCES review_executions(id) ON DELETE CASCADE,
    path            TEXT NOT NULL,
    analyzed        INTEGER NOT NULL,
    reason          TEXT,
    additions       INTEGER NOT NULL DEFAULT 0,
    deletions       INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX ix_review_files_exec ON review_files(execution_id);

CREATE TABLE findings (
    id              TEXT PRIMARY KEY,
    execution_id    TEXT NOT NULL REFERENCES review_executions(id) ON DELETE CASCADE,
    external_id     TEXT,
    severity        TEXT NOT NULL,
    category        TEXT NOT NULL,
    title           TEXT NOT NULL,
    description     TEXT NOT NULL,
    file_path       TEXT NOT NULL,
    side            TEXT NOT NULL,
    start_line      INTEGER,
    end_line        INTEGER,
    evidence        TEXT NOT NULL DEFAULT '',
    evidence_verified INTEGER NOT NULL DEFAULT 0,
    impact          TEXT NOT NULL DEFAULT '',
    recommendation  TEXT NOT NULL DEFAULT '',
    confidence      REAL NOT NULL,
    actionable      INTEGER NOT NULL DEFAULT 1,
    status          TEXT NOT NULL DEFAULT 'open',
    mapping_json    TEXT,
    unmapped_reason TEXT,
    sources_json    TEXT NOT NULL DEFAULT '[]',
    comment_body    TEXT,
    fingerprint     TEXT NOT NULL,
    carried_over    INTEGER NOT NULL DEFAULT 0,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);
CREATE INDEX ix_findings_exec ON findings(execution_id);
CREATE INDEX ix_findings_fp ON findings(fingerprint);

CREATE TABLE published_comments (
    id              TEXT PRIMARY KEY,
    execution_id    TEXT NOT NULL REFERENCES review_executions(id) ON DELETE CASCADE,
    finding_id      TEXT REFERENCES findings(id) ON DELETE SET NULL,
    project_id      TEXT NOT NULL,
    request_number  INTEGER NOT NULL,
    head_sha        TEXT NOT NULL,
    kind            TEXT NOT NULL,
    dedupe_key      TEXT NOT NULL,
    remote_id       TEXT,
    url             TEXT,
    status          TEXT NOT NULL,
    error           TEXT,
    automatic       INTEGER NOT NULL DEFAULT 0,
    created_at      TEXT NOT NULL
);
CREATE INDEX ix_published_dedupe ON published_comments(project_id, request_number, dedupe_key, status);

CREATE TABLE app_settings (
    key             TEXT PRIMARY KEY,
    value_json      TEXT NOT NULL
);

CREATE TABLE audit_log (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    ts              TEXT NOT NULL,
    project_id      TEXT,
    action          TEXT NOT NULL,
    detail_json     TEXT NOT NULL DEFAULT '{}'
);
CREATE INDEX ix_audit_ts ON audit_log(ts DESC);

CREATE VIEW review_statistics AS
SELECT
    e.project_id                                   AS project_id,
    COUNT(DISTINCT e.id)                           AS executions,
    SUM(CASE WHEN e.status = 'completed' THEN 1 ELSE 0 END) AS completed,
    SUM(CASE WHEN e.status = 'failed' THEN 1 ELSE 0 END)    AS failed,
    (SELECT COUNT(*) FROM findings f JOIN review_executions e2 ON e2.id = f.execution_id WHERE e2.project_id IS e.project_id) AS findings,
    (SELECT COUNT(*) FROM published_comments p WHERE p.project_id IS e.project_id AND p.status = 'published') AS published
FROM review_executions e
GROUP BY e.project_id;

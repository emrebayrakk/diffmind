-- Project memory (cached structure summary + user notes) and per-execution cost metadata.
CREATE TABLE project_memory (
    project_id      TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
    digest          TEXT NOT NULL DEFAULT '',
    languages_json  TEXT NOT NULL DEFAULT '[]',
    frameworks_json TEXT NOT NULL DEFAULT '[]',
    file_count      INTEGER NOT NULL DEFAULT 0,
    notes           TEXT NOT NULL DEFAULT '',
    source_ref      TEXT,
    generated_at    TEXT
);

ALTER TABLE review_executions ADD COLUMN meta_json TEXT NOT NULL DEFAULT '{}';

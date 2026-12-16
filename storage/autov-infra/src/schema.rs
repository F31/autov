//! Versioned SQLite schema for the Base storage ports.
//!
//! Tables are grouped by their authoritative component (`project_*`,
//! `content_*`, `plan_*`, `job_*`, `policy_*`). Schema versions are recorded in
//! `schema_migrations`; a database written by a newer schema is rejected
//! instead of being silently opened. Job tables store only the reference to an
//! immutable Plan plus runtime state and execution evidence, never a second
//! execution graph.

/// Current persisted schema version.
pub const SCHEMA_VERSION: u32 = 4;

pub(crate) const SCHEMA_MIGRATIONS_DDL: &str = "
CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER PRIMARY KEY NOT NULL CHECK (version > 0),
    applied_at_ms INTEGER NOT NULL
);
";

pub(crate) struct Migration {
    pub(crate) version: u32,
    pub(crate) sql: &'static str,
}

pub(crate) const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        sql: SCHEMA_V1,
    },
    Migration {
        version: 2,
        sql: SCHEMA_V2,
    },
    Migration {
        version: 3,
        sql: SCHEMA_V3,
    },
    Migration {
        version: 4,
        sql: SCHEMA_V4,
    },
];

const SCHEMA_V1: &str = r#"
CREATE TABLE project_projects (
    project_id TEXT PRIMARY KEY NOT NULL,
    workspace_id TEXT NOT NULL,
    name TEXT NOT NULL,
    goal_json TEXT NOT NULL,
    head_revision_id TEXT NOT NULL,
    head_revision_number INTEGER NOT NULL CHECK (head_revision_number >= 0),
    aggregate_version INTEGER NOT NULL CHECK (aggregate_version >= 0),
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX project_projects_workspace_idx
    ON project_projects (workspace_id, created_at_ms, project_id);

CREATE TABLE project_revisions (
    revision_id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    revision_number INTEGER NOT NULL CHECK (revision_number >= 0),
    parent_revision_id TEXT,
    composition_json TEXT NOT NULL,
    adopted_artifacts_json TEXT NOT NULL,
    command_digest TEXT,
    idempotency_key TEXT,
    created_at_ms INTEGER NOT NULL,
    actor TEXT NOT NULL,
    UNIQUE (project_id, revision_number)
);
CREATE INDEX project_revisions_project_idx
    ON project_revisions (project_id, revision_number);

CREATE TABLE project_idempotency (
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    actor TEXT NOT NULL,
    idempotency_key TEXT NOT NULL,
    request_digest TEXT NOT NULL CHECK (length(request_digest) = 64),
    revision_id TEXT NOT NULL REFERENCES project_revisions (revision_id),
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (project_id, actor, idempotency_key)
);

CREATE TABLE content_assets (
    asset_id TEXT PRIMARY KEY NOT NULL,
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    media_type TEXT NOT NULL,
    byte_len INTEGER NOT NULL CHECK (byte_len >= 0),
    original_name TEXT,
    rights_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX content_assets_hash_idx ON content_assets (content_hash);

CREATE TABLE content_artifacts (
    artifact_id TEXT PRIMARY KEY NOT NULL,
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    media_type TEXT NOT NULL,
    byte_len INTEGER NOT NULL CHECK (byte_len >= 0),
    kind TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX content_artifacts_hash_idx ON content_artifacts (content_hash);

CREATE TABLE plan_plans (
    plan_id TEXT PRIMARY KEY NOT NULL,
    plan_json TEXT NOT NULL
);

CREATE TABLE job_jobs (
    job_id TEXT PRIMARY KEY NOT NULL,
    plan_id TEXT NOT NULL REFERENCES plan_plans (plan_id),
    plan_hash TEXT NOT NULL CHECK (length(plan_hash) = 64),
    kind TEXT NOT NULL,
    state TEXT NOT NULL,
    progress_json TEXT NOT NULL,
    cancel_requested INTEGER NOT NULL CHECK (cancel_requested IN (0, 1)),
    aggregate_version INTEGER NOT NULL CHECK (aggregate_version >= 0),
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    terminal_reason TEXT
);
CREATE INDEX job_jobs_plan_idx ON job_jobs (plan_id);

CREATE TABLE job_attempts (
    job_id TEXT NOT NULL REFERENCES job_jobs (job_id),
    plan_node_id TEXT NOT NULL,
    attempt_no INTEGER NOT NULL CHECK (attempt_no >= 0),
    state TEXT NOT NULL,
    lease_epoch INTEGER NOT NULL CHECK (lease_epoch >= 0),
    lease_ref TEXT,
    checkpoint_ref TEXT,
    result_refs_json TEXT NOT NULL,
    error_json TEXT,
    started_at_ms INTEGER,
    ended_at_ms INTEGER,
    PRIMARY KEY (job_id, plan_node_id, attempt_no)
);

CREATE TABLE job_leases (
    lease_id TEXT PRIMARY KEY NOT NULL,
    job_id TEXT NOT NULL REFERENCES job_jobs (job_id),
    plan_node_id TEXT NOT NULL,
    attempt_no INTEGER NOT NULL CHECK (attempt_no >= 0),
    lease_epoch INTEGER NOT NULL CHECK (lease_epoch >= 0),
    expires_at_ms INTEGER NOT NULL
);
CREATE INDEX job_leases_latest_idx
    ON job_leases (job_id, plan_node_id, lease_epoch DESC, attempt_no DESC);

CREATE TABLE policy_grants (
    grant_id TEXT PRIMARY KEY NOT NULL,
    grant_json TEXT NOT NULL
);

CREATE TABLE policy_budget_entries (
    entry_id TEXT PRIMARY KEY NOT NULL,
    entry_json TEXT NOT NULL
);
"#;

const SCHEMA_V2: &str = r#"
CREATE TABLE event_outbox (
    event_id TEXT PRIMARY KEY NOT NULL,
    event_type TEXT NOT NULL,
    occurred_at_ms INTEGER NOT NULL,
    event_json TEXT NOT NULL,
    dispatched_at_ms INTEGER
);
CREATE INDEX event_outbox_pending_idx
    ON event_outbox (dispatched_at_ms, occurred_at_ms, event_id);
"#;

const SCHEMA_V3: &str = r#"
CREATE TABLE event_deliveries (
    event_id TEXT NOT NULL REFERENCES event_outbox (event_id),
    consumer TEXT NOT NULL,
    consumed_at_ms INTEGER NOT NULL,
    PRIMARY KEY (event_id, consumer)
);
CREATE INDEX event_deliveries_consumer_idx
    ON event_deliveries (consumer, consumed_at_ms);
"#;

const SCHEMA_V4: &str = r#"
CREATE TABLE content_import_reports (
    job_id TEXT PRIMARY KEY NOT NULL REFERENCES job_jobs (job_id),
    import_id TEXT NOT NULL UNIQUE,
    plan_id TEXT NOT NULL,
    report_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX content_import_reports_plan_idx
    ON content_import_reports (plan_id);
"#;

//! Versioned SQLite schema for the Base storage ports.
//!
//! Tables are grouped by their authoritative component (`project_*`,
//! `content_*`, `plan_*`, `job_*`, `policy_*`). Schema versions are recorded in
//! `schema_migrations`; a database written by a newer schema is rejected
//! instead of being silently opened. Job tables store only the reference to an
//! immutable Plan plus runtime state and execution evidence, never a second
//! execution graph.

/// Current persisted schema version.
pub const SCHEMA_VERSION: u32 = 15;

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
    Migration {
        version: 5,
        sql: SCHEMA_V5,
    },
    Migration {
        version: 6,
        sql: SCHEMA_V6,
    },
    Migration {
        version: 7,
        sql: SCHEMA_V7,
    },
    Migration {
        version: 8,
        sql: SCHEMA_V8,
    },
    Migration {
        version: 9,
        sql: SCHEMA_V9,
    },
    Migration {
        version: 10,
        sql: SCHEMA_V10,
    },
    Migration {
        version: 11,
        sql: SCHEMA_V11,
    },
    Migration {
        version: 12,
        sql: SCHEMA_V12,
    },
    Migration {
        version: 13,
        sql: SCHEMA_V13,
    },
    Migration {
        version: 14,
        sql: SCHEMA_V14,
    },
    Migration {
        version: 15,
        sql: SCHEMA_V15,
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

const SCHEMA_V5: &str = r#"
ALTER TABLE content_assets
    ADD COLUMN asset_kind TEXT NOT NULL DEFAULT 'source_asset';

CREATE TABLE content_representations (
    representation_id TEXT PRIMARY KEY NOT NULL,
    asset_id TEXT NOT NULL REFERENCES content_assets (asset_id),
    artifact_id TEXT REFERENCES content_artifacts (artifact_id),
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    purpose TEXT NOT NULL,
    representation_kind TEXT NOT NULL,
    media_type TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX content_representations_asset_idx
    ON content_representations (asset_id);

CREATE TABLE content_asset_usages (
    usage_id TEXT PRIMARY KEY NOT NULL,
    asset_id TEXT NOT NULL REFERENCES content_assets (asset_id),
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    representation_id TEXT REFERENCES content_representations (representation_id),
    purpose TEXT NOT NULL,
    project_id TEXT REFERENCES project_projects (project_id),
    revision_id TEXT REFERENCES project_revisions (revision_id),
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX content_asset_usages_asset_idx
    ON content_asset_usages (asset_id);
CREATE INDEX content_asset_usages_revision_idx
    ON content_asset_usages (revision_id);

CREATE TABLE content_asset_relations (
    relation_id TEXT PRIMARY KEY NOT NULL,
    from_asset_id TEXT NOT NULL REFERENCES content_assets (asset_id),
    from_content_hash TEXT NOT NULL CHECK (length(from_content_hash) = 64),
    to_asset_id TEXT NOT NULL REFERENCES content_assets (asset_id),
    to_content_hash TEXT NOT NULL CHECK (length(to_content_hash) = 64),
    relation_kind TEXT NOT NULL,
    project_id TEXT REFERENCES project_projects (project_id),
    revision_id TEXT REFERENCES project_revisions (revision_id),
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX content_asset_relations_from_idx
    ON content_asset_relations (from_asset_id);
CREATE INDEX content_asset_relations_to_idx
    ON content_asset_relations (to_asset_id);
"#;

const SCHEMA_V6: &str = r#"
CREATE TABLE content_import_sessions (
    import_id TEXT PRIMARY KEY NOT NULL,
    job_id TEXT NOT NULL REFERENCES job_jobs (job_id),
    plan_id TEXT NOT NULL REFERENCES plan_plans (plan_id),
    source_kind TEXT NOT NULL,
    source_name TEXT NOT NULL,
    purpose TEXT NOT NULL,
    state TEXT NOT NULL,
    asset_id TEXT REFERENCES content_assets (asset_id),
    content_hash TEXT CHECK (content_hash IS NULL OR length(content_hash) = 64),
    media_type TEXT,
    byte_len INTEGER CHECK (byte_len IS NULL OR byte_len >= 0),
    error TEXT,
    created_at_ms INTEGER NOT NULL,
    closed_at_ms INTEGER
);
CREATE INDEX content_import_sessions_job_idx
    ON content_import_sessions (job_id, created_at_ms);
"#;

const SCHEMA_V7: &str = r#"
CREATE TABLE content_knowledge_entries (
    knowledge_id TEXT PRIMARY KEY NOT NULL,
    kind TEXT NOT NULL,
    scope TEXT NOT NULL,
    project_id TEXT REFERENCES project_projects (project_id),
    source_ref TEXT NOT NULL,
    source_hash TEXT NOT NULL CHECK (length(source_hash) = 64),
    locator TEXT NOT NULL,
    version INTEGER NOT NULL CHECK (version > 0),
    status TEXT NOT NULL,
    applicability_json TEXT NOT NULL,
    rights_ref TEXT NOT NULL,
    review_ref TEXT,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    tags_json TEXT NOT NULL,
    keywords_json TEXT NOT NULL,
    search_text TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    CHECK (
        (scope = 'workspace' AND project_id IS NULL)
        OR (scope = 'project' AND project_id IS NOT NULL)
    )
);
CREATE INDEX content_knowledge_entries_project_idx
    ON content_knowledge_entries (project_id, status, knowledge_id);
CREATE INDEX content_knowledge_entries_status_idx
    ON content_knowledge_entries (status, knowledge_id);
"#;

const SCHEMA_V8: &str = r#"
CREATE TABLE content_retention_roots (
    target_kind TEXT NOT NULL CHECK (target_kind IN ('asset', 'artifact')),
    target_id TEXT NOT NULL,
    root_kind TEXT NOT NULL CHECK (root_kind IN ('user_lock', 'delivered_artifact')),
    reason TEXT NOT NULL,
    created_by TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (target_kind, target_id, root_kind),
    CHECK (
        root_kind != 'delivered_artifact'
        OR target_kind = 'artifact'
    )
);
CREATE INDEX content_retention_roots_target_idx
    ON content_retention_roots (target_kind, target_id);
"#;

const SCHEMA_V9: &str = r#"
CREATE TABLE policy_epochs (
    workspace_id TEXT PRIMARY KEY NOT NULL,
    epoch INTEGER NOT NULL CHECK (epoch > 0)
);
"#;

const SCHEMA_V10: &str = r#"
CREATE TABLE delivery_acceptance_reports (
    acceptance_id TEXT PRIMARY KEY NOT NULL,
    job_id TEXT NOT NULL UNIQUE REFERENCES job_jobs (job_id),
    report_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
"#;

const SCHEMA_V11: &str = r#"
CREATE TABLE delivery_export_receipts (
    receipt_id TEXT PRIMARY KEY NOT NULL,
    job_id TEXT NOT NULL REFERENCES job_jobs (job_id),
    receipt_json TEXT NOT NULL,
    exported_at_ms INTEGER NOT NULL
);

CREATE INDEX delivery_export_receipts_job_idx
    ON delivery_export_receipts (job_id, exported_at_ms);
"#;

const SCHEMA_V12: &str = r#"
CREATE TABLE plan_estimates (
    estimate_id TEXT PRIMARY KEY NOT NULL,
    plan_id TEXT NOT NULL,
    estimate_json TEXT NOT NULL,
    observed_at_ms INTEGER NOT NULL
);

CREATE INDEX plan_estimates_plan_idx
    ON plan_estimates (plan_id, observed_at_ms);

CREATE TABLE plan_route_decisions (
    decision_id TEXT PRIMARY KEY NOT NULL,
    plan_id TEXT NOT NULL,
    decision_json TEXT NOT NULL,
    observed_at_ms INTEGER NOT NULL
);

CREATE INDEX plan_route_decisions_plan_idx
    ON plan_route_decisions (plan_id, observed_at_ms);
"#;

const SCHEMA_V13: &str = r#"
CREATE TABLE capability_registry_snapshots (
    snapshot_hash TEXT PRIMARY KEY NOT NULL,
    snapshot_json TEXT NOT NULL,
    captured_at_ms INTEGER NOT NULL
);

CREATE INDEX capability_registry_snapshots_captured_idx
    ON capability_registry_snapshots (captured_at_ms);
"#;

const SCHEMA_V14: &str = r#"
CREATE TABLE job_remote_operations (
    operation_id TEXT PRIMARY KEY NOT NULL,
    job_id TEXT NOT NULL REFERENCES job_jobs (job_id),
    plan_node_id TEXT NOT NULL,
    attempt_no INTEGER NOT NULL CHECK (attempt_no > 0),
    lease_epoch INTEGER NOT NULL CHECK (lease_epoch >= 0),
    provider TEXT NOT NULL,
    request_fingerprint TEXT NOT NULL CHECK (length(request_fingerprint) = 64),
    provider_task_id TEXT,
    state TEXT NOT NULL,
    budget_entry_id TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    resolved_at_ms INTEGER,
    error_json TEXT,
    FOREIGN KEY (job_id, plan_node_id, attempt_no)
        REFERENCES job_attempts (job_id, plan_node_id, attempt_no)
);
CREATE INDEX job_remote_operations_job_idx
    ON job_remote_operations (job_id, created_at_ms);
CREATE INDEX job_remote_operations_unknown_idx
    ON job_remote_operations (state, updated_at_ms);
"#;

const SCHEMA_V15: &str = r#"
CREATE TABLE content_component_packs (
    pack_id TEXT NOT NULL,
    version TEXT NOT NULL,
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    manifest_json TEXT NOT NULL,
    review_ref TEXT NOT NULL,
    registered_at_ms INTEGER NOT NULL CHECK (registered_at_ms > 0),
    PRIMARY KEY (pack_id, version),
    UNIQUE (content_hash)
);
CREATE INDEX content_component_packs_registered_idx
    ON content_component_packs (registered_at_ms, pack_id, version);
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    #[test]
    fn schema_v6_preserves_existing_assets_and_adds_import_tables() {
        let connection = Connection::open_in_memory().expect("open in-memory sqlite");
        connection
            .execute_batch(SCHEMA_MIGRATIONS_DDL)
            .expect("create migrations table");
        for migration in MIGRATIONS.iter().filter(|migration| migration.version <= 4) {
            connection
                .execute_batch(migration.sql)
                .expect("apply pre-v5 migration");
        }
        connection
            .execute(
                "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
                rusqlite::params![4_i64, 1_i64],
            )
            .expect("record v4 migration");
        let hash = "a".repeat(64);
        connection
            .execute(
                "INSERT INTO content_assets (
                    asset_id, content_hash, media_type, byte_len, original_name, rights_json,
                    created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![
                    "legacy-asset",
                    hash,
                    "image/png",
                    1_i64,
                    "legacy.png",
                    "{}",
                    1_i64
                ],
            )
            .expect("insert v4 asset");
        let migration = MIGRATIONS
            .iter()
            .find(|migration| migration.version == 5)
            .expect("v5 migration");
        connection.execute_batch(migration.sql).expect("apply v5");
        let kind: String = connection
            .query_row(
                "SELECT asset_kind FROM content_assets WHERE asset_id = 'legacy-asset'",
                [],
                |row| row.get(0),
            )
            .expect("read migrated asset kind");
        assert_eq!(kind, "source_asset");
        for table in [
            "content_representations",
            "content_asset_usages",
            "content_asset_relations",
        ] {
            let count: i64 = connection
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    rusqlite::params![table],
                    |row| row.get(0),
                )
                .expect("read sqlite_master");
            assert_eq!(count, 1, "missing table {table}");
        }
        let migration = MIGRATIONS
            .iter()
            .find(|migration| migration.version == 6)
            .expect("v6 migration");
        connection.execute_batch(migration.sql).expect("apply v6");
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'content_import_sessions'",
                [],
                |row| row.get(0),
            )
            .expect("read sqlite_master");
        assert_eq!(count, 1, "missing import sessions table");
        let migration = MIGRATIONS
            .iter()
            .find(|migration| migration.version == 7)
            .expect("v7 migration");
        connection.execute_batch(migration.sql).expect("apply v7");
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'content_knowledge_entries'",
                [],
                |row| row.get(0),
            )
            .expect("read sqlite_master");
        assert_eq!(count, 1, "missing knowledge entries table");
        let migration = MIGRATIONS
            .iter()
            .find(|migration| migration.version == 8)
            .expect("v8 migration");
        connection.execute_batch(migration.sql).expect("apply v8");
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'content_retention_roots'",
                [],
                |row| row.get(0),
            )
            .expect("read sqlite_master");
        assert_eq!(count, 1, "missing retention roots table");
        let migration = MIGRATIONS
            .iter()
            .find(|migration| migration.version == 9)
            .expect("v9 migration");
        connection.execute_batch(migration.sql).expect("apply v9");
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'policy_epochs'",
                [],
                |row| row.get(0),
            )
            .expect("read sqlite_master");
        assert_eq!(count, 1, "missing policy epochs table");
        let migration = MIGRATIONS
            .iter()
            .find(|migration| migration.version == 10)
            .expect("v10 migration");
        connection.execute_batch(migration.sql).expect("apply v10");
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'delivery_acceptance_reports'",
                [],
                |row| row.get(0),
            )
            .expect("read sqlite_master");
        assert_eq!(count, 1, "missing acceptance reports table");
        let migration = MIGRATIONS
            .iter()
            .find(|migration| migration.version == 11)
            .expect("v11 migration");
        connection.execute_batch(migration.sql).expect("apply v11");
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'delivery_export_receipts'",
                [],
                |row| row.get(0),
            )
            .expect("read sqlite_master");
        assert_eq!(count, 1, "missing export receipts table");
        let migration = MIGRATIONS
            .iter()
            .find(|migration| migration.version == 12)
            .expect("v12 migration");
        connection.execute_batch(migration.sql).expect("apply v12");
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name IN ('plan_estimates', 'plan_route_decisions')",
                [],
                |row| row.get(0),
            )
            .expect("read sqlite_master");
        assert_eq!(count, 2, "missing plan observation tables");
        let migration = MIGRATIONS
            .iter()
            .find(|migration| migration.version == 13)
            .expect("v13 migration");
        connection.execute_batch(migration.sql).expect("apply v13");
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name = 'capability_registry_snapshots'",
                [],
                |row| row.get(0),
            )
            .expect("read sqlite_master");
        assert_eq!(count, 1, "missing capability registry snapshots table");
        let migration = MIGRATIONS
            .iter()
            .find(|migration| migration.version == 14)
            .expect("v14 migration");
        connection.execute_batch(migration.sql).expect("apply v14");
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name = 'job_remote_operations'",
                [],
                |row| row.get(0),
            )
            .expect("read sqlite_master");
        assert_eq!(count, 1, "missing remote operations table");
        let migration = MIGRATIONS
            .iter()
            .find(|migration| migration.version == 15)
            .expect("v15 migration");
        connection.execute_batch(migration.sql).expect("apply v15");
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name = 'content_component_packs'",
                [],
                |row| row.get(0),
            )
            .expect("read sqlite_master");
        assert_eq!(count, 1, "missing component packs table");
    }
}

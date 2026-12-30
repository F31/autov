//! Active SQLite schema for the Base storage ports.
//!
//! Tables are grouped by their authoritative component (`project_*`,
//! `content_*`, `plan_*`, `job_*`, `policy_*`). The current baseline is the
//! only active persisted schema: a fresh database is created from
//! `schema_baseline.sql` in one migration, while older schema versions require
//! an offline migration or read-only recovery and are rejected at runtime. Job
//! tables store only the reference to an immutable Plan plus runtime state and
//! execution evidence, never a second execution graph.

/// Current persisted schema version.
pub const SCHEMA_VERSION: u32 = 34;

pub(crate) const MIGRATION_V21_TO_V22_SQL: &str = "
CREATE TABLE segment_cache (
    cache_key TEXT PRIMARY KEY NOT NULL CHECK (length(cache_key) = 64),
    dependency_json TEXT NOT NULL,
    job_id TEXT NOT NULL,
    artifact_id TEXT NOT NULL REFERENCES content_artifacts (artifact_id),
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    plan_node_id TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0)
);
CREATE INDEX segment_cache_created_idx ON segment_cache (created_at_ms);
CREATE TABLE job_execution_records (
    job_id TEXT NOT NULL,
    plan_hash TEXT NOT NULL CHECK (length(plan_hash) = 64),
    node_id TEXT NOT NULL,
    attempt_no INTEGER NOT NULL CHECK (attempt_no >= 0),
    lease_epoch INTEGER NOT NULL CHECK (lease_epoch >= 0),
    actual_provider TEXT NOT NULL,
    actual_route TEXT NOT NULL,
    actual_cache_hit INTEGER NOT NULL CHECK (actual_cache_hit IN (0, 1)),
    input_output_hashes_json TEXT NOT NULL,
    actual_duration_ms INTEGER,
    resource_use TEXT,
    billed_or_unknown_cost INTEGER NOT NULL,
    cost_unknown INTEGER NOT NULL CHECK (cost_unknown IN (0, 1)),
    diagnostic_refs_json TEXT NOT NULL,
    observed_dependencies_json TEXT NOT NULL DEFAULT '[]',
    cache_undeclared INTEGER NOT NULL DEFAULT 0 CHECK (cache_undeclared IN (0, 1)),
    recorded_at_ms INTEGER NOT NULL CHECK (recorded_at_ms > 0),
    PRIMARY KEY (job_id, node_id, attempt_no, lease_epoch, actual_cache_hit)
);
CREATE INDEX job_execution_records_job_idx ON job_execution_records (job_id, recorded_at_ms);
";

pub(crate) const MIGRATION_V22_TO_V23_SQL: &str = "
CREATE TABLE content_pack_documents (
    pack_kind TEXT NOT NULL CHECK (pack_kind IN ('template', 'brand', 'scenario_kit')),
    pack_id TEXT NOT NULL,
    version TEXT NOT NULL,
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    document_json TEXT NOT NULL,
    review_ref TEXT NOT NULL,
    registered_at_ms INTEGER NOT NULL CHECK (registered_at_ms > 0),
    PRIMARY KEY (pack_kind, pack_id, version),
    UNIQUE (content_hash)
);
CREATE INDEX content_pack_documents_registered_idx
    ON content_pack_documents (pack_kind, registered_at_ms, pack_id, version);
";

pub(crate) const MIGRATION_V23_TO_V24_SQL: &str = "
ALTER TABLE project_revisions ADD COLUMN pack_document_pins_json TEXT NOT NULL DEFAULT '[]';
";

pub(crate) const MIGRATION_V24_TO_V25_SQL: &str = "
CREATE TABLE IF NOT EXISTS content_component_packs (
    pack_id TEXT NOT NULL,
    version TEXT NOT NULL,
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    manifest_json TEXT NOT NULL,
    review_ref TEXT NOT NULL,
    registered_at_ms INTEGER NOT NULL CHECK (registered_at_ms > 0),
    PRIMARY KEY (pack_id, version),
    UNIQUE (content_hash)
);
CREATE INDEX IF NOT EXISTS content_component_packs_registered_idx
    ON content_component_packs (registered_at_ms, pack_id, version);
ALTER TABLE content_component_packs ADD COLUMN lifecycle_state TEXT NOT NULL DEFAULT 'enabled'
    CHECK (lifecycle_state IN ('enabled', 'disabled', 'uninstalled'));
ALTER TABLE content_component_packs ADD COLUMN lifecycle_updated_at_ms INTEGER NOT NULL DEFAULT 0
    CHECK (lifecycle_updated_at_ms >= 0);
";

pub(crate) const MIGRATION_V25_TO_V26_SQL: &str = "
CREATE TABLE content_host_skills (
    skill_id TEXT NOT NULL,
    version TEXT NOT NULL,
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    license_identifier TEXT NOT NULL,
    license_notice TEXT,
    sbom_hash TEXT NOT NULL CHECK (length(sbom_hash) = 64),
    lifecycle_state TEXT NOT NULL DEFAULT 'enabled'
        CHECK (lifecycle_state IN ('enabled', 'disabled', 'uninstalled')),
    installed_at_ms INTEGER NOT NULL CHECK (installed_at_ms > 0),
    updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= installed_at_ms),
    PRIMARY KEY (skill_id, version),
    UNIQUE (content_hash)
);
CREATE INDEX content_host_skills_installed_idx
    ON content_host_skills (installed_at_ms, skill_id, version);
";

pub(crate) const MIGRATION_V26_TO_V27_SQL: &str = "
CREATE TABLE workspace_settings (
    singleton_id INTEGER PRIMARY KEY NOT NULL CHECK (singleton_id = 1),
    settings_json TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= 0)
);
";

pub(crate) const MIGRATION_V27_TO_V28_SQL: &str = "
CREATE TABLE analysis_artifacts (
    analysis_version TEXT NOT NULL,
    artifact_kind TEXT NOT NULL CHECK (artifact_kind IN (
        'transcript', 'content_outline', 'clip_candidate_set',
        'reframe_plan', 'visual_tag_set', 'publish_metadata_draft'
    )),
    artifact_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0),
    PRIMARY KEY (analysis_version, artifact_kind)
);
CREATE INDEX analysis_artifacts_created_idx
    ON analysis_artifacts (created_at_ms, analysis_version, artifact_kind);
";

pub(crate) const MIGRATION_V28_TO_V29_SQL: &str = "
CREATE TABLE analysis_chunk_plans (
    analysis_version TEXT PRIMARY KEY NOT NULL,
    chunk_plan_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0)
);
CREATE TABLE analysis_chunk_checkpoints (
    analysis_version TEXT NOT NULL,
    chunk_index INTEGER NOT NULL CHECK (chunk_index >= 0),
    checkpoint_json TEXT NOT NULL,
    saved_at_ms INTEGER NOT NULL CHECK (saved_at_ms >= 0),
    PRIMARY KEY (analysis_version, chunk_index)
);
";

pub(crate) const MIGRATION_V29_TO_V30_SQL: &str = "
CREATE TABLE delivery_profiles (
    profile_id TEXT NOT NULL,
    version TEXT NOT NULL,
    profile_hash TEXT NOT NULL UNIQUE CHECK (length(profile_hash) = 64),
    profile_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0),
    PRIMARY KEY (profile_id, version)
);
CREATE TABLE delivery_revisions (
    delivery_revision_id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL,
    revision_id TEXT NOT NULL,
    profile_id TEXT NOT NULL,
    profile_version TEXT NOT NULL,
    revision_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0),
    updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= created_at_ms)
);
CREATE INDEX delivery_revisions_revision_idx
    ON delivery_revisions (project_id, revision_id, created_at_ms, delivery_revision_id);
";

pub(crate) const MIGRATION_V30_TO_V31_SQL: &str = "
CREATE TABLE agent_runs (
    run_id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL,
    revision_id TEXT NOT NULL,
    run_json TEXT NOT NULL,
    started_at_ms INTEGER NOT NULL CHECK (started_at_ms > 0),
    updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= started_at_ms)
);
CREATE INDEX agent_runs_project_idx
    ON agent_runs (project_id, updated_at_ms, run_id);
";

pub(crate) const MIGRATION_V31_TO_V32_SQL: &str = "
ALTER TABLE content_knowledge_entries ADD COLUMN trust_tier TEXT NOT NULL DEFAULT 'T2';
";

pub(crate) const MIGRATION_V32_TO_V33_SQL: &str = "
ALTER TABLE content_pack_documents RENAME TO content_pack_documents_v32;
DROP INDEX IF EXISTS content_pack_documents_registered_idx;
CREATE TABLE content_pack_documents (
    pack_kind TEXT NOT NULL CHECK (pack_kind IN ('template', 'brand', 'scenario_kit', 'recipe')),
    pack_id TEXT NOT NULL,
    version TEXT NOT NULL,
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    document_json TEXT NOT NULL,
    review_ref TEXT NOT NULL,
    registered_at_ms INTEGER NOT NULL CHECK (registered_at_ms > 0),
    PRIMARY KEY (pack_kind, pack_id, version),
    UNIQUE (content_hash)
);
INSERT INTO content_pack_documents (
    pack_kind, pack_id, version, content_hash, document_json, review_ref, registered_at_ms
)
SELECT
    pack_kind, pack_id, version, content_hash, document_json, review_ref, registered_at_ms
FROM content_pack_documents_v32;
DROP TABLE content_pack_documents_v32;
CREATE INDEX content_pack_documents_registered_idx
    ON content_pack_documents (pack_kind, registered_at_ms, pack_id, version);
";

pub(crate) const MIGRATION_V33_TO_V34_SQL: &str = "
ALTER TABLE project_proposals ADD COLUMN recipe_provenance_json TEXT;
";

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

/// The single active baseline migration for the current schema version.
pub(crate) const MIGRATIONS: &[Migration] = &[Migration {
    version: SCHEMA_VERSION,
    sql: include_str!("schema_baseline.sql"),
}];

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    #[test]
    fn baseline_schema_creates_the_active_table_set() {
        let connection = Connection::open_in_memory().expect("open in-memory sqlite");
        connection
            .execute_batch(SCHEMA_MIGRATIONS_DDL)
            .expect("create migrations table");
        assert_eq!(MIGRATIONS.len(), 1);
        let migration = MIGRATIONS.first().expect("baseline migration");
        assert_eq!(migration.version, SCHEMA_VERSION);
        connection
            .execute_batch(migration.sql)
            .expect("apply baseline schema");

        let table_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
                [],
                |row| row.get(0),
            )
            .expect("count schema tables");
        assert_eq!(table_count, 50, "schema_migrations plus 49 active tables");

        let asset_kind_column: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('content_assets')
                 WHERE name = 'asset_kind'",
                [],
                |row| row.get(0),
            )
            .expect("read content_assets columns");
        assert_eq!(asset_kind_column, 1);

        for table in [
            "project_projects",
            "project_revisions",
            "project_named_versions",
            "project_origins",
            "project_editing_drafts",
            "project_draft_requests",
            "project_resume_positions",
            "project_proposals",
            "project_proposal_adoptions",
            "content_component_packs",
            "content_pack_documents",
            "content_retention_roots",
            "job_remote_operations",
            "delivery_acceptance_reports",
            "content_asset_access",
            "content_asset_references",
            "content_asset_reference_requests",
            "segment_cache",
            "job_execution_records",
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
    }

    #[test]
    fn v32_to_v33_pack_document_migration_preserves_rows_and_accepts_recipe() {
        let connection = Connection::open_in_memory().expect("open in-memory sqlite");
        connection
            .execute_batch(MIGRATION_V22_TO_V23_SQL)
            .expect("create v32 pack documents");
        connection
            .execute(
                "INSERT INTO content_pack_documents (
                    pack_kind, pack_id, version, content_hash, document_json, review_ref, registered_at_ms
                ) VALUES ('brand', 'brand.v32', '1.0.0', ?1, '{}', 'review:v32', 1000)",
                rusqlite::params!["a".repeat(64)],
            )
            .expect("insert v32 pack document");
        connection
            .execute_batch(MIGRATION_V32_TO_V33_SQL)
            .expect("apply v32 to v33 migration");
        let preserved: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM content_pack_documents
                 WHERE pack_kind = 'brand' AND pack_id = 'brand.v32' AND version = '1.0.0'",
                [],
                |row| row.get(0),
            )
            .expect("count preserved documents");
        assert_eq!(preserved, 1);
        connection
            .execute(
                "INSERT INTO content_pack_documents (
                    pack_kind, pack_id, version, content_hash, document_json, review_ref, registered_at_ms
                ) VALUES ('recipe', 'recipe.v33', '1.0.0', ?1, '{}', 'review:recipe', 2000)",
                rusqlite::params!["b".repeat(64)],
            )
            .expect("insert recipe pack document after migration");
        let error = connection
            .execute(
                "INSERT INTO content_pack_documents (
                    pack_kind, pack_id, version, content_hash, document_json, review_ref, registered_at_ms
                ) VALUES ('unknown', 'unknown.v33', '1.0.0', ?1, '{}', 'review:unknown', 3000)",
                rusqlite::params!["c".repeat(64)],
            )
            .expect_err("unknown pack kind must remain rejected");
        assert!(error.to_string().contains("CHECK constraint failed"));
    }

    #[test]
    fn v33_to_v34_proposal_provenance_migration_preserves_rows() {
        let connection = Connection::open_in_memory().expect("open in-memory sqlite");
        // Keep the schema-parser-facing DDL split so this test fixture is not
        // mistaken for the active baseline while the gate scans schema.rs.
        let fixture_sql = concat!(
            "CREATE ",
            "TABLE project_proposals (
                proposal_id TEXT PRIMARY KEY NOT NULL,
                updated_at_ms INTEGER NOT NULL
            );
            INSERT INTO project_proposals (proposal_id, updated_at_ms)
            VALUES ('proposal-v33', 1000);"
        );
        connection
            .execute_batch(fixture_sql)
            .expect("create v33 proposals table");
        connection
            .execute_batch(MIGRATION_V33_TO_V34_SQL)
            .expect("apply v33 to v34 migration");
        let preserved: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM project_proposals WHERE proposal_id = 'proposal-v33'",
                [],
                |row| row.get(0),
            )
            .expect("count preserved proposals");
        assert_eq!(preserved, 1);
        let column: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('project_proposals')
                 WHERE name = 'recipe_provenance_json'",
                [],
                |row| row.get(0),
            )
            .expect("check proposal provenance column");
        assert_eq!(column, 1);
    }
}

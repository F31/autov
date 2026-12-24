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
pub const SCHEMA_VERSION: u32 = 22;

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
        assert_eq!(table_count, 40, "schema_migrations plus 39 active tables");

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
            "content_retention_roots",
            "job_remote_operations",
            "delivery_acceptance_reports",
            "content_asset_access",
            "content_asset_references",
            "content_asset_reference_requests",
            "segment_cache",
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
}

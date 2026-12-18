//! One-time offline database migrations. The Core Host never runs these
//! transformations at startup: an older database is rejected by
//! [`crate::SqliteUnitOfWork::open`] and must be upgraded with this explicit
//! offline entry point after a consistent backup.
//!
//! The current migration upgrades the previous V0.9.6 baseline (schema 15) to
//! the active schema version. Blob files are not rewritten by this migration;
//! callers should use the workspace backup path for blob coverage.

use crate::schema::SCHEMA_VERSION;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use rusqlite::{params, Connection, TransactionBehavior};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const SOURCE_SCHEMA_VERSION: u32 = 15;

const MIGRATION_V15_TO_CURRENT: &str = r#"
ALTER TABLE project_projects
    ADD COLUMN state TEXT NOT NULL DEFAULT 'active'
    CHECK (state IN ('active', 'archived', 'recycled'));
ALTER TABLE project_projects
    ADD COLUMN metadata_version INTEGER NOT NULL DEFAULT 1
    CHECK (metadata_version >= 0);
ALTER TABLE project_projects
    ADD COLUMN recycled_from_state TEXT
    CHECK (
        recycled_from_state IS NULL OR recycled_from_state IN ('active', 'archived')
    );
CREATE INDEX project_projects_workspace_state_idx
    ON project_projects (workspace_id, state, created_at_ms, project_id);
CREATE TABLE project_named_versions (
    version_id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    revision_id TEXT NOT NULL REFERENCES project_revisions (revision_id),
    label TEXT NOT NULL,
    created_by TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX project_named_versions_project_idx
    ON project_named_versions (project_id, created_at_ms, version_id);
CREATE TABLE project_origins (
    project_id TEXT PRIMARY KEY NOT NULL REFERENCES project_projects (project_id),
    source_project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    source_revision_id TEXT NOT NULL REFERENCES project_revisions (revision_id),
    source_kind TEXT NOT NULL CHECK (source_kind IN ('copy', 'named_version', 'backup')),
    source_named_version_id TEXT REFERENCES project_named_versions (version_id),
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX project_origins_source_idx
    ON project_origins (source_project_id, source_kind);
CREATE TABLE project_editing_drafts (
    workspace_id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    actor_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('brief', 'script', 'parameters', 'storyboard')),
    target_key TEXT NOT NULL,
    target_json TEXT NOT NULL,
    draft_id TEXT NOT NULL UNIQUE,
    base_revision_id TEXT NOT NULL REFERENCES project_revisions (revision_id),
    draft_seq INTEGER NOT NULL CHECK (draft_seq >= 1),
    schema_version INTEGER NOT NULL CHECK (schema_version > 0),
    payload_json TEXT NOT NULL,
    asset_refs_json TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (workspace_id, project_id, actor_id, kind, target_key)
);
CREATE INDEX project_editing_drafts_actor_idx
    ON project_editing_drafts (workspace_id, project_id, actor_id, updated_at_ms DESC);
CREATE TABLE project_draft_requests (
    workspace_id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    actor_id TEXT NOT NULL,
    request_key TEXT NOT NULL,
    request_digest TEXT NOT NULL CHECK (length(request_digest) = 64),
    draft_id TEXT NOT NULL,
    draft_seq INTEGER NOT NULL CHECK (draft_seq >= 1),
    schema_version INTEGER NOT NULL CHECK (schema_version > 0),
    saved_at_ms INTEGER NOT NULL,
    stale INTEGER NOT NULL CHECK (stale IN (0, 1)),
    content_digest TEXT NOT NULL CHECK (length(content_digest) = 64),
    PRIMARY KEY (workspace_id, project_id, actor_id, request_key)
);
CREATE TABLE project_resume_positions (
    workspace_id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    actor_id TEXT NOT NULL,
    revision_id TEXT NOT NULL REFERENCES project_revisions (revision_id),
    view TEXT NOT NULL CHECK (view IN ('brief', 'storyboard', 'animation', 'timeline')),
    selection_json TEXT NOT NULL,
    playhead_json TEXT NOT NULL,
    schema_version INTEGER NOT NULL CHECK (schema_version > 0),
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (workspace_id, project_id, actor_id)
);
CREATE TABLE project_proposals (
    proposal_id TEXT PRIMARY KEY NOT NULL,
    workspace_id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    actor_id TEXT NOT NULL,
    base_revision_id TEXT NOT NULL REFERENCES project_revisions (revision_id),
    targets_json TEXT NOT NULL,
    input_drafts_json TEXT NOT NULL,
    commands_json TEXT NOT NULL,
    command_digest TEXT NOT NULL CHECK (length(command_digest) = 64),
    changed_objects_json TEXT NOT NULL,
    affected_scene_ids_json TEXT NOT NULL,
    warnings_json TEXT NOT NULL,
    missing_requirements_json TEXT NOT NULL,
    disposition TEXT NOT NULL CHECK (
        disposition IN ('pending', 'adopted', 'dismissed', 'superseded')
    ),
    adopted_revision_id TEXT REFERENCES project_revisions (revision_id),
    adopted_unchanged INTEGER NOT NULL CHECK (adopted_unchanged IN (0, 1)),
    consumed_drafts_json TEXT NOT NULL,
    adopted_changed_objects_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX project_proposals_scope_idx
    ON project_proposals (workspace_id, project_id, actor_id, disposition, created_at_ms, proposal_id);
CREATE TABLE project_proposal_adoptions (
    workspace_id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    actor_id TEXT NOT NULL,
    idempotency_key TEXT NOT NULL,
    request_digest TEXT NOT NULL CHECK (length(request_digest) = 64),
    proposal_id TEXT NOT NULL REFERENCES project_proposals (proposal_id),
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (workspace_id, project_id, actor_id, idempotency_key)
);
CREATE TABLE content_asset_access (
    asset_id TEXT PRIMARY KEY NOT NULL REFERENCES content_assets (asset_id),
    access_scope TEXT NOT NULL CHECK (access_scope IN ('workspace', 'project')),
    owner_project_id TEXT REFERENCES project_projects (project_id),
    updated_at_ms INTEGER NOT NULL,
    CHECK (
        (access_scope = 'workspace' AND owner_project_id IS NULL)
        OR (access_scope = 'project' AND owner_project_id IS NOT NULL)
    )
);
CREATE INDEX content_asset_access_owner_idx
    ON content_asset_access (owner_project_id);
CREATE TABLE content_asset_references (
    reference_id TEXT PRIMARY KEY NOT NULL,
    workspace_id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    asset_id TEXT NOT NULL REFERENCES content_assets (asset_id),
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    purpose TEXT NOT NULL CHECK (purpose IN ('editing', 'production')),
    access_scope TEXT NOT NULL CHECK (access_scope IN ('workspace', 'project')),
    owner_project_id TEXT REFERENCES project_projects (project_id),
    attached_by TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    UNIQUE (workspace_id, project_id, asset_id, content_hash, purpose)
);
CREATE INDEX content_asset_references_project_idx
    ON content_asset_references (workspace_id, project_id, created_at_ms, reference_id);
CREATE INDEX content_asset_references_asset_idx
    ON content_asset_references (asset_id);
CREATE TABLE content_asset_reference_requests (
    workspace_id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    actor_id TEXT NOT NULL,
    request_key TEXT NOT NULL,
    request_digest TEXT NOT NULL CHECK (length(request_digest) = 64),
    reference_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (workspace_id, project_id, actor_id, request_key)
);
"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfflineMigrationReport {
    pub from_version: u32,
    pub to_version: u32,
    pub backup_path: PathBuf,
}

/// Upgrades a quiescent schema-15 workspace database to the active schema.
///
/// The backup is created with SQLite `VACUUM INTO` before any schema change.
/// The migration itself is one immediate transaction: a failure rolls the
/// database back and leaves the backup readable. Non-terminal jobs and unknown
/// remote operations block the upgrade instead of being silently lost.
pub fn migrate_v15_offline(
    database_path: &Path,
    backup_path: &Path,
) -> CoreResult<OfflineMigrationReport> {
    if database_path.as_os_str().is_empty() || backup_path.as_os_str().is_empty() {
        return Err(CoreError::validation(
            "offline migration database and backup paths must not be empty",
        ));
    }
    if !database_path.exists() {
        return Err(CoreError::new(
            ErrorCode::NotFound,
            format!(
                "offline migration database does not exist: {}",
                database_path.display()
            ),
        ));
    }
    if backup_path.exists() {
        return Err(CoreError::new(
            ErrorCode::AlreadyExists,
            format!(
                "offline migration backup destination already exists: {}",
                backup_path.display()
            ),
        ));
    }
    if let Some(parent) = backup_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| {
                CoreError::new(
                    ErrorCode::Io,
                    format!("create offline migration backup directory: {error}"),
                )
            })?;
        }
    }

    let mut connection = Connection::open(database_path).map_err(|error| {
        CoreError::new(
            ErrorCode::Database,
            format!("open database for offline migration: {error}"),
        )
        .with_stage("storage.offline_migration")
    })?;
    let from_version = read_schema_version(&connection)?;
    if from_version != SOURCE_SCHEMA_VERSION {
        return Err(CoreError::new(
            ErrorCode::UnsupportedSchemaVersion,
            format!(
                "offline migration expects schema version {SOURCE_SCHEMA_VERSION}, found {from_version}"
            ),
        )
        .with_stage("storage.offline_migration"));
    }
    reject_busy_workspace(&connection)?;

    let backup_text = backup_path.to_str().ok_or_else(|| {
        CoreError::validation("offline migration backup path must be valid UTF-8")
    })?;
    connection
        .execute("VACUUM INTO ?1", params![backup_text])
        .map_err(|error| {
            CoreError::new(
                ErrorCode::Database,
                format!("create offline migration backup: {error}"),
            )
            .with_stage("storage.offline_migration")
        })?;

    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| {
            CoreError::new(
                ErrorCode::Database,
                format!("begin offline migration transaction: {error}"),
            )
            .with_stage("storage.offline_migration")
        })?;
    transaction
        .execute_batch(MIGRATION_V15_TO_CURRENT)
        .map_err(|error| {
            CoreError::new(
                ErrorCode::Database,
                format!("apply offline schema migration: {error}"),
            )
            .with_stage("storage.offline_migration")
        })?;
    transaction
        .execute(
            "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
            params![i64::from(SCHEMA_VERSION), unix_time_ms()],
        )
        .map_err(|error| {
            CoreError::new(
                ErrorCode::Database,
                format!("record offline schema migration: {error}"),
            )
            .with_stage("storage.offline_migration")
        })?;
    transaction.commit().map_err(|error| {
        CoreError::new(
            ErrorCode::Database,
            format!("commit offline schema migration: {error}"),
        )
        .with_stage("storage.offline_migration")
    })?;

    let to_version = read_schema_version(&connection)?;
    if to_version != SCHEMA_VERSION {
        return Err(CoreError::new(
            ErrorCode::Database,
            format!(
                "offline migration ended at schema version {to_version}, expected {SCHEMA_VERSION}"
            ),
        )
        .with_stage("storage.offline_migration"));
    }
    Ok(OfflineMigrationReport {
        from_version,
        to_version,
        backup_path: backup_path.to_path_buf(),
    })
}

fn read_schema_version(connection: &Connection) -> CoreResult<u32> {
    let version: i64 = connection
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .map_err(|error| {
            CoreError::new(
                ErrorCode::Database,
                format!("read schema migration version: {error}"),
            )
            .with_stage("storage.offline_migration")
        })?;
    u32::try_from(version).map_err(|_| {
        CoreError::new(
            ErrorCode::UnsupportedSchemaVersion,
            format!("stored schema version {version} is out of range"),
        )
        .with_stage("storage.offline_migration")
    })
}

fn reject_busy_workspace(connection: &Connection) -> CoreResult<()> {
    let active_jobs: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM job_jobs
             WHERE state NOT IN ('succeeded', 'failed', 'cancelled')",
            [],
            |row| row.get(0),
        )
        .map_err(|error| {
            CoreError::new(
                ErrorCode::Database,
                format!("check active jobs before offline migration: {error}"),
            )
            .with_stage("storage.offline_migration")
        })?;
    if active_jobs > 0 {
        return Err(CoreError::validation(
            "workspace has non-terminal jobs; stop them before offline migration",
        )
        .with_stage("storage.offline_migration"));
    }
    let unknown_remote: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM job_remote_operations WHERE state = 'unknown'",
            [],
            |row| row.get(0),
        )
        .map_err(|error| {
            CoreError::new(
                ErrorCode::Database,
                format!("check unknown remote operations before offline migration: {error}"),
            )
            .with_stage("storage.offline_migration")
        })?;
    if unknown_remote > 0 {
        return Err(CoreError::validation(
            "workspace has unknown remote operations; reconcile them before offline migration",
        )
        .with_stage("storage.offline_migration"));
    }
    Ok(())
}

fn unix_time_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

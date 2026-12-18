mod common;

use autov_contracts::composition::{Canvas, Color, Composition};
use autov_contracts::ids::{ProjectId, WorkspaceId};
use autov_contracts::ports::UnitOfWork;
use autov_contracts::project::{ProjectState, VideoGoalSpec};
use autov_infra::{migrate_v15_offline, SqliteUnitOfWork, SCHEMA_VERSION};
use common::TempDir;
use rusqlite::{params, Connection};
use std::path::Path;

const NOW: i64 = 1_000;

fn seed_v15_database(path: &Path) {
    let connection = Connection::open(path).expect("open legacy database");
    connection
        .execute_batch(
            "CREATE TABLE schema_migrations (
                version INTEGER PRIMARY KEY NOT NULL CHECK (version > 0),
                applied_at_ms INTEGER NOT NULL
            );
            INSERT INTO schema_migrations (version, applied_at_ms) VALUES (15, 1);",
        )
        .expect("create legacy migration record");
    connection
        .execute_batch(include_str!("fixtures/schema_v15.sql"))
        .expect("create legacy schema");
    let goal = serde_json::to_string(&VideoGoalSpec::new("Legacy goal")).expect("goal json");
    let composition =
        Composition::empty(Canvas::new(640, 360, Color::opaque(0, 0, 0)).expect("legacy canvas"))
            .expect("legacy composition");
    let composition_json = serde_json::to_string(&composition).expect("composition json");
    connection
        .execute(
            "INSERT INTO project_projects (
                project_id, workspace_id, name, goal_json, head_revision_id,
                head_revision_number, aggregate_version, created_at_ms, updated_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, 1, 1, ?6, ?6)",
            params![
                "legacy-project",
                "default",
                "Legacy project",
                goal,
                "legacy-rev-1",
                NOW
            ],
        )
        .expect("insert legacy project");
    connection
        .execute(
            "INSERT INTO project_revisions (
                revision_id, project_id, revision_number, parent_revision_id,
                composition_json, adopted_artifacts_json, command_digest,
                idempotency_key, created_at_ms, actor
             ) VALUES (?1, ?2, 1, NULL, ?3, '[]', NULL, NULL, ?4, 'legacy')",
            params!["legacy-rev-1", "legacy-project", composition_json, NOW],
        )
        .expect("insert legacy revision");
}

#[test]
fn offline_migration_backs_up_then_upgrades_a_v15_workspace() {
    let temp = TempDir::new("offline-migration");
    let database = temp.path().join("workspace.db");
    let backup = temp.path().join("workspace-v15-backup.db");
    seed_v15_database(&database);

    let error = match SqliteUnitOfWork::open(&database) {
        Ok(_) => panic!("schema v15 must not open through the current runtime"),
        Err(error) => error,
    };
    assert_eq!(
        error.code,
        autov_contracts::error::ErrorCode::UnsupportedSchemaVersion
    );

    let report = migrate_v15_offline(&database, &backup).expect("offline migration");
    assert_eq!(report.from_version, 15);
    assert_eq!(report.to_version, SCHEMA_VERSION);
    assert!(backup.exists(), "pre-migration backup must exist");

    let backup_connection = Connection::open(&backup).expect("open backup");
    let backed_up: i64 = backup_connection
        .query_row("SELECT COUNT(*) FROM project_projects", [], |row| {
            row.get(0)
        })
        .expect("read backup project count");
    assert_eq!(backed_up, 1);
    let backup_version: i64 = backup_connection
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .expect("read backup schema version");
    assert_eq!(backup_version, 15);

    let mut uow = SqliteUnitOfWork::open(&database).expect("open migrated database");
    assert_eq!(
        uow.schema_version().expect("schema version"),
        SCHEMA_VERSION
    );
    let connection = Connection::open(&database).expect("open migrated database raw");
    let position_tables: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table'
               AND name IN (
                   'project_editing_drafts',
                   'project_draft_requests',
                   'project_resume_positions',
                   'project_proposals',
                   'project_proposal_adoptions',
                   'content_asset_access',
                   'content_asset_references',
                   'content_asset_reference_requests'
               )",
            [],
            |row| row.get(0),
        )
        .expect("read draft and position tables");
    assert_eq!(position_tables, 8);
    drop(connection);
    let project_id = ProjectId::new("legacy-project").expect("project id");
    let workspace_id = WorkspaceId::new("default").expect("workspace id");
    uow.transaction(&mut |repositories| {
        let project = repositories
            .projects()
            .get_project(&project_id)?
            .expect("legacy project survives");
        assert_eq!(project.name, "Legacy project");
        assert_eq!(project.workspace_id, workspace_id);
        assert_eq!(project.state, ProjectState::Active);
        assert_eq!(project.metadata_version, 1);
        assert!(repositories
            .projects()
            .list_named_versions(&project_id)?
            .is_empty());
        assert!(repositories.projects().get_origin(&project_id)?.is_none());
        Ok(())
    })
    .expect("read migrated project");
}

#[test]
fn failed_offline_migration_rolls_back_and_keeps_the_backup() {
    let temp = TempDir::new("offline-migration-rollback");
    let database = temp.path().join("workspace.db");
    let backup = temp.path().join("workspace-v15-backup.db");
    seed_v15_database(&database);
    let connection = Connection::open(&database).expect("open legacy database");
    connection
        .execute_batch(
            "ALTER TABLE project_projects ADD COLUMN state TEXT NOT NULL DEFAULT 'active';",
        )
        .expect("create a conflicting partial schema");
    drop(connection);

    let error = migrate_v15_offline(&database, &backup)
        .expect_err("a conflicting schema must not be silently upgraded");
    assert_eq!(
        error.code,
        autov_contracts::error::ErrorCode::Database,
        "migration failure must be reported"
    );
    assert!(backup.exists(), "pre-migration backup must remain readable");
    let connection = Connection::open(&database).expect("open database after failure");
    let version: i64 = connection
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .expect("read schema version after failure");
    assert_eq!(
        version, 15,
        "failed migration must roll back its version record"
    );
    let new_tables: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table'
               AND name IN (
                   'project_named_versions',
                   'project_origins',
                   'project_editing_drafts',
                   'project_draft_requests',
                   'project_resume_positions',
                   'project_proposals',
                   'project_proposal_adoptions'
               )",
            [],
            |row| row.get(0),
        )
        .expect("read new tables");
    assert_eq!(new_tables, 0, "failed migration must roll back new tables");
    let projects: i64 = connection
        .query_row("SELECT COUNT(*) FROM project_projects", [], |row| {
            row.get(0)
        })
        .expect("read project count");
    assert_eq!(projects, 1, "legacy data must remain present");
}

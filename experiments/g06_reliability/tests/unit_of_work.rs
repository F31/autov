use autov_g06_reliability::{
    apply_revision, initialize_schema, ApplyOutcome, ApplyRevision, HarnessError,
};
use rusqlite::Connection;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DB_ID: AtomicU64 = AtomicU64::new(0);

struct TempDatabase {
    path: PathBuf,
}

impl TempDatabase {
    fn new(test_name: &str) -> Self {
        let id = NEXT_DB_ID.fetch_add(1, Ordering::Relaxed);
        let mut path = std::env::temp_dir();
        path.push(format!(
            "autov-g06-{test_name}-{}-{id}.sqlite",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);
        Self { path }
    }

    fn open(&self) -> Connection {
        Connection::open(&self.path).expect("open test sqlite database")
    }
}

impl Drop for TempDatabase {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        let _ = fs::remove_file(self.path.with_extension("sqlite-wal"));
        let _ = fs::remove_file(self.path.with_extension("sqlite-shm"));
    }
}

fn open_initialized(database: &TempDatabase) -> Connection {
    let connection = database.open();
    initialize_schema(&connection).expect("initialize test schema");
    connection
}

fn request<'a>(
    project_id: &'a str,
    key: &'a str,
    request_hash: &'a str,
    base_revision: u64,
) -> ApplyRevision<'a> {
    ApplyRevision {
        project_id,
        idempotency_scope: "test-workspace:test-actor:apply_revision",
        idempotency_key: key,
        request_hash,
        base_revision,
        content_hash: "sha256:test-content",
    }
}

fn count_rows(connection: &Connection, table: &str) -> i64 {
    connection
        .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .expect("count rows")
}

#[test]
fn applies_revision_and_advances_head() {
    let database = TempDatabase::new("applies");
    let mut connection = open_initialized(&database);

    let first = apply_revision(&mut connection, &request("project", "k1", "r1", 0))
        .expect("first revision applies");
    assert_eq!(first, ApplyOutcome::Applied { revision: 1 });

    let second = apply_revision(&mut connection, &request("project", "k2", "r2", 1))
        .expect("second revision applies");
    assert_eq!(second, ApplyOutcome::Applied { revision: 2 });

    let head: i64 = connection
        .query_row(
            "SELECT head_revision FROM projects WHERE project_id = 'project'",
            [],
            |row| row.get(0),
        )
        .expect("read project head");
    assert_eq!(head, 2);
    assert_eq!(count_rows(&connection, "revisions"), 2);
    assert_eq!(count_rows(&connection, "idempotency"), 2);
}

#[test]
fn stale_base_is_rejected_without_partial_writes() {
    let database = TempDatabase::new("stale");
    let mut connection = open_initialized(&database);

    apply_revision(&mut connection, &request("project", "k1", "r1", 0))
        .expect("first revision applies");

    let error = apply_revision(&mut connection, &request("project", "k2", "r2", 0))
        .expect_err("stale base must fail");
    assert!(matches!(error, HarnessError::StaleBase { current_head: 1 }));
    assert_eq!(count_rows(&connection, "revisions"), 1);
    assert_eq!(count_rows(&connection, "idempotency"), 1);
}

#[test]
fn same_idempotency_key_replays_after_head_advanced() {
    let database = TempDatabase::new("replay");
    let mut connection = open_initialized(&database);

    let first = apply_revision(&mut connection, &request("project", "k1", "r1", 0))
        .expect("first revision applies");
    assert_eq!(first, ApplyOutcome::Applied { revision: 1 });

    let replay = apply_revision(&mut connection, &request("project", "k1", "r1", 0))
        .expect("replay returns original result");
    assert_eq!(replay, ApplyOutcome::Replayed { revision: 1 });
    assert_eq!(count_rows(&connection, "revisions"), 1);
    assert_eq!(count_rows(&connection, "idempotency"), 1);
}

#[test]
fn same_key_with_different_request_conflicts() {
    let database = TempDatabase::new("idem-conflict");
    let mut connection = open_initialized(&database);

    apply_revision(&mut connection, &request("project", "k1", "r1", 0))
        .expect("first revision applies");

    let error = apply_revision(&mut connection, &request("project", "k1", "r2", 0))
        .expect_err("different request must conflict");
    assert!(matches!(error, HarnessError::IdempotencyConflict));
    assert_eq!(count_rows(&connection, "revisions"), 1);
    assert_eq!(count_rows(&connection, "idempotency"), 1);
}

#[test]
fn failed_head_update_rolls_back_revision_and_idempotency() {
    let database = TempDatabase::new("head-trigger");
    let mut connection = open_initialized(&database);
    connection
        .execute(
            "INSERT INTO projects (project_id, head_revision) VALUES ('project', 0)",
            [],
        )
        .expect("seed project");
    connection
        .execute_batch(
            "CREATE TRIGGER fail_head_update BEFORE UPDATE ON projects
             BEGIN SELECT RAISE(ABORT, 'injected head update failure'); END;",
        )
        .expect("install failure trigger");

    let error = apply_revision(&mut connection, &request("project", "k1", "r1", 0))
        .expect_err("injected failure must surface");
    assert!(matches!(error, HarnessError::Sqlite(_)));
    assert_eq!(count_rows(&connection, "revisions"), 0);
    assert_eq!(count_rows(&connection, "idempotency"), 0);

    let head: i64 = connection
        .query_row(
            "SELECT head_revision FROM projects WHERE project_id = 'project'",
            [],
            |row| row.get(0),
        )
        .expect("read project head");
    assert_eq!(head, 0);

    connection
        .execute_batch("DROP TRIGGER fail_head_update;")
        .expect("remove failure trigger");
    let retry = apply_revision(&mut connection, &request("project", "k1", "r1", 0))
        .expect("retry after removing failure source");
    assert_eq!(retry, ApplyOutcome::Applied { revision: 1 });
}

#[test]
fn failed_idempotency_insert_rolls_back_head_and_revision() {
    let database = TempDatabase::new("idem-trigger");
    let mut connection = open_initialized(&database);
    connection
        .execute(
            "INSERT INTO projects (project_id, head_revision) VALUES ('project', 0)",
            [],
        )
        .expect("seed project");
    connection
        .execute_batch(
            "CREATE TRIGGER fail_idempotency_insert BEFORE INSERT ON idempotency
             BEGIN SELECT RAISE(ABORT, 'injected idempotency failure'); END;",
        )
        .expect("install failure trigger");

    let error = apply_revision(&mut connection, &request("project", "k1", "r1", 0))
        .expect_err("injected failure must surface");
    assert!(matches!(error, HarnessError::Sqlite(_)));
    assert_eq!(count_rows(&connection, "revisions"), 0);
    assert_eq!(count_rows(&connection, "idempotency"), 0);

    let head: i64 = connection
        .query_row(
            "SELECT head_revision FROM projects WHERE project_id = 'project'",
            [],
            |row| row.get(0),
        )
        .expect("read project head");
    assert_eq!(head, 0);
}

#[test]
fn two_connections_competing_for_same_base_have_one_winner() {
    let database = TempDatabase::new("cas-two-connections");
    let mut first_connection = open_initialized(&database);
    let mut second_connection = open_initialized(&database);

    let first = apply_revision(&mut first_connection, &request("project", "k1", "r1", 0))
        .expect("first connection wins");
    assert_eq!(first, ApplyOutcome::Applied { revision: 1 });

    let error = apply_revision(&mut second_connection, &request("project", "k2", "r2", 0))
        .expect_err("second connection must lose CAS");
    assert!(matches!(error, HarnessError::StaleBase { current_head: 1 }));
    assert_eq!(count_rows(&second_connection, "revisions"), 1);
}

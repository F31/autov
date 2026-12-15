use autov_g06_reliability::{
    blob_hash, blob_staging_dir, commit_blob_artifact, install_staged_blob, installed_blob_path,
    open_workspace_connection, record_blob_intent, recover_blob_store, stage_blob,
    staged_blob_path, unix_time_ms, ArtifactDamage, BlobError, DamagedArtifact, WorkspaceHost,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_WORKSPACE_ID: AtomicU64 = AtomicU64::new(0);
const BLOB_PROBE: &str = env!("CARGO_BIN_EXE_g06_blob_probe");

struct TempWorkspace {
    path: PathBuf,
}

impl TempWorkspace {
    fn new(test_name: &str) -> Self {
        let id = NEXT_WORKSPACE_ID.fetch_add(1, Ordering::Relaxed);
        let mut path = std::env::temp_dir();
        path.push(format!(
            "autov-g06-blob-{test_name}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp workspace");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn run_crash(workspace: &Path, artifact_id: &str, crash_point: &str, payload: &str) {
    let status = Command::new(BLOB_PROBE)
        .arg("crash")
        .arg(workspace)
        .arg(artifact_id)
        .arg(crash_point)
        .arg(payload)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("run blob crash helper");
    assert_eq!(
        status.code(),
        Some(70),
        "crash helper should exit through the crash point"
    );
}

fn intent_state(connection: &Connection, artifact_id: &str) -> Option<String> {
    connection
        .query_row(
            "SELECT state FROM blob_intents WHERE artifact_id = ?1",
            params![artifact_id],
            |row| row.get(0),
        )
        .optional()
        .expect("read intent state")
}

fn artifact_state(connection: &Connection, artifact_id: &str) -> Option<String> {
    connection
        .query_row(
            "SELECT state FROM artifacts WHERE artifact_id = ?1",
            params![artifact_id],
            |row| row.get(0),
        )
        .optional()
        .expect("read artifact state")
}

fn commit_payload(
    workspace: &Path,
    connection: &mut Connection,
    artifact_id: &str,
    payload: &[u8],
) -> String {
    let staged = stage_blob(workspace, payload).expect("stage blob");
    record_blob_intent(connection, &staged, artifact_id, unix_time_ms()).expect("record intent");
    install_staged_blob(workspace, &staged).expect("install blob");
    commit_blob_artifact(connection, workspace, artifact_id, &staged, unix_time_ms())
        .expect("commit artifact");
    staged.hash
}

#[test]
fn blob_commit_protocol_stages_renames_and_registers() {
    let workspace = TempWorkspace::new("happy");
    let _host = WorkspaceHost::open(workspace.path()).expect("acquire host");
    let mut connection = open_workspace_connection(workspace.path()).expect("open database");
    let payload = b"g06-blob-happy-path";
    let hash = blob_hash(payload);

    let staged = stage_blob(workspace.path(), payload).expect("stage blob");
    assert_eq!(staged.hash, hash);
    assert!(staged.path.is_file());
    assert!(!installed_blob_path(workspace.path(), &hash).exists());

    record_blob_intent(&mut connection, &staged, "artifact-1", unix_time_ms())
        .expect("record intent");
    assert_eq!(
        intent_state(&connection, "artifact-1").as_deref(),
        Some("staged")
    );

    let installed = install_staged_blob(workspace.path(), &staged).expect("rename into blob store");
    assert_eq!(installed, installed_blob_path(workspace.path(), &hash));
    assert!(installed.is_file());
    assert!(
        !staged.path.exists(),
        "staging file must be gone after rename"
    );
    assert_eq!(fs::read(&installed).expect("read installed blob"), payload);

    commit_blob_artifact(
        &mut connection,
        workspace.path(),
        "artifact-1",
        &staged,
        unix_time_ms(),
    )
    .expect("register artifact");
    assert_eq!(
        artifact_state(&connection, "artifact-1").as_deref(),
        Some("ready")
    );
    assert_eq!(
        intent_state(&connection, "artifact-1").as_deref(),
        Some("committed")
    );

    let report = recover_blob_store(workspace.path(), &mut connection).expect("recover");
    assert_eq!(report.verified_artifacts, vec!["artifact-1".to_string()]);
    assert!(report.damaged_artifacts.is_empty());
    assert!(report.quarantined_blobs.is_empty());
    assert!(report.quarantined_staging.is_empty());
    assert!(report.abandoned_intents.is_empty());
}

#[test]
fn crash_after_staging_recovers_untracked_staging_file() {
    let workspace = TempWorkspace::new("after-staging");
    let payload = "payload-after-staging";
    let hash = blob_hash(payload.as_bytes());
    run_crash(workspace.path(), "artifact-1", "after_staging", payload);

    let staging_path = staged_blob_path(workspace.path(), &hash);
    assert!(staging_path.is_file(), "crash leaves a staging file");
    assert!(!installed_blob_path(workspace.path(), &hash).exists());

    let _host = WorkspaceHost::open(workspace.path()).expect("recovery host");
    let mut connection = open_workspace_connection(workspace.path()).expect("open database");
    assert_eq!(intent_state(&connection, "artifact-1"), None);
    assert_eq!(artifact_state(&connection, "artifact-1"), None);

    let report = recover_blob_store(workspace.path(), &mut connection).expect("recover");
    assert_eq!(report.quarantined_staging.len(), 1);
    assert!(report.quarantined_staging[0].is_file());
    assert!(report.quarantined_blobs.is_empty());
    assert!(report.abandoned_intents.is_empty());
    assert!(!staging_path.exists());
    assert_eq!(artifact_state(&connection, "artifact-1"), None);
    println!(
        "crash after staging: quarantined_staging={}, intents=0, artifacts=0",
        report.quarantined_staging.len()
    );

    let second = recover_blob_store(workspace.path(), &mut connection).expect("recover again");
    assert!(second.quarantined_staging.is_empty());
    assert!(second.quarantined_blobs.is_empty());
}

#[test]
fn crash_after_intent_quarantines_abandoned_staging() {
    let workspace = TempWorkspace::new("after-intent");
    let payload = "payload-after-intent";
    let hash = blob_hash(payload.as_bytes());
    run_crash(workspace.path(), "artifact-1", "after_intent", payload);

    let staging_path = staged_blob_path(workspace.path(), &hash);
    assert!(staging_path.is_file());
    assert!(!installed_blob_path(workspace.path(), &hash).exists());

    let _host = WorkspaceHost::open(workspace.path()).expect("recovery host");
    let mut connection = open_workspace_connection(workspace.path()).expect("open database");
    assert_eq!(
        intent_state(&connection, "artifact-1").as_deref(),
        Some("staged")
    );
    assert_eq!(artifact_state(&connection, "artifact-1"), None);

    let report = recover_blob_store(workspace.path(), &mut connection).expect("recover");
    assert_eq!(report.abandoned_intents, vec!["artifact-1".to_string()]);
    assert_eq!(report.quarantined_staging.len(), 1);
    assert!(report.quarantined_blobs.is_empty());
    assert!(!staging_path.exists());
    assert_eq!(
        intent_state(&connection, "artifact-1").as_deref(),
        Some("aborted")
    );
    assert_eq!(artifact_state(&connection, "artifact-1"), None);
    println!(
        "crash after intent: intent=aborted, quarantined_staging={}, artifacts=0",
        report.quarantined_staging.len()
    );

    let second = recover_blob_store(workspace.path(), &mut connection).expect("recover again");
    assert!(second.abandoned_intents.is_empty());
    assert!(second.quarantined_staging.is_empty());
    assert_eq!(
        intent_state(&connection, "artifact-1").as_deref(),
        Some("aborted")
    );
}

#[test]
fn crash_after_rename_quarantines_unregistered_blob() {
    let workspace = TempWorkspace::new("after-rename");
    let payload = "payload-after-rename";
    let hash = blob_hash(payload.as_bytes());
    run_crash(workspace.path(), "artifact-1", "after_rename", payload);

    let final_path = installed_blob_path(workspace.path(), &hash);
    assert!(final_path.is_file(), "crash leaves a renamed final blob");
    assert!(!staged_blob_path(workspace.path(), &hash).exists());
    assert_eq!(
        fs::read(&final_path).expect("read final blob"),
        payload.as_bytes()
    );

    let _host = WorkspaceHost::open(workspace.path()).expect("recovery host");
    let mut connection = open_workspace_connection(workspace.path()).expect("open database");
    assert_eq!(
        intent_state(&connection, "artifact-1").as_deref(),
        Some("staged")
    );
    assert_eq!(artifact_state(&connection, "artifact-1"), None);

    let report = recover_blob_store(workspace.path(), &mut connection).expect("recover");
    assert_eq!(report.abandoned_intents, vec!["artifact-1".to_string()]);
    assert_eq!(report.quarantined_blobs.len(), 1);
    assert!(report.quarantined_blobs[0].is_file());
    assert!(report.quarantined_staging.is_empty());
    assert!(report.damaged_artifacts.is_empty());
    assert!(!final_path.exists());
    assert_eq!(
        fs::read(&report.quarantined_blobs[0]).expect("read quarantined blob"),
        payload.as_bytes()
    );
    assert_eq!(
        intent_state(&connection, "artifact-1").as_deref(),
        Some("orphaned")
    );
    assert_eq!(artifact_state(&connection, "artifact-1"), None);
    println!(
        "crash after rename: intent=orphaned, quarantined_blobs={}, artifacts=0",
        report.quarantined_blobs.len()
    );

    let second = recover_blob_store(workspace.path(), &mut connection).expect("recover again");
    assert!(second.abandoned_intents.is_empty());
    assert!(second.quarantined_blobs.is_empty());
}

#[test]
fn crash_after_registration_recovers_verified_artifact() {
    let workspace = TempWorkspace::new("after-registration");
    let payload = "payload-after-registration";
    let hash = blob_hash(payload.as_bytes());
    run_crash(
        workspace.path(),
        "artifact-1",
        "after_registration",
        payload,
    );

    let final_path = installed_blob_path(workspace.path(), &hash);
    assert!(final_path.is_file());
    let _host = WorkspaceHost::open(workspace.path()).expect("recovery host");
    let mut connection = open_workspace_connection(workspace.path()).expect("open database");
    assert_eq!(
        intent_state(&connection, "artifact-1").as_deref(),
        Some("committed")
    );
    assert_eq!(
        artifact_state(&connection, "artifact-1").as_deref(),
        Some("ready")
    );

    let report = recover_blob_store(workspace.path(), &mut connection).expect("recover");
    assert_eq!(report.verified_artifacts, vec!["artifact-1".to_string()]);
    assert!(report.damaged_artifacts.is_empty());
    assert!(report.abandoned_intents.is_empty());
    assert!(report.quarantined_blobs.is_empty());
    assert!(report.quarantined_staging.is_empty());
    assert!(final_path.is_file());
    assert_eq!(
        artifact_state(&connection, "artifact-1").as_deref(),
        Some("ready")
    );
    println!(
        "crash after registration: verified={:?}, damaged={}, quarantined_blobs={}",
        report.verified_artifacts,
        report.damaged_artifacts.len(),
        report.quarantined_blobs.len()
    );

    let second = recover_blob_store(workspace.path(), &mut connection).expect("recover again");
    assert_eq!(second.verified_artifacts, vec!["artifact-1".to_string()]);
    assert!(second.damaged_artifacts.is_empty());
}

#[test]
fn registered_missing_blob_is_reported_damaged() {
    let workspace = TempWorkspace::new("missing-blob");
    let _host = WorkspaceHost::open(workspace.path()).expect("acquire host");
    let mut connection = open_workspace_connection(workspace.path()).expect("open database");
    let hash = commit_payload(
        workspace.path(),
        &mut connection,
        "artifact-missing",
        b"payload-missing",
    );
    let final_path = installed_blob_path(workspace.path(), &hash);
    fs::remove_file(&final_path).expect("simulate lost blob");

    let report = recover_blob_store(workspace.path(), &mut connection).expect("recover");
    assert_eq!(
        report.damaged_artifacts,
        vec![DamagedArtifact {
            artifact_id: "artifact-missing".to_string(),
            reason: ArtifactDamage::Missing,
        }]
    );
    assert!(report.verified_artifacts.is_empty());
    assert!(report.quarantined_blobs.is_empty());
    assert_eq!(
        artifact_state(&connection, "artifact-missing").as_deref(),
        Some("damaged")
    );
    assert!(!final_path.exists());
}

#[test]
fn registered_corrupt_blob_is_quarantined_and_reported_damaged() {
    let workspace = TempWorkspace::new("corrupt-blob");
    let _host = WorkspaceHost::open(workspace.path()).expect("acquire host");
    let mut connection = open_workspace_connection(workspace.path()).expect("open database");
    let hash = commit_payload(
        workspace.path(),
        &mut connection,
        "artifact-corrupt",
        b"payload-corrupt",
    );
    let final_path = installed_blob_path(workspace.path(), &hash);
    fs::write(&final_path, b"corrupted bytes").expect("corrupt installed blob");

    let report = recover_blob_store(workspace.path(), &mut connection).expect("recover");
    assert_eq!(
        report.damaged_artifacts,
        vec![DamagedArtifact {
            artifact_id: "artifact-corrupt".to_string(),
            reason: ArtifactDamage::HashMismatch,
        }]
    );
    assert!(report.verified_artifacts.is_empty());
    assert_eq!(report.quarantined_blobs.len(), 1);
    assert_eq!(
        fs::read(&report.quarantined_blobs[0]).expect("read quarantined corrupt blob"),
        b"corrupted bytes"
    );
    assert_eq!(
        artifact_state(&connection, "artifact-corrupt").as_deref(),
        Some("damaged")
    );
    assert!(!final_path.exists());
}

#[test]
fn db_commit_failure_rolls_back_registration_and_recovery_quarantines_blob() {
    let workspace = TempWorkspace::new("commit-failure");
    let _host = WorkspaceHost::open(workspace.path()).expect("acquire host");
    let mut connection = open_workspace_connection(workspace.path()).expect("open database");
    let payload = b"payload-commit-failure";
    let staged = stage_blob(workspace.path(), payload).expect("stage blob");
    record_blob_intent(&mut connection, &staged, "artifact-fail", unix_time_ms())
        .expect("record intent");
    install_staged_blob(workspace.path(), &staged).expect("install blob");
    connection
        .execute_batch(
            "CREATE TRIGGER fail_intent_commit BEFORE UPDATE OF state ON blob_intents
             WHEN NEW.state = 'committed'
             BEGIN SELECT RAISE(ABORT, 'injected intent commit failure'); END;",
        )
        .expect("install commit failure trigger");

    let error = commit_blob_artifact(
        &mut connection,
        workspace.path(),
        "artifact-fail",
        &staged,
        unix_time_ms(),
    )
    .expect_err("injected commit failure must surface");
    assert!(matches!(error, BlobError::Sqlite(_)));
    assert_eq!(
        artifact_state(&connection, "artifact-fail"),
        None,
        "artifact insert must roll back with the intent update"
    );
    assert_eq!(
        intent_state(&connection, "artifact-fail").as_deref(),
        Some("staged")
    );
    assert!(installed_blob_path(workspace.path(), &staged.hash).is_file());

    connection
        .execute_batch("DROP TRIGGER fail_intent_commit;")
        .expect("remove commit failure trigger");
    let report = recover_blob_store(workspace.path(), &mut connection).expect("recover");
    assert_eq!(report.abandoned_intents, vec!["artifact-fail".to_string()]);
    assert_eq!(report.quarantined_blobs.len(), 1);
    assert_eq!(
        intent_state(&connection, "artifact-fail").as_deref(),
        Some("orphaned")
    );
    assert_eq!(artifact_state(&connection, "artifact-fail"), None);
    assert!(!installed_blob_path(workspace.path(), &staged.hash).exists());
    println!(
        "commit failure: artifact=rolled_back, intent=orphaned, quarantined_blobs={}",
        report.quarantined_blobs.len()
    );
}

#[test]
fn staging_hash_mismatch_is_rejected_before_intent() {
    let workspace = TempWorkspace::new("hash-mismatch");
    let _host = WorkspaceHost::open(workspace.path()).expect("acquire host");
    let mut connection = open_workspace_connection(workspace.path()).expect("open database");
    let staged = stage_blob(workspace.path(), b"original payload").expect("stage blob");
    fs::write(&staged.path, b"tampered payload").expect("tamper staging file");

    let error = record_blob_intent(
        &mut connection,
        &staged,
        "artifact-tampered",
        unix_time_ms(),
    )
    .expect_err("tampered staging must not be recorded");
    assert!(matches!(error, BlobError::HashMismatch { .. }));
    assert_eq!(intent_state(&connection, "artifact-tampered"), None);
    assert!(blob_staging_dir(workspace.path()).is_dir());

    let report = recover_blob_store(workspace.path(), &mut connection).expect("recover");
    assert_eq!(report.quarantined_staging.len(), 1);
    assert!(report.abandoned_intents.is_empty());
    assert!(report.quarantined_blobs.is_empty());
}

#[test]
fn abandoned_intent_for_shared_blob_does_not_quarantine_registered_blob() {
    let workspace = TempWorkspace::new("shared-blob");
    let _host = WorkspaceHost::open(workspace.path()).expect("acquire host");
    let mut connection = open_workspace_connection(workspace.path()).expect("open database");
    let payload = b"payload-shared";
    let hash = commit_payload(workspace.path(), &mut connection, "artifact-1", payload);

    let staged = stage_blob(workspace.path(), payload).expect("stage duplicate content");
    record_blob_intent(&mut connection, &staged, "artifact-2", unix_time_ms())
        .expect("record abandoned intent");
    install_staged_blob(workspace.path(), &staged).expect("install duplicate content");
    assert!(installed_blob_path(workspace.path(), &hash).is_file());
    assert_eq!(artifact_state(&connection, "artifact-2"), None);

    let report = recover_blob_store(workspace.path(), &mut connection).expect("recover");
    assert_eq!(report.verified_artifacts, vec!["artifact-1".to_string()]);
    assert!(report.quarantined_blobs.is_empty());
    assert_eq!(report.abandoned_intents, vec!["artifact-2".to_string()]);
    assert_eq!(
        intent_state(&connection, "artifact-2").as_deref(),
        Some("aborted")
    );
    assert!(installed_blob_path(workspace.path(), &hash).is_file());
    assert_eq!(
        artifact_state(&connection, "artifact-1").as_deref(),
        Some("ready")
    );
}

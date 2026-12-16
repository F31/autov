use autov_contracts::composition::Color;
use autov_contracts::content::{Artifact, ArtifactKind, ArtifactRef, ContentHash};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{ArtifactId, ProjectId, RevisionId, WorkspaceId};
use autov_contracts::project::{
    AdoptPreparedArtifactsRequest, ApplyCommandsRequest, CompositionCommand, CreateProjectRequest,
    VideoGoalSpec,
};
use autov_core::ids::revision_id_for;
use autov_core::project::{
    adopt_prepared_artifacts, apply_commands, create_project, get_project, get_revision,
};
use autov_core::transaction::within_transaction;
use autov_infra::SqliteUnitOfWork;
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::{Arc, Barrier};
use std::time::{SystemTime, UNIX_EPOCH};

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path =
            std::env::temp_dir().join(format!("autov-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    fn database(&self) -> PathBuf {
        self.path.join("autov.db")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn workspace_id() -> WorkspaceId {
    WorkspaceId::new("default").expect("workspace id")
}

fn project_id() -> ProjectId {
    ProjectId::new("project-c02").expect("project id")
}

fn create_request() -> CreateProjectRequest {
    CreateProjectRequest {
        workspace_id: workspace_id(),
        project_id: Some(project_id()),
        name: "C02 contract".to_owned(),
        goal: VideoGoalSpec::new("C02 contract"),
        initial_composition: None,
        actor: "test".to_owned(),
    }
}

fn set_canvas(width: u32, height: u32) -> CompositionCommand {
    CompositionCommand::SetCanvas {
        width,
        height,
        background: Color::opaque(8, 13, 28),
    }
}

fn apply_request(
    base: RevisionId,
    commands: Vec<CompositionCommand>,
    key: &str,
) -> ApplyCommandsRequest {
    ApplyCommandsRequest {
        project_id: project_id(),
        base_revision_id: base,
        idempotency_key: key.to_owned(),
        commands,
        actor: "test".to_owned(),
    }
}

#[test]
fn project_revision_cas_replay_and_conflict_are_enforced_by_sqlite() {
    let dir = TestDir::new("c02-cas").expect("temp dir");
    let db = dir.database();
    let mut uow = SqliteUnitOfWork::open(&db).expect("open sqlite");
    let created = create_project(&mut uow, &create_request(), 1_000).expect("create project");
    let base = created.initial_revision.revision_id;
    let request = apply_request(base.clone(), vec![set_canvas(640, 360)], "key-1");
    let first = apply_commands(&mut uow, &request, 1_100).expect("first commit");
    assert_eq!(first.revision_number, 2);

    let replay = apply_commands(&mut uow, &request, 1_200).expect("idempotent replay");
    assert_eq!(replay.revision_id, first.revision_id);
    assert_eq!(replay.command_digest, first.command_digest);

    let conflict = apply_commands(
        &mut uow,
        &apply_request(base.clone(), vec![set_canvas(640, 360)], "key-2"),
        1_300,
    )
    .expect_err("stale base must conflict");
    assert_eq!(conflict.code, ErrorCode::RevisionConflict);

    let idempotency_conflict = apply_commands(
        &mut uow,
        &apply_request(base.clone(), vec![set_canvas(800, 450)], "key-1"),
        1_400,
    )
    .expect_err("same key with different commands must conflict");
    assert_eq!(idempotency_conflict.code, ErrorCode::IdempotencyConflict);

    let head = get_project(&mut uow, &project_id())
        .expect("project read")
        .expect("project exists");
    assert_eq!(head.head_revision_id, first.revision_id);
    assert_eq!(head.head_revision_number, 2);
    assert_eq!(head.aggregate_version, 2);
    assert!(get_revision(&mut uow, &first.revision_id)
        .expect("revision read")
        .is_some());
    assert!(get_revision(&mut uow, &base).expect("base read").is_some());
}

#[test]
fn adoption_and_source_revision_are_persisted_atomically() {
    let dir = TestDir::new("c02-adopt").expect("temp dir");
    let db = dir.database();
    let mut uow = SqliteUnitOfWork::open(&db).expect("open sqlite");
    let created = create_project(&mut uow, &create_request(), 2_000).expect("create project");
    let base = created.initial_revision.revision_id;
    let artifact = Artifact {
        artifact_id: ArtifactId::new("artifact-prepared").expect("artifact id"),
        content_hash: ContentHash::from_bytes(b"prepared bytes"),
        media_type: "image/png".to_owned(),
        byte_len: 14,
        kind: ArtifactKind::Thumbnail,
        created_at_ms: 2_050,
    };
    within_transaction(&mut uow, |repositories| {
        repositories.content().insert_artifact(&artifact)
    })
    .expect("insert prepared artifact");
    let adopted = adopt_prepared_artifacts(
        &mut uow,
        &AdoptPreparedArtifactsRequest {
            project_id: project_id(),
            base_revision_id: base.clone(),
            idempotency_key: "adopt-1".to_owned(),
            artifacts: vec![ArtifactRef::new(
                artifact.artifact_id.clone(),
                artifact.content_hash.clone(),
            )],
            commands: Vec::new(),
            actor: "test".to_owned(),
        },
        2_100,
    )
    .expect("adopt prepared artifact");
    assert_eq!(adopted.revision.revision_number, 2);
    assert_eq!(adopted.revision.parent_revision_id, Some(base));
    assert_eq!(
        adopted.project.head_revision_id,
        adopted.revision.revision_id
    );
    assert_eq!(adopted.revision.adopted_artifacts.len(), 1);
    assert_eq!(
        adopted.revision.adopted_artifacts[0].artifact_id,
        artifact.artifact_id
    );
}

#[test]
fn concurrent_commits_from_the_same_base_only_one_succeeds() {
    let dir = TestDir::new("c02-concurrent").expect("temp dir");
    let db = dir.database();
    {
        let mut uow = SqliteUnitOfWork::open(&db).expect("open sqlite");
        create_project(&mut uow, &create_request(), 3_000).expect("create project");
    }
    let mut uow = SqliteUnitOfWork::open(&db).expect("open sqlite");
    let project = get_project(&mut uow, &project_id())
        .expect("read")
        .expect("project");
    drop(uow);
    let base_revision = project.head_revision_id;
    let barrier = Arc::new(Barrier::new(2));
    let mut handles = Vec::new();
    for index in 0..2 {
        let db = db.clone();
        let base = base_revision.clone();
        let barrier = Arc::clone(&barrier);
        handles.push(std::thread::spawn(move || {
            let mut uow = SqliteUnitOfWork::open(&db).expect("thread sqlite");
            barrier.wait();
            apply_commands(
                &mut uow,
                &apply_request(
                    base,
                    vec![set_canvas(640 + index, 360)],
                    &format!("concurrent-{index}"),
                ),
                3_100,
            )
        }));
    }
    let outcomes: Vec<_> = handles
        .into_iter()
        .map(|handle| handle.join().expect("thread join"))
        .collect();
    assert_eq!(outcomes.iter().filter(|outcome| outcome.is_ok()).count(), 1);
    assert_eq!(
        outcomes
            .iter()
            .filter(
                |outcome| matches!(outcome, Err(error) if error.code == ErrorCode::RevisionConflict)
            )
            .count(),
        1
    );
    let mut uow = SqliteUnitOfWork::open(&db).expect("final sqlite");
    let project = get_project(&mut uow, &project_id())
        .expect("read")
        .expect("project");
    assert_eq!(project.head_revision_number, 2);
}

#[test]
fn injected_idempotency_failure_rolls_back_revision_and_head() {
    let dir = TestDir::new("c02-rollback").expect("temp dir");
    let db = dir.database();
    let mut uow = SqliteUnitOfWork::open(&db).expect("open sqlite");
    let created = create_project(&mut uow, &create_request(), 4_000).expect("create project");
    let base = created.initial_revision.revision_id;
    let raw = Connection::open(&db).expect("raw sqlite");
    raw.execute_batch(
        "CREATE TRIGGER inject_idempotency_failure
         BEFORE INSERT ON project_idempotency
         WHEN NEW.idempotency_key = 'trigger-fail'
         BEGIN
           SELECT RAISE(ABORT, 'injected idempotency failure');
         END;",
    )
    .expect("create trigger");
    drop(raw);
    let error = apply_commands(
        &mut uow,
        &apply_request(base.clone(), vec![set_canvas(640, 360)], "trigger-fail"),
        4_100,
    )
    .expect_err("trigger must fail the transaction");
    assert_eq!(error.code, ErrorCode::Database);
    let project = get_project(&mut uow, &project_id())
        .expect("read")
        .expect("project");
    assert_eq!(project.head_revision_id, base);
    assert_eq!(project.head_revision_number, 1);
    assert_eq!(project.aggregate_version, 1);
    let expected_new = revision_id_for(&project_id(), 2).expect("derived id");
    assert!(get_revision(&mut uow, &expected_new)
        .expect("read")
        .is_none());
    let original = get_revision(&mut uow, &base)
        .expect("read")
        .expect("original revision");
    assert_eq!(original.composition, created.initial_revision.composition);
}

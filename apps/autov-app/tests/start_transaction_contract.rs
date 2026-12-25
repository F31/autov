use autov_contracts::capability::FileSource;
use autov_contracts::capability::FontResource;
use autov_contracts::composition::{
    Color, Layer, LayerContent, PlacementMode, TextLayer, Transform,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::events::JOB_QUEUED_EVENT;
use autov_contracts::ids::{GrantId, ProjectId, WorkspaceId};
use autov_contracts::plan::{EffectKind, PlanBody, PlanPurpose, PreparationKind, PreparationSpec};
use autov_contracts::policy::{
    ApprovalOrigin, AuthorizationAction, BudgetState, GrantIssueRequest,
};
use autov_contracts::project::{
    ApplyCommandsRequest, CompositionCommand, CreateProjectRequest, VideoGoalSpec,
};
use autov_contracts::time::Fps;
use autov_core::compiler::{compile_probe, ProductionCompileInput};
use autov_core::ids::job_id_for;
use autov_core::plan::{
    create_plan, create_production_plan, start_job, start_preparation, start_production,
};
use autov_core::policy::issue_grant;
use autov_core::project::{apply_commands, create_project};
use autov_core::transaction::within_transaction;
use autov_infra::{FileBlobStore, SqliteUnitOfWork};
use rusqlite::Connection;
use std::path::PathBuf;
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

fn source() -> FileSource {
    FileSource {
        path: "source.mp4".to_owned(),
        content_hash: ContentHash::from_bytes(b"source"),
        byte_len: 6,
    }
}

fn paid_plan(
    uow: &mut SqliteUnitOfWork,
) -> Result<autov_contracts::plan::PlanEnvelope, Box<dyn std::error::Error>> {
    let mut contract = compile_probe(&workspace_id(), &source())?;
    contract.effects.insert(EffectKind::Paid);
    contract.cost_upper_bound = 100;
    Ok(create_plan(uow, contract)?)
}

fn paid_grant_request(
    grant_id: &str,
    plan: &autov_contracts::plan::PlanEnvelope,
) -> GrantIssueRequest {
    GrantIssueRequest {
        grant_id: GrantId::new(grant_id).expect("grant id"),
        workspace_id: workspace_id(),
        project_id: None,
        actor: "test".to_owned(),
        action: AuthorizationAction::Paid,
        origin: ApprovalOrigin::PreconfiguredLocalPolicy,
        plan_id: Some(plan.plan_id.clone()),
        plan_hash: Some(plan.canonical_plan_hash.clone()),
        agent_run_id: None,
        data_classes: Default::default(),
        destinations: Default::default(),
        cost_upper_bound: 100,
        resource_limits: None,
        issued_at_ms: 100,
        expires_at_ms: Some(5_000),
        policy_epoch: 1,
        remaining_uses: 1,
    }
}

fn preparation_plan(
    uow: &mut SqliteUnitOfWork,
) -> Result<autov_contracts::plan::PlanEnvelope, Box<dyn std::error::Error>> {
    let mut contract = compile_probe(&workspace_id(), &source())?;
    let operation = match &contract.body {
        PlanBody::Operation(spec) => spec.clone(),
        _ => return Err("probe plan must have an operation body".into()),
    };
    contract.purpose = PlanPurpose::Prepare;
    contract.body = PlanBody::Preparation(PreparationSpec {
        preparation_kind: PreparationKind::Generic,
        input_refs: operation.input_refs,
        candidate_output_contract: operation.output_contract,
        adoption_target_base_revision: None,
    });
    Ok(create_plan(uow, contract)?)
}

fn grant_id(value: &str) -> GrantId {
    GrantId::new(value).expect("grant id")
}

#[test]
fn local_job_start_writes_job_and_outbox_event() {
    let dir = TestDir::new("start-local").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
    let contract = compile_probe(&workspace_id(), &source()).expect("probe contract");
    let plan = create_plan(&mut uow, contract).expect("plan");
    let started =
        start_job(&mut uow, &plan.plan_id, "test", "local-key", &[], 1_000).expect("local start");
    assert!(started.created);
    assert_eq!(started.job.state, autov_contracts::job::JobState::Queued);
    let events = within_transaction(&mut uow, |repositories| {
        repositories.outbox().list_pending_events(10)
    })
    .expect("outbox");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].event_type, JOB_QUEUED_EVENT);
    assert_eq!(events[0].aggregate_id, started.job.job_id.as_str());
    assert_eq!(events[0].aggregate_version, 1);
    let replay = start_job(&mut uow, &plan.plan_id, "test", "local-key", &[], 1_100)
        .expect("idempotent local start");
    assert!(!replay.created);
    assert_eq!(replay.job.job_id, started.job.job_id);
    let events_after = within_transaction(&mut uow, |repositories| {
        repositories.outbox().list_pending_events(10)
    })
    .expect("outbox");
    assert_eq!(events_after.len(), 1);
}

#[test]
fn workspace_operation_plan_does_not_create_a_project() {
    let dir = TestDir::new("start-operation-plan").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
    let plan = create_plan(
        &mut uow,
        compile_probe(&workspace_id(), &source()).expect("probe"),
    )
    .expect("plan");
    assert!(within_transaction(&mut uow, |repositories| {
        repositories.plans().get_plan(&plan.plan_id)
    })
    .expect("plan read")
    .is_some());
    let projects = within_transaction(&mut uow, |repositories| {
        repositories.projects().list_projects(&workspace_id())
    })
    .expect("projects");
    assert!(projects.is_empty());
}

#[test]
fn non_local_start_requires_grants_and_replay_does_not_consume_again() {
    let dir = TestDir::new("start-paid").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
    let plan = paid_plan(&mut uow).expect("paid plan");
    let job_id = job_id_for(workspace_id().as_str(), None, "test", "paid-key").expect("job id");
    let denied = start_job(&mut uow, &plan.plan_id, "test", "paid-key", &[], 1_000)
        .expect_err("paid plan without grant must fail");
    assert_eq!(denied.code, ErrorCode::AuthorizationRequired);
    assert!(within_transaction(&mut uow, |repositories| {
        repositories.jobs().get_job(&job_id)
    })
    .expect("job read")
    .is_none());
    assert!(within_transaction(&mut uow, |repositories| {
        repositories.outbox().list_pending_events(10)
    })
    .expect("outbox")
    .is_empty());

    issue_grant(&mut uow, paid_grant_request("grant-paid", &plan)).expect("issue grant");
    let started = start_job(
        &mut uow,
        &plan.plan_id,
        "test",
        "paid-key",
        &[grant_id("grant-paid")],
        1_200,
    )
    .expect("paid start with grant");
    assert!(started.created);
    assert_eq!(started.job.job_id, job_id);
    let grant = within_transaction(&mut uow, |repositories| {
        repositories.policy().get_grant(&grant_id("grant-paid"))
    })
    .expect("grant read")
    .expect("grant");
    assert_eq!(grant.remaining_uses, 0);
    let entry_id = format!(
        "budget-{}-{}",
        started.job.job_id,
        &plan.canonical_plan_hash.as_str()[..16]
    );
    let entry = within_transaction(&mut uow, |repositories| {
        repositories.policy().get_budget_entry(&entry_id)
    })
    .expect("budget read")
    .expect("budget");
    assert_eq!(entry.amount, 100);
    assert_eq!(entry.state, BudgetState::Reserved);
    assert_eq!(entry.grant_id, grant_id("grant-paid"));
    let events = within_transaction(&mut uow, |repositories| {
        repositories.outbox().list_pending_events(10)
    })
    .expect("outbox");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].aggregate_id, started.job.job_id.as_str());

    let replay = start_job(&mut uow, &plan.plan_id, "test", "paid-key", &[], 1_300)
        .expect("idempotent replay");
    assert!(!replay.created);
    assert_eq!(replay.job.job_id, started.job.job_id);
    let grant_after = within_transaction(&mut uow, |repositories| {
        repositories.policy().get_grant(&grant_id("grant-paid"))
    })
    .expect("grant read")
    .expect("grant");
    assert_eq!(grant_after.remaining_uses, 0);
    let entries_after = within_transaction(&mut uow, |repositories| {
        repositories.policy().get_budget_entry(&entry_id)
    })
    .expect("budget read")
    .expect("budget");
    assert_eq!(entries_after, entry);
}

#[test]
fn outbox_insert_failure_rolls_back_grant_budget_and_job() {
    let dir = TestDir::new("start-rollback").expect("temp dir");
    let db = dir.database();
    let mut uow = SqliteUnitOfWork::open(&db).expect("sqlite");
    let plan = paid_plan(&mut uow).expect("paid plan");
    issue_grant(&mut uow, paid_grant_request("grant-rollback", &plan)).expect("grant");
    let raw = Connection::open(&db).expect("raw sqlite");
    raw.execute_batch(
        "CREATE TRIGGER inject_outbox_failure
         BEFORE INSERT ON event_outbox
         BEGIN
           SELECT RAISE(ABORT, 'injected outbox failure');
         END;",
    )
    .expect("trigger");
    drop(raw);
    let error = start_job(
        &mut uow,
        &plan.plan_id,
        "test",
        "rollback-key",
        &[grant_id("grant-rollback")],
        1_500,
    )
    .expect_err("outbox failure must abort start");
    assert_eq!(error.code, ErrorCode::Database);
    let job_id = job_id_for(workspace_id().as_str(), None, "test", "rollback-key").expect("job id");
    assert!(within_transaction(&mut uow, |repositories| {
        repositories.jobs().get_job(&job_id)
    })
    .expect("job read")
    .is_none());
    let grant = within_transaction(&mut uow, |repositories| {
        repositories.policy().get_grant(&grant_id("grant-rollback"))
    })
    .expect("grant read")
    .expect("grant");
    assert_eq!(grant.remaining_uses, 1);
    let entry_id = format!(
        "budget-{}-{}",
        job_id,
        &plan.canonical_plan_hash.as_str()[..16]
    );
    assert!(within_transaction(&mut uow, |repositories| {
        repositories.policy().get_budget_entry(&entry_id)
    })
    .expect("budget read")
    .is_none());
    assert!(within_transaction(&mut uow, |repositories| {
        repositories.outbox().list_pending_events(10)
    })
    .expect("outbox")
    .is_empty());
}

#[test]
fn typed_start_entrypoints_require_matching_plans_and_replay_jobs(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("start-typed")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let prep = preparation_plan(&mut uow)?;
    let prep_start = start_preparation(&mut uow, &prep.plan_id, "test", "prep-key", &[], 1_000)?;
    assert!(prep_start.created);
    assert_eq!(
        prep_start.job.kind,
        autov_contracts::job::JobKind::Preparation
    );
    let prep_replay = start_preparation(&mut uow, &prep.plan_id, "test", "prep-key", &[], 1_100)?;
    assert!(!prep_replay.created);
    assert_eq!(prep_replay.job.job_id, prep_start.job.job_id);
    let wrong = start_production(&mut uow, &prep.plan_id, "test", "wrong-prod", &[], 1_200)
        .expect_err("production start must reject a preparation plan");
    assert_eq!(wrong.code, ErrorCode::ValidationFailed);

    let project_id = ProjectId::new("typed-start-project")?;
    let project = create_project(
        &mut uow,
        &CreateProjectRequest {
            workspace_id: workspace_id(),
            project_id: Some(project_id.clone()),
            name: "Typed start".to_owned(),
            goal: VideoGoalSpec::new("Typed start"),
            initial_composition: None,
            actor: "test".to_owned(),
        },
        1_300,
    )?;
    let scene_id = autov_contracts::ids::SceneId::new("scene-1")?;
    let layer_id = autov_contracts::ids::LayerId::new("text-1")?;
    let duration = autov_contracts::time::RationalTime::new(1, 1, 1)?;
    apply_commands(
        &mut uow,
        &ApplyCommandsRequest {
            project_id: project_id.clone(),
            base_revision_id: project.initial_revision.revision_id.clone(),
            idempotency_key: "typed-start-scene".to_owned(),
            commands: vec![
                CompositionCommand::AddScene {
                    scene_id: scene_id.clone(),
                    duration,
                },
                CompositionCommand::AddLayer {
                    scene_id: scene_id.clone(),
                    layer: Layer {
                        id: layer_id,
                        parent: None,
                        transform: Transform::default(),
                        opacity: 1.0,
                        content: LayerContent::Text(TextLayer {
                            text: "typed start".to_owned(),
                            font_family: "Noto Sans SC".to_owned(),
                            font_fallbacks: Vec::new(),
                            font_size: 32.0,
                            color: Color::opaque(255, 255, 255),
                            max_width: None,
                            line_height: None,
                        }),

                        clip_rect: None,

                        overlay_role: None,

                        overlay_target: None,
                    },
                },
                CompositionCommand::SetPrimaryPlacement {
                    placement: PlacementMode::Sequential {
                        ordered_refs: vec![scene_id],
                        constraints: Vec::new(),
                    },
                },
            ],
            actor: "test".to_owned(),
        },
        1_350,
    )?;
    let blobs = FileBlobStore::open(dir.path.join(".autov"))?;
    let production = create_production_plan(
        &mut uow,
        &blobs,
        &project_id,
        None,
        &ProductionCompileInput {
            fps: Fps::new(30, 1)?,
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,

            audio_sample_rate: None,
        },
    )?;
    let production_start = start_production(
        &mut uow,
        &production.plan_id,
        "test",
        "production-key",
        &[],
        1_400,
    )?;
    assert!(production_start.created);
    assert_eq!(
        production_start.job.kind,
        autov_contracts::job::JobKind::Production
    );
    let wrong = start_preparation(
        &mut uow,
        &production.plan_id,
        "test",
        "wrong-prep",
        &[],
        1_500,
    )
    .expect_err("preparation start must reject a production plan");
    assert_eq!(wrong.code, ErrorCode::ValidationFailed);
    let events = within_transaction(&mut uow, |repositories| {
        repositories.outbox().list_pending_events(10)
    })?;
    assert_eq!(events.len(), 2);
    Ok(())
}

use autov_contracts::capability::{FileSource, FontResource, ProviderBuild};
use autov_contracts::composition::{
    Color, Layer, LayerContent, PlacementMode, TextLayer, Transform,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{GrantId, ProjectId, WorkspaceId};
use autov_contracts::plan::EffectKind;
use autov_contracts::policy::{ApprovalOrigin, AuthorizationAction, GrantIssueRequest};
use autov_contracts::ports::UnitOfWork;
use autov_contracts::project::{
    ApplyCommandsRequest, CompositionCommand, CreateProjectRequest, VideoGoalSpec,
};
use autov_contracts::time::{Fps, RationalTime};
use autov_core::compiler::{compile_probe, ProductionCompileInput};
use autov_core::plan::{create_plan, create_production_plan, start_job};
use autov_core::plan_observation::{
    approval_snapshot, diagnose_plan_route, list_plan_estimates, list_route_decisions,
    refresh_plan_estimate,
};
use autov_core::plan_support::available_capability_snapshot;
use autov_core::policy::issue_grant;
use autov_core::project::{apply_commands, create_project, get_project};
use autov_core::transaction::within_transaction;
use autov_infra::{FileBlobStore, SqliteUnitOfWork};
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

fn probe_source() -> FileSource {
    FileSource {
        path: "source.mp4".to_owned(),
        content_hash: ContentHash::from_bytes(b"source"),
        byte_len: 6,
    }
}

fn create_scene_project(
    uow: &mut SqliteUnitOfWork,
    project_id: &ProjectId,
) -> Result<(), Box<dyn std::error::Error>> {
    let project = create_project(
        uow,
        &CreateProjectRequest {
            workspace_id: workspace_id(),
            project_id: Some(project_id.clone()),
            name: "Observation".to_owned(),
            goal: VideoGoalSpec::new("Observation"),
            initial_composition: None,
            actor: "test".to_owned(),
        },
        1_000,
    )?;
    let scene_id = autov_contracts::ids::SceneId::new("scene-1")?;
    let layer_id = autov_contracts::ids::LayerId::new("text-1")?;
    apply_commands(
        uow,
        &ApplyCommandsRequest {
            project_id: project_id.clone(),
            base_revision_id: project.initial_revision.revision_id.clone(),
            idempotency_key: "observation-scene".to_owned(),
            commands: vec![
                CompositionCommand::AddScene {
                    scene_id: scene_id.clone(),
                    duration: RationalTime::new(1, 1, 1)?,
                },
                CompositionCommand::AddLayer {
                    scene_id: scene_id.clone(),
                    layer: Layer {
                        id: layer_id,
                        parent: None,
                        transform: Transform::default(),
                        opacity: 1.0,
                        content: LayerContent::Text(TextLayer {
                            text: "Observation".to_owned(),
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
        1_100,
    )?;
    Ok(())
}

fn production_plan(
    uow: &mut SqliteUnitOfWork,
    project_id: &ProjectId,
    dir: &TestDir,
) -> Result<autov_contracts::plan::PlanEnvelope, Box<dyn std::error::Error>> {
    let project = get_project(uow, project_id)?.ok_or("project missing")?;
    let blobs = FileBlobStore::open(dir.path.join(".autov"))?;
    Ok(create_production_plan(
        uow,
        &blobs,
        project_id,
        Some(&project.head_revision_id),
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
    )?)
}

fn paid_probe_plan(
    uow: &mut SqliteUnitOfWork,
) -> Result<autov_contracts::plan::PlanEnvelope, Box<dyn std::error::Error>> {
    paid_probe_plan_for_source(uow, &probe_source())
}

fn paid_probe_plan_for_source(
    uow: &mut SqliteUnitOfWork,
    source: &FileSource,
) -> Result<autov_contracts::plan::PlanEnvelope, Box<dyn std::error::Error>> {
    let mut contract = compile_probe(&workspace_id(), source)?;
    contract.effects.insert(EffectKind::Paid);
    contract.cost_upper_bound = 100;
    Ok(create_plan(uow, contract)?)
}

fn paid_grant_request(
    plan: &autov_contracts::plan::PlanEnvelope,
    id: &str,
    expires_at_ms: Option<i64>,
) -> GrantIssueRequest {
    GrantIssueRequest {
        grant_id: GrantId::new(id).expect("grant id"),
        workspace_id: workspace_id(),
        project_id: None,
        actor: "test".to_owned(),
        action: AuthorizationAction::Paid,
        origin: ApprovalOrigin::TrustedLocalUserUi,
        plan_id: Some(plan.plan_id.clone()),
        plan_hash: Some(plan.canonical_plan_hash.clone()),
        agent_run_id: None,
        data_classes: Default::default(),
        destinations: Default::default(),
        cost_upper_bound: 100,
        resource_limits: Some(plan.contract.resource_limits.clone()),
        issued_at_ms: 1_000,
        expires_at_ms,
        policy_epoch: 1,
        remaining_uses: 1,
    }
}

#[test]
fn estimates_refresh_without_changing_plan_hash() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("plan-estimate")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = ProjectId::new("estimate-project")?;
    create_scene_project(&mut uow, &project_id)?;
    let plan = production_plan(&mut uow, &project_id, &dir)?;
    let hash_before = plan.canonical_plan_hash.clone();
    let first = refresh_plan_estimate(&mut uow, &plan.plan_id, 1_500)?;
    let second = refresh_plan_estimate(&mut uow, &plan.plan_id, 2_500)?;
    assert_eq!(first.plan_hash, hash_before);
    assert_eq!(second.plan_hash, hash_before);
    assert_eq!(first.estimated_duration_ms, Some(1_000));
    assert_eq!(second.estimated_duration_ms, Some(1_000));
    assert_ne!(first.estimate_id, second.estimate_id);
    assert!(!first.cache_candidates.is_empty());
    assert_eq!(first.cache_candidates, second.cache_candidates);
    assert!(first
        .cache_candidates
        .iter()
        .all(|hash| hash.as_str().len() == 64));
    let stored = within_transaction(&mut uow, |repositories| {
        repositories.plans().get_plan(&plan.plan_id)
    })?
    .expect("plan");
    assert_eq!(stored.canonical_plan_hash, hash_before);
    let estimates = list_plan_estimates(&mut uow, &plan.plan_id)?;
    assert_eq!(estimates.len(), 2);
    assert_eq!(estimates[0].observed_at_ms, 1_500);
    assert_eq!(estimates[1].observed_at_ms, 2_500);
    Ok(())
}

#[test]
fn route_diagnosis_explains_selected_routes_and_missing_provider(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("plan-route")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let available = available_capability_snapshot(false, false)?;
    let probe = create_plan(&mut uow, compile_probe(&workspace_id(), &probe_source())?)?;
    let decision = diagnose_plan_route(&mut uow, &probe.plan_id, &available, 1_500)?;
    assert!(decision.routes.iter().all(|route| route.available));
    assert!(decision.missing_requirements.is_empty());
    assert!(decision.evidence_refs.contains(&probe.canonical_plan_hash));

    let mut missing_contract = compile_probe(&workspace_id(), &probe_source())?;
    let missing_provider = "test-missing-provider";
    for binding in missing_contract.node_bindings.values_mut() {
        binding.provider_id = missing_provider.to_owned();
    }
    missing_contract.provider_builds.clear();
    missing_contract.provider_builds.insert(
        missing_provider.to_owned(),
        ProviderBuild {
            provider_id: missing_provider.to_owned(),
            version: "0.1.0".to_owned(),
            build_hash: ContentHash::from_bytes(b"missing-provider"),
        },
    );
    let missing = create_plan(&mut uow, missing_contract)?;
    let decision = diagnose_plan_route(&mut uow, &missing.plan_id, &available, 2_500)?;
    assert!(decision
        .missing_requirements
        .iter()
        .any(|requirement| requirement.code == "provider_unavailable"));
    assert!(decision.routes.iter().all(|route| !route.available));
    assert_eq!(list_route_decisions(&mut uow, &missing.plan_id)?.len(), 1);
    Ok(())
}

#[test]
fn approval_snapshot_reports_expired_and_mismatched_grants(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("plan-approval")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let plan = paid_probe_plan(&mut uow)?;
    issue_grant(
        &mut uow,
        paid_grant_request(&plan, "expired-grant", Some(1_500)),
    )?;
    let expired = approval_snapshot(&mut uow, &plan.plan_id, 2_000)?;
    assert!(!expired.complete);
    assert!(expired.missing_actions.contains(&AuthorizationAction::Paid));
    let error = start_job(
        &mut uow,
        &plan.plan_id,
        "test",
        "expired-snapshot",
        &[GrantId::new("expired-grant")?],
        2_000,
    )
    .expect_err("an expired approval snapshot must not start a job");
    assert_eq!(error.code, ErrorCode::AuthorizationExpired);

    issue_grant(
        &mut uow,
        paid_grant_request(&plan, "valid-grant", Some(3_000)),
    )?;
    let complete = approval_snapshot(&mut uow, &plan.plan_id, 2_000)?;
    assert!(complete.complete);
    assert!(complete.missing_actions.is_empty());
    let other = paid_probe_plan_for_source(
        &mut uow,
        &FileSource {
            path: "other.mp4".to_owned(),
            content_hash: ContentHash::from_bytes(b"other-source"),
            byte_len: 12,
        },
    )?;
    let mismatch = start_job(
        &mut uow,
        &other.plan_id,
        "test",
        "mismatched-snapshot",
        &[GrantId::new("valid-grant")?],
        2_000,
    )
    .expect_err("a grant for another plan must not start this job");
    assert_eq!(mismatch.code, ErrorCode::AuthorizationRequired);
    Ok(())
}

#[test]
fn compact_job_observation_preserves_failure_and_unchecked_status(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("job-observation")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = ProjectId::new("observation-job-project")?;
    create_scene_project(&mut uow, &project_id)?;
    let plan = production_plan(&mut uow, &project_id, &dir)?;
    let failed_job = autov_contracts::job::Job {
        job_id: autov_contracts::ids::JobId::new("observation-job-failed")?,
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        kind: autov_contracts::job::JobKind::Production,
        state: autov_contracts::job::JobState::Failed,
        progress: autov_contracts::job::JobProgress::default(),
        cancel_requested: false,
        aggregate_version: 1,
        created_at_ms: 2_000,
        updated_at_ms: 2_001,
        terminal_reason: Some("encoder exhausted".to_owned()),
    };
    let running_job = autov_contracts::job::Job {
        job_id: autov_contracts::ids::JobId::new("observation-job-running")?,
        plan_id: plan.plan_id,
        plan_hash: plan.canonical_plan_hash.clone(),
        kind: autov_contracts::job::JobKind::Production,
        state: autov_contracts::job::JobState::Running,
        progress: autov_contracts::job::JobProgress::default(),
        cancel_requested: false,
        aggregate_version: 1,
        created_at_ms: 2_000,
        updated_at_ms: 2_001,
        terminal_reason: None,
    };
    uow.transaction(&mut |repositories| {
        repositories.jobs().insert_job(&failed_job)?;
        repositories.jobs().insert_job(&running_job)
    })?;
    let scope = autov_contracts::observation::ObservationScope {
        actor: "observation-test".to_owned(),
        workspace_id: workspace_id(),
        project_id: Some(project_id),
    };
    let failed_observation = autov_core::observation::job_compact_observation(
        &mut uow,
        &autov_contracts::observation::JobObservationRequest {
            scope: scope.clone(),
            job_id: failed_job.job_id.clone(),
        },
    )?;
    assert_eq!(
        failed_observation.subject_kind,
        autov_contracts::observation::ObservationSubjectKind::Job
    );
    assert_eq!(failed_observation.domain_status, "failed");
    assert_eq!(failed_observation.blocking_issues.len(), 1);
    assert_eq!(failed_observation.blocking_issues[0].code, "job_failed");
    assert!(failed_observation.blocking_issues[0]
        .message
        .contains("encoder exhausted"));
    assert_eq!(
        failed_observation.full_report_ref.as_deref(),
        Some("autov://jobs/observation-job-failed")
    );
    assert!(failed_observation
        .evidence_refs
        .contains(&failed_job.plan_hash.as_str().to_owned()));
    let running_observation = autov_core::observation::job_compact_observation(
        &mut uow,
        &autov_contracts::observation::JobObservationRequest {
            scope,
            job_id: running_job.job_id,
        },
    )?;
    assert_eq!(running_observation.domain_status, "running");
    assert!(running_observation.blocking_issues.is_empty());
    assert_eq!(running_observation.unchecked_gaps, vec!["job_not_terminal"]);
    Ok(())
}

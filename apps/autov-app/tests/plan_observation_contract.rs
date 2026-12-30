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
            max_evidence_refs: None,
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
            max_evidence_refs: None,
        },
    )?;
    assert_eq!(running_observation.domain_status, "running");
    assert!(running_observation.blocking_issues.is_empty());
    assert_eq!(running_observation.unchecked_gaps, vec!["job_not_terminal"]);
    Ok(())
}

#[test]
fn compact_acceptance_observation_preserves_pending_review_and_blocking_gaps(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("acceptance-observation")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = ProjectId::new("observation-acceptance-project")?;
    create_scene_project(&mut uow, &project_id)?;
    let plan = production_plan(&mut uow, &project_id, &dir)?;
    let head_revision = get_project(&mut uow, &project_id)?
        .ok_or("project missing")?
        .head_revision_id;
    let blocked_job = autov_contracts::job::Job {
        job_id: autov_contracts::ids::JobId::new("observation-acceptance-job")?,
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        kind: autov_contracts::job::JobKind::Production,
        state: autov_contracts::job::JobState::Failed,
        progress: autov_contracts::job::JobProgress::default(),
        cancel_requested: false,
        aggregate_version: 1,
        created_at_ms: 2_000,
        updated_at_ms: 2_001,
        terminal_reason: Some("render failed".to_owned()),
    };
    let ready_job = autov_contracts::job::Job {
        job_id: autov_contracts::ids::JobId::new("observation-acceptance-ready-job")?,
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        kind: autov_contracts::job::JobKind::Production,
        state: autov_contracts::job::JobState::Succeeded,
        progress: autov_contracts::job::JobProgress::default(),
        cancel_requested: false,
        aggregate_version: 1,
        created_at_ms: 2_000,
        updated_at_ms: 2_001,
        terminal_reason: Some("ok".to_owned()),
    };
    let blocked_report = autov_contracts::delivery::AcceptanceReport {
        acceptance_id: autov_contracts::ids::AcceptanceId::new("observation-acceptance")?,
        job_id: blocked_job.job_id.clone(),
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        project_id: Some(project_id.clone()),
        revision_id: Some(head_revision.clone()),
        goal: Some(VideoGoalSpec::new("Observation acceptance")),
        required_outputs: vec![autov_contracts::delivery::RequiredOutput {
            node_id: autov_contracts::ids::NodeId::new("observation-output")?,
            media_type: "video/mp4".to_owned(),
            artifact_kind: autov_contracts::content::ArtifactKind::RenderedVideo,
            satisfied: false,
            artifacts: Vec::new(),
        }],
        technical_status: autov_contracts::delivery::TechnicalStatus::Pending,
        policy_status: autov_contracts::delivery::PolicyStatus::Missing,
        review_status: autov_contracts::delivery::ReviewStatus::Pending,
        delivery_status: autov_contracts::delivery::DeliveryStatus::Blocked,
        losses: vec!["loss-1".to_owned()],
        warnings: vec!["warning-1".to_owned()],
        evidence_refs: vec![ContentHash::from_bytes(b"acceptance-evidence")],
        review: None,
        created_at_ms: 2_000,
        updated_at_ms: 2_001,
    };
    let ready_report = autov_contracts::delivery::AcceptanceReport {
        acceptance_id: autov_contracts::ids::AcceptanceId::new("observation-acceptance-ready")?,
        job_id: ready_job.job_id.clone(),
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        project_id: Some(project_id.clone()),
        revision_id: Some(head_revision),
        goal: Some(VideoGoalSpec::new("Observation acceptance ready")),
        required_outputs: vec![autov_contracts::delivery::RequiredOutput {
            node_id: autov_contracts::ids::NodeId::new("observation-ready-output")?,
            media_type: "video/mp4".to_owned(),
            artifact_kind: autov_contracts::content::ArtifactKind::RenderedVideo,
            satisfied: true,
            artifacts: Vec::new(),
        }],
        technical_status: autov_contracts::delivery::TechnicalStatus::Passed,
        policy_status: autov_contracts::delivery::PolicyStatus::NotRequired,
        review_status: autov_contracts::delivery::ReviewStatus::Pending,
        delivery_status: autov_contracts::delivery::DeliveryStatus::ReadyForReview,
        losses: Vec::new(),
        warnings: Vec::new(),
        evidence_refs: vec![ContentHash::from_bytes(b"acceptance-ready-evidence")],
        review: None,
        created_at_ms: 2_000,
        updated_at_ms: 2_001,
    };
    uow.transaction(&mut |repositories| {
        repositories.jobs().insert_job(&blocked_job)?;
        repositories.jobs().insert_job(&ready_job)?;
        repositories
            .delivery()
            .insert_acceptance_report(&blocked_report)?;
        repositories
            .delivery()
            .insert_acceptance_report(&ready_report)
    })?;
    let scope = autov_contracts::observation::ObservationScope {
        actor: "observation-test".to_owned(),
        workspace_id: workspace_id(),
        project_id: Some(project_id),
    };
    let blocked = autov_core::observation::acceptance_compact_observation(
        &mut uow,
        &autov_contracts::observation::AcceptanceObservationRequest {
            scope: scope.clone(),
            job_id: blocked_job.job_id.clone(),
            max_evidence_refs: None,
        },
    )?;
    assert_eq!(
        blocked.subject_kind,
        autov_contracts::observation::ObservationSubjectKind::AcceptanceReport
    );
    assert_eq!(blocked.subject_id, "observation-acceptance");
    assert_eq!(blocked.domain_status, "blocked");
    assert_eq!(blocked.review_state.as_deref(), Some("pending"));
    assert!(blocked
        .blocking_issues
        .iter()
        .any(|issue| issue.code == "policy_missing"));
    assert!(blocked
        .authorization_gaps
        .contains(&"policy_missing".to_owned()));
    assert!(blocked
        .unchecked_gaps
        .contains(&"technical_not_checked".to_owned()));
    assert!(blocked
        .unchecked_gaps
        .contains(&"required_output_unsatisfied:video/mp4".to_owned()));
    assert!(blocked.evidence_refs.contains(
        &ContentHash::from_bytes(b"acceptance-evidence")
            .as_str()
            .to_owned()
    ));
    assert_eq!(
        blocked.full_report_ref.as_deref(),
        Some("autov://acceptance-reports/observation-acceptance")
    );
    assert!(blocked.summary.contains("losses=1"));
    assert!(blocked.summary.contains("warnings=1"));
    let ready = autov_core::observation::acceptance_compact_observation(
        &mut uow,
        &autov_contracts::observation::AcceptanceObservationRequest {
            scope,
            job_id: ready_job.job_id,
            max_evidence_refs: None,
        },
    )?;
    assert_eq!(ready.domain_status, "ready_for_review");
    assert_eq!(ready.review_state.as_deref(), Some("pending"));
    assert!(ready.blocking_issues.is_empty());
    assert!(ready.unchecked_gaps.is_empty());
    assert!(ready.authorization_gaps.is_empty());
    let missing = autov_core::observation::acceptance_compact_observation(
        &mut uow,
        &autov_contracts::observation::AcceptanceObservationRequest {
            scope: autov_contracts::observation::ObservationScope {
                actor: "observation-test".to_owned(),
                workspace_id: workspace_id(),
                project_id: None,
            },
            job_id: autov_contracts::ids::JobId::new("observation-acceptance-missing")?,
            max_evidence_refs: None,
        },
    )
    .expect_err("missing acceptance report must not be fabricated");
    assert_eq!(missing.code, ErrorCode::NotFound);
    Ok(())
}

#[test]
fn issue_observation_from_snapshot_preserves_blocking_errors_and_coverage_gaps(
) -> Result<(), Box<dyn std::error::Error>> {
    let project_id = ProjectId::new("observation-issue-project")?;
    let revision_id = autov_contracts::ids::RevisionId::new("observation-issue-revision")?;
    let error_issue = autov_contracts::checks::CheckIssue {
        issue_id: "issue-1".to_owned(),
        rule_id: "text.overflow".to_owned(),
        rule_version: "v096-check-v1".to_owned(),
        scope: autov_contracts::checks::CheckScope::Composition,
        phase: autov_contracts::checks::CheckPhase::Editing,
        severity: autov_contracts::checks::CheckSeverity::Error,
        target: autov_contracts::checks::CheckTarget::Project {
            project_id: project_id.clone(),
        },
        message: "text overflows".to_owned(),
        evidence_refs: vec![ContentHash::from_bytes(b"issue-evidence")],
        suggestion: Some("reduce text".to_owned()),
        missing_evidence: false,
    };
    let warning_issue = autov_contracts::checks::CheckIssue {
        issue_id: "issue-2".to_owned(),
        rule_id: "text.warning".to_owned(),
        rule_version: "v096-check-v1".to_owned(),
        scope: autov_contracts::checks::CheckScope::Composition,
        phase: autov_contracts::checks::CheckPhase::Editing,
        severity: autov_contracts::checks::CheckSeverity::Warning,
        target: autov_contracts::checks::CheckTarget::Project {
            project_id: project_id.clone(),
        },
        message: "minor warning".to_owned(),
        evidence_refs: Vec::new(),
        suggestion: None,
        missing_evidence: false,
    };
    let snapshot = autov_contracts::checks::CheckSnapshot {
        snapshot_id: "observation-issue-snapshot".to_owned(),
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        revision_id: revision_id.clone(),
        head_revision_id: revision_id,
        stale: false,
        stale_reason: None,
        rule_set_version: "v096-check-v1".to_owned(),
        input_digest: ContentHash::from_bytes(b"issue-input-digest"),
        generated_at_ms: 1_000,
        scopes: vec![
            autov_contracts::checks::CheckScopeStatus {
                scope: autov_contracts::checks::CheckScope::Composition,
                coverage: autov_contracts::checks::CheckCoverage::Executed,
                reason: None,
                issue_count: 2,
            },
            autov_contracts::checks::CheckScopeStatus {
                scope: autov_contracts::checks::CheckScope::Delivery,
                coverage: autov_contracts::checks::CheckCoverage::NotGenerated,
                reason: Some("no delivery".to_owned()),
                issue_count: 0,
            },
        ],
        issues: vec![error_issue, warning_issue],
        counts: autov_contracts::checks::CheckCounts {
            error: 1,
            warning: 1,
            info: 0,
            total: 2,
            blocking: 1,
        },
        draft_issues: Vec::new(),
        draft_counts: autov_contracts::checks::CheckCounts::default(),
        complete: false,
        passed: false,
    };
    let scope = autov_contracts::observation::ObservationScope {
        actor: "test".to_owned(),
        workspace_id: workspace_id(),
        project_id: Some(project_id),
    };
    let observation = autov_core::observation::issue_observation_from_snapshot(&scope, &snapshot)?;
    assert_eq!(
        observation.subject_kind,
        autov_contracts::observation::ObservationSubjectKind::IssueRecord
    );
    assert_eq!(
        observation.subject_id,
        ContentHash::from_bytes(b"issue-input-digest")
            .as_str()
            .to_owned()
    );
    assert_eq!(observation.domain_status, "incomplete");
    assert!(observation.summary.contains("issues=2"));
    assert!(observation.summary.contains("blocking=1"));
    assert!(observation.summary.contains("errors=1"));
    assert!(observation.summary.contains("warnings=1"));
    assert!(observation.summary.contains("drafts=0"));
    assert!(observation.summary.contains("stale=false"));
    assert!(observation.summary.contains("complete=false"));
    assert_eq!(observation.blocking_issues.len(), 1);
    assert_eq!(observation.blocking_issues[0].code, "text.overflow");
    assert!(observation.blocking_issues[0]
        .message
        .contains("text overflows"));
    assert!(observation.blocking_issues[0]
        .message
        .contains("reduce text"));
    assert!(observation
        .unchecked_gaps
        .contains(&"checks_incomplete".to_owned()));
    assert!(observation
        .unchecked_gaps
        .contains(&"check_scope_not_generated:delivery".to_owned()));
    assert!(observation.evidence_refs.contains(
        &ContentHash::from_bytes(b"issue-input-digest")
            .as_str()
            .to_owned()
    ));
    assert!(observation.evidence_refs.contains(
        &ContentHash::from_bytes(b"issue-evidence")
            .as_str()
            .to_owned()
    ));
    assert!(observation
        .object_refs
        .contains(&"observation-issue-project".to_owned()));
    assert!(observation.object_refs.contains(&"issue-1".to_owned()));
    assert_eq!(
        observation.full_report_ref.as_deref(),
        Some("autov://check-snapshots/observation-issue-snapshot")
    );
    observation.validate()?;
    Ok(())
}

#[test]
fn issue_compact_observation_reads_real_check_snapshot() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("issue-observation")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = ProjectId::new("observation-issue-live-project")?;
    create_scene_project(&mut uow, &project_id)?;
    let scope = autov_contracts::observation::ObservationScope {
        actor: "test".to_owned(),
        workspace_id: workspace_id(),
        project_id: Some(project_id),
    };
    let observation = autov_core::observation::issue_compact_observation(
        &mut uow,
        &autov_contracts::observation::IssueObservationRequest {
            scope,
            revision_id: None,
            scopes: Vec::new(),
            max_evidence_refs: None,
        },
        1_700_000_000_000,
    )?;
    assert_eq!(
        observation.subject_kind,
        autov_contracts::observation::ObservationSubjectKind::IssueRecord
    );
    assert!(observation.summary.starts_with("checks issues="));
    observation.validate()?;
    Ok(())
}

#[test]
fn compact_preview_observation_preserves_pending_requirements_and_evidence(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("preview-observation")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = ProjectId::new("observation-preview-project")?;
    create_scene_project(&mut uow, &project_id)?;
    let project = get_project(&mut uow, &project_id)?.ok_or("project missing")?;
    let scene_id = autov_contracts::ids::SceneId::new("preview-scene")?;
    let proposal = autov_contracts::proposal::ProposalRecord {
        proposal_id: autov_contracts::ids::ProposalId::new("observation-preview")?,
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        actor_id: "test".to_owned(),
        base_revision_id: project.head_revision_id,
        targets: vec![autov_contracts::draft::DraftTarget::ProjectRoot],
        input_drafts: Vec::new(),
        commands: vec![CompositionCommand::AddScene {
            scene_id: scene_id.clone(),
            duration: RationalTime::new(1, 1, 1)?,
        }],
        command_digest: ContentHash::from_bytes(b"preview-command"),
        changed_objects: vec![autov_contracts::project::ChangedObject {
            kind: "scene".to_owned(),
            id: "preview-scene".to_owned(),
        }],
        affected_scene_ids: vec![scene_id],
        warnings: vec!["preview-warning".to_owned()],
        missing_requirements: vec!["preview-missing-requirement".to_owned()],
        disposition: autov_contracts::proposal::ProposalDisposition::Pending,
        adopted_revision_id: None,
        adopted_unchanged: false,
        consumed_drafts: Vec::new(),
        adopted_changed_objects: Vec::new(),
        created_at_ms: 2_000,
        updated_at_ms: 2_001,
        recipe: None,
    };
    uow.transaction(&mut |repositories| repositories.projects().insert_proposal(&proposal))?;
    let scope = autov_contracts::observation::ObservationScope {
        actor: "test".to_owned(),
        workspace_id: workspace_id(),
        project_id: Some(project_id),
    };
    let observation = autov_core::observation::preview_compact_observation(
        &mut uow,
        &autov_contracts::observation::PreviewObservationRequest {
            scope: scope.clone(),
            proposal_id: proposal.proposal_id.clone(),
            max_evidence_refs: None,
        },
    )?;
    assert_eq!(
        observation.subject_kind,
        autov_contracts::observation::ObservationSubjectKind::ChangeImpactPreview
    );
    assert_eq!(observation.subject_id, "observation-preview");
    assert_eq!(observation.domain_status, "pending");
    assert_eq!(observation.review_state.as_deref(), Some("pending"));
    assert_eq!(observation.blocking_issues.len(), 1);
    assert_eq!(observation.blocking_issues[0].code, "missing_requirement");
    assert_eq!(
        observation.blocking_issues[0].message,
        "preview-missing-requirement"
    );
    assert_eq!(observation.unchecked_gaps, vec!["preview_not_adopted"]);
    assert!(observation
        .object_refs
        .contains(&"scene:preview-scene".to_owned()));
    assert!(observation
        .object_refs
        .contains(&"preview-scene".to_owned()));
    assert!(observation.evidence_refs.contains(
        &ContentHash::from_bytes(b"preview-command")
            .as_str()
            .to_owned()
    ));
    assert_eq!(
        observation.full_report_ref.as_deref(),
        Some("autov://proposals/observation-preview")
    );
    assert!(observation.summary.contains("warnings=1"));
    assert!(observation.summary.contains("missing_requirements=1"));
    observation.validate()?;
    let missing = autov_core::observation::preview_compact_observation(
        &mut uow,
        &autov_contracts::observation::PreviewObservationRequest {
            scope,
            proposal_id: autov_contracts::ids::ProposalId::new("observation-preview-missing")?,
            max_evidence_refs: None,
        },
    )
    .expect_err("missing proposal must not be fabricated");
    assert_eq!(missing.code, ErrorCode::NotFound);
    Ok(())
}

#[test]
fn compact_execution_observation_reports_providers_and_unknown_cost(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("execution-observation")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = ProjectId::new("observation-execution-project")?;
    create_scene_project(&mut uow, &project_id)?;
    let plan = production_plan(&mut uow, &project_id, &dir)?;
    let job = autov_contracts::job::Job {
        job_id: autov_contracts::ids::JobId::new("observation-execution-job")?,
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        kind: autov_contracts::job::JobKind::Production,
        state: autov_contracts::job::JobState::Succeeded,
        progress: autov_contracts::job::JobProgress::default(),
        cancel_requested: false,
        aggregate_version: 1,
        created_at_ms: 3_000,
        updated_at_ms: 3_001,
        terminal_reason: Some("ok".to_owned()),
    };
    let record_one = autov_contracts::job::ExecutionRecord {
        job_id: job.job_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        node_id: autov_contracts::ids::NodeId::new("observation-execution-node-1")?,
        attempt_no: 1,
        lease_epoch: 1,
        actual_provider: "provider-a".to_owned(),
        actual_route: "local".to_owned(),
        actual_cache_hit: false,
        input_output_hashes: vec![ContentHash::from_bytes(b"execution-input-1")],
        actual_duration_ms: Some(100),
        resource_use: Some("default".to_owned()),
        billed_or_unknown_cost: 0,
        cost_unknown: false,
        diagnostic_refs: vec![ContentHash::from_bytes(b"execution-diagnostic-1")],
        observed_dependencies: Vec::new(),
        cache_undeclared: false,
    };
    let record_two = autov_contracts::job::ExecutionRecord {
        job_id: job.job_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        node_id: autov_contracts::ids::NodeId::new("observation-execution-node-2")?,
        attempt_no: 1,
        lease_epoch: 1,
        actual_provider: "provider-b".to_owned(),
        actual_route: "remote".to_owned(),
        actual_cache_hit: true,
        input_output_hashes: vec![ContentHash::from_bytes(b"execution-output-2")],
        actual_duration_ms: Some(200),
        resource_use: None,
        billed_or_unknown_cost: -1,
        cost_unknown: true,
        diagnostic_refs: Vec::new(),
        observed_dependencies: Vec::new(),
        cache_undeclared: true,
    };
    uow.transaction(&mut |repositories| {
        repositories.jobs().insert_job(&job)?;
        repositories
            .execution_records()
            .insert_execution_record(&record_one, 3_100)?;
        repositories
            .execution_records()
            .insert_execution_record(&record_two, 3_101)
    })?;
    let scope = autov_contracts::observation::ObservationScope {
        actor: "observation-test".to_owned(),
        workspace_id: workspace_id(),
        project_id: Some(project_id),
    };
    let observation = autov_core::observation::execution_compact_observation(
        &mut uow,
        &autov_contracts::observation::ExecutionObservationRequest {
            scope: scope.clone(),
            job_id: job.job_id.clone(),
            max_evidence_refs: None,
        },
    )?;
    assert_eq!(
        observation.subject_kind,
        autov_contracts::observation::ObservationSubjectKind::ExecutionRecord
    );
    assert_eq!(observation.subject_id, "observation-execution-job");
    assert_eq!(observation.domain_status, "executed");
    assert!(observation.summary.contains("records=2"));
    assert!(observation.summary.contains("providers=2"));
    assert!(observation.summary.contains("cache_hits=1"));
    assert!(observation.summary.contains("cost_unknown=1"));
    assert!(observation
        .unchecked_gaps
        .contains(&"execution_cost_unknown".to_owned()));
    assert!(observation
        .unchecked_gaps
        .contains(&"execution_cache_undeclared".to_owned()));
    assert!(observation
        .object_refs
        .contains(&"observation-execution-node-1".to_owned()));
    assert!(observation
        .object_refs
        .contains(&"observation-execution-node-2".to_owned()));
    assert!(observation.evidence_refs.contains(
        &ContentHash::from_bytes(b"execution-input-1")
            .as_str()
            .to_owned()
    ));
    assert!(observation.evidence_refs.contains(
        &ContentHash::from_bytes(b"execution-diagnostic-1")
            .as_str()
            .to_owned()
    ));
    assert_eq!(
        observation.full_report_ref.as_deref(),
        Some("autov://jobs/observation-execution-job/execution-records")
    );
    observation.validate()?;
    let missing = autov_core::observation::execution_compact_observation(
        &mut uow,
        &autov_contracts::observation::ExecutionObservationRequest {
            scope,
            job_id: autov_contracts::ids::JobId::new("observation-execution-missing")?,
            max_evidence_refs: None,
        },
    )
    .expect_err("missing execution records must not be fabricated");
    assert_eq!(missing.code, ErrorCode::NotFound);
    Ok(())
}

#[test]
fn evidence_limit_truncates_evidence_only_and_keeps_blocking_review_state(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("observation-truncation")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = ProjectId::new("observation-truncation-project")?;
    create_scene_project(&mut uow, &project_id)?;
    let plan = production_plan(&mut uow, &project_id, &dir)?;
    let job = autov_contracts::job::Job {
        job_id: autov_contracts::ids::JobId::new("observation-truncation-job")?,
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        kind: autov_contracts::job::JobKind::Production,
        state: autov_contracts::job::JobState::Failed,
        progress: autov_contracts::job::JobProgress::default(),
        cancel_requested: false,
        aggregate_version: 1,
        created_at_ms: 3_000,
        updated_at_ms: 3_001,
        terminal_reason: Some("render failed".to_owned()),
    };
    let report = autov_contracts::delivery::AcceptanceReport {
        acceptance_id: autov_contracts::ids::AcceptanceId::new(
            "observation-truncation-acceptance",
        )?,
        job_id: job.job_id.clone(),
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        project_id: Some(project_id.clone()),
        revision_id: None,
        goal: None,
        required_outputs: vec![autov_contracts::delivery::RequiredOutput {
            node_id: autov_contracts::ids::NodeId::new("observation-truncation-output")?,
            media_type: "video/mp4".to_owned(),
            artifact_kind: autov_contracts::content::ArtifactKind::RenderedVideo,
            satisfied: false,
            artifacts: Vec::new(),
        }],
        technical_status: autov_contracts::delivery::TechnicalStatus::Failed,
        policy_status: autov_contracts::delivery::PolicyStatus::Missing,
        review_status: autov_contracts::delivery::ReviewStatus::Pending,
        delivery_status: autov_contracts::delivery::DeliveryStatus::Blocked,
        losses: Vec::new(),
        warnings: Vec::new(),
        evidence_refs: vec![
            ContentHash::from_bytes(b"truncation-evidence-1"),
            ContentHash::from_bytes(b"truncation-evidence-2"),
            ContentHash::from_bytes(b"truncation-evidence-3"),
        ],
        review: None,
        created_at_ms: 3_000,
        updated_at_ms: 3_001,
    };
    uow.transaction(&mut |repositories| {
        repositories.jobs().insert_job(&job)?;
        repositories.delivery().insert_acceptance_report(&report)
    })?;
    let scope = autov_contracts::observation::ObservationScope {
        actor: "observation-test".to_owned(),
        workspace_id: workspace_id(),
        project_id: Some(project_id),
    };
    let truncated = autov_core::observation::acceptance_compact_observation(
        &mut uow,
        &autov_contracts::observation::AcceptanceObservationRequest {
            scope: scope.clone(),
            job_id: job.job_id.clone(),
            max_evidence_refs: Some(1),
        },
    )?;
    assert_eq!(truncated.evidence_refs.len(), 1);
    assert!(truncated.truncated);
    assert_eq!(truncated.omitted_count, 2);
    assert_eq!(truncated.review_state.as_deref(), Some("pending"));
    assert!(truncated
        .blocking_issues
        .iter()
        .any(|issue| issue.code == "technical_failed"));
    assert!(truncated
        .blocking_issues
        .iter()
        .any(|issue| issue.code == "policy_missing"));
    assert!(truncated
        .authorization_gaps
        .contains(&"policy_missing".to_owned()));
    assert!(truncated
        .unchecked_gaps
        .contains(&"required_output_unsatisfied:video/mp4".to_owned()));
    assert_eq!(
        truncated.full_report_ref.as_deref(),
        Some("autov://acceptance-reports/observation-truncation-acceptance")
    );
    truncated.validate()?;
    let untruncated = autov_core::observation::acceptance_compact_observation(
        &mut uow,
        &autov_contracts::observation::AcceptanceObservationRequest {
            scope: scope.clone(),
            job_id: job.job_id.clone(),
            max_evidence_refs: None,
        },
    )?;
    assert_eq!(untruncated.evidence_refs.len(), 3);
    assert!(!untruncated.truncated);
    assert_eq!(untruncated.omitted_count, 0);
    let job_truncated = autov_core::observation::job_compact_observation(
        &mut uow,
        &autov_contracts::observation::JobObservationRequest {
            scope,
            job_id: job.job_id.clone(),
            max_evidence_refs: Some(0),
        },
    )?;
    assert!(job_truncated.evidence_refs.is_empty());
    assert!(job_truncated.truncated);
    assert_eq!(job_truncated.omitted_count, 1);
    assert_eq!(job_truncated.blocking_issues[0].code, "job_failed");
    job_truncated.validate()?;
    Ok(())
}

#[test]
fn compact_import_observation_reports_rights_gap_and_evidence(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("import-observation")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = ProjectId::new("observation-import-project")?;
    create_scene_project(&mut uow, &project_id)?;
    let plan = production_plan(&mut uow, &project_id, &dir)?;
    let job = autov_contracts::job::Job {
        job_id: autov_contracts::ids::JobId::new("observation-import-job")?,
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        kind: autov_contracts::job::JobKind::Operation,
        state: autov_contracts::job::JobState::Succeeded,
        progress: autov_contracts::job::JobProgress::default(),
        cancel_requested: false,
        aggregate_version: 1,
        created_at_ms: 3_000,
        updated_at_ms: 3_001,
        terminal_reason: Some("ok".to_owned()),
    };
    let report = autov_contracts::content::ImportReport {
        import_id: autov_contracts::ids::ImportSessionId::new("observation-import")?,
        job_id: job.job_id.clone(),
        plan_id: plan.plan_id.clone(),
        purpose: autov_contracts::capability::SourceFetchPurpose::ImportForEditing,
        requested_url: "https://example.invalid/source".to_owned(),
        final_url: "https://example.invalid/source".to_owned(),
        redirect_count: 0,
        asset_id: autov_contracts::ids::AssetId::new("observation-import-asset")?,
        content_hash: ContentHash::from_bytes(b"import-observation-content"),
        media_type: "video/mp4".to_owned(),
        byte_len: 1_234,
        rights: autov_contracts::content::RightsRecord {
            status: autov_contracts::content::RightsStatus::Declared,
            use_right: autov_contracts::content::RightsStatus::Unknown,
            ..autov_contracts::content::RightsRecord::default()
        },
        warnings: vec!["warning-1".to_owned()],
        created_at_ms: 3_000,
        source_kind: autov_contracts::content::ImportSourceKind::DirectUrl,
        source_name: String::new(),
        format_report: None,
        dataset_report: None,
    };
    uow.transaction(&mut |repositories| {
        repositories.jobs().insert_job(&job)?;
        repositories.content().insert_import_report(&report)
    })?;
    let scope = autov_contracts::observation::ObservationScope {
        actor: "observation-test".to_owned(),
        workspace_id: workspace_id(),
        project_id: Some(project_id),
    };
    let observation = autov_core::observation::import_compact_observation(
        &mut uow,
        &autov_contracts::observation::ImportObservationRequest {
            scope: scope.clone(),
            job_id: job.job_id.clone(),
            max_evidence_refs: None,
        },
    )?;
    assert_eq!(
        observation.subject_kind,
        autov_contracts::observation::ObservationSubjectKind::ImportReport
    );
    assert_eq!(observation.subject_id, "observation-import");
    assert_eq!(observation.domain_status, "imported");
    assert!(observation
        .authorization_gaps
        .contains(&"import_rights_not_granted".to_owned()));
    assert!(observation
        .evidence_refs
        .contains(&report.content_hash.as_str().to_owned()));
    assert!(observation
        .object_refs
        .contains(&report.asset_id.as_str().to_owned()));
    assert_eq!(
        observation.full_report_ref.as_deref(),
        Some("autov://import-reports/observation-import-job")
    );
    assert!(observation.summary.contains("bytes=1234"));
    assert!(observation.summary.contains("warnings=1"));
    observation.validate()?;
    let missing = autov_core::observation::import_compact_observation(
        &mut uow,
        &autov_contracts::observation::ImportObservationRequest {
            scope,
            job_id: autov_contracts::ids::JobId::new("observation-import-missing")?,
            max_evidence_refs: None,
        },
    )
    .expect_err("missing import report must not be fabricated");
    assert_eq!(missing.code, ErrorCode::NotFound);
    Ok(())
}

#[test]
fn compact_artifact_observation_reports_resolved_and_missing_artifacts(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("artifact-observation")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = ProjectId::new("observation-artifact-project")?;
    create_scene_project(&mut uow, &project_id)?;
    let plan = production_plan(&mut uow, &project_id, &dir)?;
    let job = autov_contracts::job::Job {
        job_id: autov_contracts::ids::JobId::new("observation-artifact-job")?,
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        kind: autov_contracts::job::JobKind::Production,
        state: autov_contracts::job::JobState::Succeeded,
        progress: autov_contracts::job::JobProgress::default(),
        cancel_requested: false,
        aggregate_version: 1,
        created_at_ms: 3_000,
        updated_at_ms: 3_001,
        terminal_reason: Some("ok".to_owned()),
    };
    let node_id = plan.contract.graph.nodes[0].node_id.clone();
    let artifact_id = autov_contracts::ids::ArtifactId::new("observation-artifact-1")?;
    let content_hash = ContentHash::from_bytes(b"artifact-observation-content");
    let missing_id = autov_contracts::ids::ArtifactId::new("observation-artifact-missing")?;
    let missing_hash = ContentHash::from_bytes(b"artifact-observation-missing");
    let artifact = autov_contracts::content::Artifact {
        artifact_id: artifact_id.clone(),
        content_hash: content_hash.clone(),
        media_type: "video/mp4".to_owned(),
        byte_len: 28,
        kind: autov_contracts::content::ArtifactKind::RenderedVideo,
        created_at_ms: 3_000,
    };
    let attempt = autov_contracts::job::JobNodeAttempt {
        job_id: job.job_id.clone(),
        plan_node_id: node_id,
        attempt_no: 1,
        state: autov_contracts::job::AttemptState::Succeeded,
        lease_epoch: 1,
        lease_ref: None,
        checkpoint_ref: None,
        result_refs: vec![
            autov_contracts::content::ArtifactRef::new(artifact_id.clone(), content_hash.clone()),
            autov_contracts::content::ArtifactRef::new(missing_id.clone(), missing_hash.clone()),
        ],
        error: None,
        started_at_ms: Some(3_000),
        ended_at_ms: Some(3_001),
    };
    uow.transaction(&mut |repositories| {
        repositories.jobs().insert_job(&job)?;
        repositories.content().insert_artifact(&artifact)?;
        repositories.jobs().insert_attempt(&attempt)
    })?;
    let scope = autov_contracts::observation::ObservationScope {
        actor: "observation-test".to_owned(),
        workspace_id: workspace_id(),
        project_id: Some(project_id),
    };
    let observation = autov_core::observation::artifact_compact_observation(
        &mut uow,
        &autov_contracts::observation::ArtifactObservationRequest {
            scope: scope.clone(),
            job_id: job.job_id.clone(),
            max_evidence_refs: None,
        },
    )?;
    assert_eq!(
        observation.subject_kind,
        autov_contracts::observation::ObservationSubjectKind::ArtifactManifest
    );
    assert_eq!(observation.subject_id, "observation-artifact-job");
    assert_eq!(observation.domain_status, "succeeded");
    assert!(observation.summary.contains("references=2"));
    assert!(observation.summary.contains("resolved=1"));
    assert!(observation.summary.contains("missing=1"));
    assert!(observation.summary.contains("total_bytes=28"));
    assert!(observation.summary.contains("media_types=1"));
    assert!(observation.summary.contains("job_state=succeeded"));
    assert!(observation
        .object_refs
        .contains(&"observation-artifact-1".to_owned()));
    assert!(observation
        .object_refs
        .contains(&"observation-artifact-missing".to_owned()));
    assert_eq!(
        observation.unchecked_gaps,
        vec!["artifact_missing:observation-artifact-missing"]
    );
    assert!(observation
        .evidence_refs
        .contains(&content_hash.as_str().to_owned()));
    assert!(observation
        .evidence_refs
        .contains(&missing_hash.as_str().to_owned()));
    assert!(observation.blocking_issues.is_empty());
    assert_eq!(
        observation.full_report_ref.as_deref(),
        Some("autov://jobs/observation-artifact-job/artifact-manifest")
    );
    observation.validate()?;
    let missing = autov_core::observation::artifact_compact_observation(
        &mut uow,
        &autov_contracts::observation::ArtifactObservationRequest {
            scope,
            job_id: autov_contracts::ids::JobId::new("observation-artifact-missing-job")?,
            max_evidence_refs: None,
        },
    )
    .expect_err("missing job must not fabricate an artifact manifest");
    assert_eq!(missing.code, ErrorCode::NotFound);
    Ok(())
}

#[test]
fn observation_scope_rejects_mismatched_workspace_and_project(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("observation-scope")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = ProjectId::new("observation-scope-project")?;
    create_scene_project(&mut uow, &project_id)?;
    let plan = production_plan(&mut uow, &project_id, &dir)?;
    let job = autov_contracts::job::Job {
        job_id: autov_contracts::ids::JobId::new("observation-scope-job")?,
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        kind: autov_contracts::job::JobKind::Production,
        state: autov_contracts::job::JobState::Succeeded,
        progress: autov_contracts::job::JobProgress::default(),
        cancel_requested: false,
        aggregate_version: 1,
        created_at_ms: 3_000,
        updated_at_ms: 3_001,
        terminal_reason: Some("ok".to_owned()),
    };
    uow.transaction(&mut |repositories| repositories.jobs().insert_job(&job))?;
    let scope = autov_contracts::observation::ObservationScope {
        actor: "observation-test".to_owned(),
        workspace_id: workspace_id(),
        project_id: Some(project_id.clone()),
    };
    let request = |scope: &autov_contracts::observation::ObservationScope| {
        autov_contracts::observation::JobObservationRequest {
            scope: scope.clone(),
            job_id: job.job_id.clone(),
            max_evidence_refs: None,
        }
    };
    let valid = autov_core::observation::job_compact_observation(&mut uow, &request(&scope))?;
    valid.validate()?;
    let wrong_workspace = autov_contracts::observation::ObservationScope {
        workspace_id: autov_contracts::ids::WorkspaceId::new("other-workspace")?,
        ..scope.clone()
    };
    let error =
        autov_core::observation::job_compact_observation(&mut uow, &request(&wrong_workspace))
            .expect_err("foreign workspace scope must be rejected");
    assert_eq!(error.code, ErrorCode::WorkspaceMismatch);
    let wrong_project = autov_contracts::observation::ObservationScope {
        project_id: Some(ProjectId::new("other-project")?),
        ..scope.clone()
    };
    let error =
        autov_core::observation::job_compact_observation(&mut uow, &request(&wrong_project))
            .expect_err("foreign project scope must be rejected");
    assert_eq!(error.code, ErrorCode::AuthorizationRequired);
    let unscoped = autov_contracts::observation::ObservationScope {
        project_id: None,
        ..scope
    };
    autov_core::observation::job_compact_observation(&mut uow, &request(&unscoped))?;
    Ok(())
}

#[test]
fn agent_tool_gateway_reloads_project_revision_and_authorized_jobs(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("agent-tool-gateway-context")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = ProjectId::new("gateway-context-project")?;
    create_scene_project(&mut uow, &project_id)?;
    let project = get_project(&mut uow, &project_id)?.ok_or("project missing")?;
    let limits = autov_contracts::agent_run::AgentRunLimits {
        max_steps: 10,
        max_elapsed_ms: 10_000,
        max_cost_units: 1_000,
        max_consecutive_failures: 2,
    };
    let run = autov_contracts::agent_run::AgentRunRecord::new(
        "run-gateway-context".to_owned(),
        project_id.clone(),
        project.head_revision_id.clone(),
        autov_contracts::agent_run::AgentRunMode::Assisted,
        limits.clone(),
        Vec::new(),
        1_000,
    )?;
    autov_core::agent_run::create_agent_run(&mut uow, &run)?;
    let call = autov_contracts::mcp::McpToolCall {
        name: "get_job".to_owned(),
        arguments: serde_json::json!({ "job_id": "job-gateway-context" }),
    };
    let request = autov_core::tool_gateway::reload_and_authorize_agent_tool_call(
        &mut uow,
        "run-gateway-context",
        &call,
    )?;
    assert!(matches!(
        request,
        autov_contracts::api::HostRequest::GetJob { .. }
    ));
    let stale = autov_contracts::agent_run::AgentRunRecord::new(
        "run-gateway-stale".to_owned(),
        project_id.clone(),
        autov_contracts::ids::RevisionId::new("gateway-stale-revision")?,
        autov_contracts::agent_run::AgentRunMode::Assisted,
        limits.clone(),
        Vec::new(),
        1_000,
    )?;
    autov_core::agent_run::create_agent_run(&mut uow, &stale)?;
    let error = autov_core::tool_gateway::reload_and_authorize_agent_tool_call(
        &mut uow,
        "run-gateway-stale",
        &call,
    )
    .expect_err("stale run revision must be rejected");
    assert_eq!(error.code, ErrorCode::RevisionConflict);
    assert_eq!(error.stage.as_deref(), Some("tool_gateway"));
    assert!(error
        .suggestion
        .as_deref()
        .is_some_and(|suggestion| suggestion.contains("reload the current revision")));
    let missing_job_run = autov_contracts::agent_run::AgentRunRecord::new(
        "run-gateway-missing-job".to_owned(),
        project_id,
        project.head_revision_id,
        autov_contracts::agent_run::AgentRunMode::Assisted,
        limits,
        vec![autov_contracts::ids::JobId::new("job-gateway-missing")?],
        1_000,
    )?;
    autov_core::agent_run::create_agent_run(&mut uow, &missing_job_run)?;
    let error = autov_core::tool_gateway::reload_and_authorize_agent_tool_call(
        &mut uow,
        "run-gateway-missing-job",
        &call,
    )
    .expect_err("missing authorized job must be rejected");
    assert_eq!(error.code, ErrorCode::NotFound);
    assert_eq!(error.stage.as_deref(), Some("tool_gateway"));
    assert!(error
        .suggestion
        .as_deref()
        .is_some_and(|suggestion| suggestion.contains("authorization and job state")));
    Ok(())
}

#[test]
fn agent_run_authorization_rejects_cross_project_jobs_after_reload(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("agent-run-authorization-scope")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = ProjectId::new("authorization-scope-project")?;
    create_scene_project(&mut uow, &project_id)?;
    let main_plan = production_plan(&mut uow, &project_id, &dir)?;
    let main_head = get_project(&mut uow, &project_id)?
        .ok_or("project missing")?
        .head_revision_id;
    let other_project = ProjectId::new("authorization-scope-other")?;
    create_scene_project(&mut uow, &other_project)?;
    let other_plan = production_plan(&mut uow, &other_project, &dir)?;
    let job_for = |id: &str,
                   plan: &autov_contracts::plan::PlanEnvelope|
     -> Result<autov_contracts::job::Job, Box<dyn std::error::Error>> {
        Ok(autov_contracts::job::Job {
            job_id: autov_contracts::ids::JobId::new(id)?,
            plan_id: plan.plan_id.clone(),
            plan_hash: plan.canonical_plan_hash.clone(),
            kind: autov_contracts::job::JobKind::Production,
            state: autov_contracts::job::JobState::Succeeded,
            progress: autov_contracts::job::JobProgress::default(),
            cancel_requested: false,
            aggregate_version: 1,
            created_at_ms: 5_000,
            updated_at_ms: 5_001,
            terminal_reason: Some("ok".to_owned()),
        })
    };
    let main_job = job_for("authorization-scope-main-job", &main_plan)?;
    let other_job = job_for("authorization-scope-other-job", &other_plan)?;
    uow.transaction(&mut |repositories| {
        repositories.jobs().insert_job(&main_job)?;
        repositories.jobs().insert_job(&other_job)
    })?;
    let limits = autov_contracts::agent_run::AgentRunLimits {
        max_steps: 10,
        max_elapsed_ms: 10_000,
        max_cost_units: 1_000,
        max_consecutive_failures: 2,
    };
    let mut valid = autov_contracts::agent_run::AgentRunRecord::new(
        "run-scope-valid".to_owned(),
        project_id.clone(),
        main_head.clone(),
        autov_contracts::agent_run::AgentRunMode::Assisted,
        limits.clone(),
        vec![main_job.job_id.clone()],
        1_000,
    )?;
    autov_core::agent_run::create_agent_run(&mut uow, &valid)?;
    valid.interrupt(1_100)?;
    autov_core::agent_run::update_agent_run(&mut uow, &valid)?;
    let resumed =
        autov_core::agent_run::resume_agent_run_after_reload(&mut uow, "run-scope-valid", 1_200)?;
    assert_eq!(
        resumed.status,
        autov_contracts::agent_run::AgentRunStatus::Running
    );
    let mut cross = autov_contracts::agent_run::AgentRunRecord::new(
        "run-scope-cross".to_owned(),
        project_id.clone(),
        main_head.clone(),
        autov_contracts::agent_run::AgentRunMode::Assisted,
        limits.clone(),
        vec![other_job.job_id.clone()],
        1_000,
    )?;
    autov_core::agent_run::create_agent_run(&mut uow, &cross)?;
    cross.interrupt(1_100)?;
    autov_core::agent_run::update_agent_run(&mut uow, &cross)?;
    let error =
        autov_core::agent_run::resume_agent_run_after_reload(&mut uow, "run-scope-cross", 1_200)
            .expect_err("cross-project authorized job must not resume");
    assert_eq!(error.code, ErrorCode::AuthorizationRequired);
    assert_eq!(error.stage.as_deref(), Some("agent_run.reload"));
    assert!(error
        .suggestion
        .as_deref()
        .is_some_and(|suggestion| suggestion.contains("authorization and job state")));
    let cross_tool = autov_contracts::agent_run::AgentRunRecord::new(
        "run-scope-cross-tool".to_owned(),
        project_id,
        main_head,
        autov_contracts::agent_run::AgentRunMode::Assisted,
        limits,
        vec![other_job.job_id.clone()],
        2_000,
    )?;
    autov_core::agent_run::create_agent_run(&mut uow, &cross_tool)?;
    let call = autov_contracts::mcp::McpToolCall {
        name: "get_job".to_owned(),
        arguments: serde_json::json!({ "job_id": other_job.job_id.as_str() }),
    };
    let error = autov_core::tool_gateway::reload_and_authorize_agent_tool_call(
        &mut uow,
        "run-scope-cross-tool",
        &call,
    )
    .expect_err("cross-project authorized job must not pass tool gateway");
    assert_eq!(error.code, ErrorCode::AuthorizationRequired);
    assert_eq!(error.stage.as_deref(), Some("tool_gateway"));
    assert!(error
        .suggestion
        .as_deref()
        .is_some_and(|suggestion| suggestion.contains("authorization and job state")));
    Ok(())
}

#[test]
fn experience_statistics_are_derived_from_real_jobs_records_and_acceptance(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("experience-statistics")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = ProjectId::new("experience-project")?;
    create_scene_project(&mut uow, &project_id)?;
    let plan = production_plan(&mut uow, &project_id, &dir)?;
    let head_revision = get_project(&mut uow, &project_id)?
        .ok_or("project missing")?
        .head_revision_id;
    let other_project_id = ProjectId::new("experience-other-project")?;
    create_project(
        &mut uow,
        &CreateProjectRequest {
            workspace_id: workspace_id(),
            project_id: Some(other_project_id.clone()),
            name: "Other experience project".to_owned(),
            goal: VideoGoalSpec::new("Other experience project"),
            initial_composition: None,
            actor: "test".to_owned(),
        },
        1_000,
    )?;
    let states = [
        (
            "experience-job-succeeded",
            autov_contracts::job::JobState::Succeeded,
        ),
        (
            "experience-job-failed",
            autov_contracts::job::JobState::Failed,
        ),
        (
            "experience-job-cancelled",
            autov_contracts::job::JobState::Cancelled,
        ),
        (
            "experience-job-running",
            autov_contracts::job::JobState::Running,
        ),
    ];
    let mut jobs = Vec::new();
    for (index, (id, state)) in states.into_iter().enumerate() {
        jobs.push(autov_contracts::job::Job {
            job_id: autov_contracts::ids::JobId::new(id)?,
            plan_id: plan.plan_id.clone(),
            plan_hash: plan.canonical_plan_hash.clone(),
            kind: autov_contracts::job::JobKind::Production,
            state,
            progress: autov_contracts::job::JobProgress::default(),
            cancel_requested: false,
            aggregate_version: 1,
            created_at_ms: 3_000 + index as i64,
            updated_at_ms: 3_000 + index as i64,
            terminal_reason: state
                .is_terminal()
                .then(|| format!("experience-state-{state:?}")),
        });
    }
    let record = |job_id: &autov_contracts::ids::JobId,
                  node: &str,
                  provider: &str,
                  cache_hit: bool,
                  cost_unknown: bool,
                  cache_undeclared: bool|
     -> Result<autov_contracts::job::ExecutionRecord, Box<dyn std::error::Error>> {
        Ok(autov_contracts::job::ExecutionRecord {
            job_id: job_id.clone(),
            plan_hash: plan.canonical_plan_hash.clone(),
            node_id: autov_contracts::ids::NodeId::new(node)?,
            attempt_no: 1,
            lease_epoch: 1,
            actual_provider: provider.to_owned(),
            actual_route: "local".to_owned(),
            actual_cache_hit: cache_hit,
            input_output_hashes: vec![ContentHash::from_bytes(node.as_bytes())],
            actual_duration_ms: Some(100),
            resource_use: None,
            billed_or_unknown_cost: if cost_unknown { -1 } else { 0 },
            cost_unknown,
            diagnostic_refs: Vec::new(),
            observed_dependencies: Vec::new(),
            cache_undeclared,
        })
    };
    let records = [
        record(
            &jobs[0].job_id,
            "exp-node-a1",
            "provider-a",
            true,
            true,
            false,
        )?,
        record(
            &jobs[0].job_id,
            "exp-node-b1",
            "provider-b",
            false,
            false,
            false,
        )?,
        record(
            &jobs[1].job_id,
            "exp-node-a2",
            "provider-a",
            false,
            false,
            true,
        )?,
    ];
    let output = |id: &str, satisfied: bool| {
        Ok::<_, Box<dyn std::error::Error>>(autov_contracts::delivery::RequiredOutput {
            node_id: autov_contracts::ids::NodeId::new(id)?,
            media_type: "video/mp4".to_owned(),
            artifact_kind: autov_contracts::content::ArtifactKind::RenderedVideo,
            satisfied,
            artifacts: Vec::new(),
        })
    };
    let accepted_id = autov_contracts::ids::AcceptanceId::new("experience-acceptance-accepted")?;
    let accepted_report = autov_contracts::delivery::AcceptanceReport {
        acceptance_id: accepted_id.clone(),
        job_id: jobs[0].job_id.clone(),
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        project_id: Some(project_id.clone()),
        revision_id: Some(head_revision.clone()),
        goal: Some(VideoGoalSpec::new("Experience accepted")),
        required_outputs: vec![output("experience-output-accepted", true)?],
        technical_status: autov_contracts::delivery::TechnicalStatus::Passed,
        policy_status: autov_contracts::delivery::PolicyStatus::NotRequired,
        review_status: autov_contracts::delivery::ReviewStatus::Accepted,
        delivery_status: autov_contracts::delivery::DeliveryStatus::Accepted,
        losses: Vec::new(),
        warnings: Vec::new(),
        evidence_refs: vec![ContentHash::from_bytes(b"experience-accepted-evidence")],
        review: Some(autov_contracts::delivery::ReviewRecord {
            review_id: autov_contracts::ids::ReviewId::new("experience-review-1")?,
            acceptance_id: accepted_id,
            decision: autov_contracts::delivery::ReviewDecision::Accept,
            actor: "reviewer".to_owned(),
            note: None,
            reviewed_at_ms: 2_500,
        }),
        created_at_ms: 2_000,
        updated_at_ms: 2_001,
    };
    let blocked_report = autov_contracts::delivery::AcceptanceReport {
        acceptance_id: autov_contracts::ids::AcceptanceId::new("experience-acceptance-blocked")?,
        job_id: jobs[1].job_id.clone(),
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        project_id: Some(project_id.clone()),
        revision_id: Some(head_revision),
        goal: Some(VideoGoalSpec::new("Experience blocked")),
        required_outputs: vec![output("experience-output-blocked", false)?],
        technical_status: autov_contracts::delivery::TechnicalStatus::Failed,
        policy_status: autov_contracts::delivery::PolicyStatus::Missing,
        review_status: autov_contracts::delivery::ReviewStatus::Pending,
        delivery_status: autov_contracts::delivery::DeliveryStatus::Blocked,
        losses: Vec::new(),
        warnings: Vec::new(),
        evidence_refs: vec![ContentHash::from_bytes(b"experience-blocked-evidence")],
        review: None,
        created_at_ms: 2_000,
        updated_at_ms: 2_001,
    };
    let entry =
        |id: &str,
         kind: autov_contracts::content::KnowledgeKind,
         scope: autov_contracts::content::KnowledgeScope,
         project: Option<ProjectId>,
         status: autov_contracts::content::KnowledgeStatus|
         -> Result<autov_contracts::content::KnowledgeEntry, Box<dyn std::error::Error>> {
            Ok(autov_contracts::content::KnowledgeEntry {
                knowledge_id: autov_contracts::ids::KnowledgeEntryId::new(id)?,
                kind,
                scope,
                project_id: project,
                source_ref: format!("source-{id}"),
                source_hash: ContentHash::from_bytes(id.as_bytes()),
                locator: "section-1".to_owned(),
                version: 1,
                status,
                trust_tier: if status == autov_contracts::content::KnowledgeStatus::Reviewed {
                    autov_contracts::content::KnowledgeTrustTier::T2
                } else {
                    autov_contracts::content::KnowledgeTrustTier::T0
                },
                applicability: autov_contracts::content::KnowledgeApplicability::default(),
                rights_ref: "internal-reviewed".to_owned(),
                review_ref: Some("review-1".to_owned()),
                title: format!("title-{id}"),
                body: format!("body-{id}"),
                tags: Vec::new(),
                keywords: Vec::new(),
                created_at_ms: 1_000,
                updated_at_ms: 1_000,
            })
        };
    let reviewed_playbook = entry(
        "experience_playbook_project",
        autov_contracts::content::KnowledgeKind::ToolPlaybook,
        autov_contracts::content::KnowledgeScope::Project,
        Some(project_id.clone()),
        autov_contracts::content::KnowledgeStatus::Reviewed,
    )?;
    let reviewed_case = entry(
        "experience_case_workspace",
        autov_contracts::content::KnowledgeKind::Experience,
        autov_contracts::content::KnowledgeScope::Workspace,
        None,
        autov_contracts::content::KnowledgeStatus::Reviewed,
    )?;
    let candidate_playbook = entry(
        "experience_candidate_project",
        autov_contracts::content::KnowledgeKind::ToolPlaybook,
        autov_contracts::content::KnowledgeScope::Project,
        Some(project_id.clone()),
        autov_contracts::content::KnowledgeStatus::Candidate,
    )?;
    let domain_fact = entry(
        "experience_domain_project",
        autov_contracts::content::KnowledgeKind::DomainFact,
        autov_contracts::content::KnowledgeScope::Project,
        Some(project_id.clone()),
        autov_contracts::content::KnowledgeStatus::Reviewed,
    )?;
    let other_project_case = entry(
        "experience_case_other_project",
        autov_contracts::content::KnowledgeKind::Experience,
        autov_contracts::content::KnowledgeScope::Project,
        Some(other_project_id),
        autov_contracts::content::KnowledgeStatus::Reviewed,
    )?;
    uow.transaction(&mut |repositories| {
        for job in &jobs {
            repositories.jobs().insert_job(job)?;
        }
        for record in &records {
            repositories
                .execution_records()
                .insert_execution_record(record, 4_000)?;
        }
        repositories
            .delivery()
            .insert_acceptance_report(&accepted_report)?;
        repositories
            .delivery()
            .insert_acceptance_report(&blocked_report)?;
        for entry in [
            &reviewed_playbook,
            &reviewed_case,
            &candidate_playbook,
            &domain_fact,
            &other_project_case,
        ] {
            repositories.content().insert_knowledge_entry(entry)?;
        }
        Ok(())
    })?;
    let settings_before = autov_core::settings::get_workspace_settings(&mut uow)?;
    let policy_epoch_before = autov_core::policy::current_policy_epoch(&mut uow, &workspace_id())?;
    let plan_hash_before = plan.canonical_plan_hash.clone();
    let statistics = autov_core::experience::derive_experience_statistics(
        &mut uow,
        &autov_contracts::experience::ExperienceStatisticsRequest {
            project_id: project_id.clone(),
        },
    )?;
    assert_eq!(statistics.project_id, project_id);
    assert_eq!(statistics.total_jobs, 4);
    assert_eq!(statistics.succeeded_jobs, 1);
    assert_eq!(statistics.failed_jobs, 1);
    assert_eq!(statistics.cancelled_jobs, 1);
    assert_eq!(statistics.other_jobs, 1);
    assert_eq!(statistics.job_ids.len(), 4);
    assert_eq!(statistics.execution_records, 3);
    assert_eq!(statistics.providers.len(), 2);
    let provider_a = statistics
        .providers
        .iter()
        .find(|provider| provider.provider_id == "provider-a")
        .expect("provider-a stats");
    assert_eq!(provider_a.execution_records, 2);
    assert_eq!(provider_a.cache_hits, 1);
    assert_eq!(provider_a.cost_unknown_records, 1);
    assert_eq!(provider_a.cache_undeclared_records, 1);
    let provider_b = statistics
        .providers
        .iter()
        .find(|provider| provider.provider_id == "provider-b")
        .expect("provider-b stats");
    assert_eq!(provider_b.execution_records, 1);
    assert_eq!(provider_b.cache_hits, 0);
    assert_eq!(statistics.acceptance_reports, 2);
    assert_eq!(statistics.accepted_reports, 1);
    assert_eq!(statistics.ready_for_review_reports, 0);
    assert_eq!(statistics.blocked_reports, 1);
    assert_eq!(
        autov_core::settings::get_workspace_settings(&mut uow)?,
        settings_before,
        "experience statistics must not write user preferences or settings"
    );
    assert_eq!(
        autov_core::policy::current_policy_epoch(&mut uow, &workspace_id())?,
        policy_epoch_before,
        "experience statistics must not advance or modify policy"
    );
    assert_eq!(
        autov_core::plan::get_plan(&mut uow, &plan.plan_id)?
            .ok_or("plan missing")?
            .canonical_plan_hash,
        plan_hash_before,
        "experience statistics must not change routing or plans"
    );
    assert_eq!(statistics.reviewed_experience.len(), 2);
    let reviewed_ids: Vec<&str> = statistics
        .reviewed_experience
        .iter()
        .map(|entry| entry.knowledge_id.as_str())
        .collect();
    assert!(reviewed_ids.contains(&"experience_playbook_project"));
    assert!(reviewed_ids.contains(&"experience_case_workspace"));
    assert!(!reviewed_ids.contains(&"experience_candidate_project"));
    assert!(!reviewed_ids.contains(&"experience_domain_project"));
    assert!(!reviewed_ids.contains(&"experience_case_other_project"));
    let missing = autov_core::experience::derive_experience_statistics(
        &mut uow,
        &autov_contracts::experience::ExperienceStatisticsRequest {
            project_id: ProjectId::new("experience-missing-project")?,
        },
    )
    .expect_err("missing project must not fabricate experience statistics");
    assert_eq!(missing.code, ErrorCode::NotFound);
    Ok(())
}

#[test]
fn resume_agent_run_after_reload_rechecks_revision_and_authorized_jobs(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("agent-run-resume-reload")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = ProjectId::new("resume-reload-project")?;
    create_scene_project(&mut uow, &project_id)?;
    let project = get_project(&mut uow, &project_id)?.ok_or("project missing")?;
    let limits = autov_contracts::agent_run::AgentRunLimits {
        max_steps: 10,
        max_elapsed_ms: 10_000,
        max_cost_units: 1_000,
        max_consecutive_failures: 2,
    };
    let mut run = autov_contracts::agent_run::AgentRunRecord::new(
        "run-resume-current".to_owned(),
        project_id.clone(),
        project.head_revision_id.clone(),
        autov_contracts::agent_run::AgentRunMode::Assisted,
        limits.clone(),
        Vec::new(),
        1_000,
    )?;
    autov_core::agent_run::create_agent_run(&mut uow, &run)?;
    run.interrupt(1_100)?;
    autov_core::agent_run::update_agent_run(&mut uow, &run)?;
    let resumed = autov_core::agent_run::resume_agent_run_after_reload(
        &mut uow,
        "run-resume-current",
        1_200,
    )?;
    assert_eq!(
        resumed.status,
        autov_contracts::agent_run::AgentRunStatus::Running
    );
    let mut stale = autov_contracts::agent_run::AgentRunRecord::new(
        "run-resume-stale".to_owned(),
        project_id.clone(),
        autov_contracts::ids::RevisionId::new("resume-stale-revision")?,
        autov_contracts::agent_run::AgentRunMode::Assisted,
        limits.clone(),
        Vec::new(),
        1_000,
    )?;
    autov_core::agent_run::create_agent_run(&mut uow, &stale)?;
    stale.interrupt(1_100)?;
    autov_core::agent_run::update_agent_run(&mut uow, &stale)?;
    let error =
        autov_core::agent_run::resume_agent_run_after_reload(&mut uow, "run-resume-stale", 1_200)
            .expect_err("stale revision cannot resume");
    assert_eq!(error.code, ErrorCode::RevisionConflict);
    assert_eq!(error.stage.as_deref(), Some("agent_run.reload"));
    assert!(error
        .suggestion
        .as_deref()
        .is_some_and(|suggestion| suggestion.contains("reload the current revision")));
    let mut missing_job = autov_contracts::agent_run::AgentRunRecord::new(
        "run-resume-missing-job".to_owned(),
        project_id,
        project.head_revision_id,
        autov_contracts::agent_run::AgentRunMode::Assisted,
        limits,
        vec![autov_contracts::ids::JobId::new(
            "resume-missing-authorized-job",
        )?],
        1_000,
    )?;
    autov_core::agent_run::create_agent_run(&mut uow, &missing_job)?;
    missing_job.interrupt(1_100)?;
    autov_core::agent_run::update_agent_run(&mut uow, &missing_job)?;
    let error = autov_core::agent_run::resume_agent_run_after_reload(
        &mut uow,
        "run-resume-missing-job",
        1_200,
    )
    .expect_err("missing authorized job cannot resume");
    assert_eq!(error.code, ErrorCode::NotFound);
    assert_eq!(error.stage.as_deref(), Some("agent_run.reload"));
    assert!(error
        .suggestion
        .as_deref()
        .is_some_and(|suggestion| suggestion.contains("authorization and job state")));
    Ok(())
}

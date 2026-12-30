mod common;

use autov_contracts::capability::SourceFetchPurpose;
use autov_contracts::capability::{CapabilityId, FileSource, MediaProbeRequest, ProviderBuild};
use autov_contracts::component_pack::{
    ComponentDefinition, ComponentPackLicense, ComponentPackManifest, RegisteredComponentPack,
    COMPONENT_PACK_SCHEMA_VERSION,
};
use autov_contracts::component_template::{
    ComponentLayerContent, ComponentLayerTemplate, ComponentRectTemplate, ComponentTemplate,
    TemplateNumber,
};
use autov_contracts::composition::{Canvas, Color, Composition, COMPOSITION_SCHEMA_VERSION};
use autov_contracts::content::{
    Artifact, ArtifactKind, ArtifactRef, Asset, AssetKind, AssetRelation, AssetRelationKind,
    AssetUsage, ContentHash, ImportSession, ImportSessionState, ImportSourceKind, Representation,
    RepresentationKind, RightsRecord,
};
use autov_contracts::editability::{ComponentEditability, EditabilityLevel};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{
    ArtifactId, AssetId, GrantId, ImportSessionId, JobId, LeaseId, NodeId, PackId, PlanId,
    ProjectId, RevisionId, WorkspaceId,
};
use autov_contracts::job::{
    AttemptState, Job, JobKind, JobNodeAttempt, JobProgress, JobState, Lease,
};
use autov_contracts::plan::{
    GraphNode, MediaGraph, NodeBinding, NodeParameters, OperationKind, OperationSpec,
    OutputContract, PlanBody, PlanContract, PlanEnvelope, PlanPurpose, PlanScope, ResourceLimits,
    PLAN_SCHEMA_VERSION,
};
use autov_contracts::policy::{
    ApprovalGrant, AuthorizationAction, BudgetEntry, BudgetState, GrantIssuer,
};
use autov_contracts::ports::{StoredIdempotency, UnitOfWork};
use autov_contracts::project::{Project, ProjectState, Revision, VideoGoalSpec};
use autov_infra::sqlite::SqliteUnitOfWork;
use autov_infra::SCHEMA_VERSION;
use common::TempDir;
use rusqlite::Connection;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const NOW: i64 = 1_000;

fn hash(bytes: &[u8]) -> ContentHash {
    ContentHash::from_bytes(bytes)
}

fn database_error(context: &str, error: rusqlite::Error) -> CoreError {
    CoreError::new(ErrorCode::Database, format!("{context}: {error}"))
}

fn open_raw(path: &Path) -> CoreResult<Connection> {
    Connection::open(path).map_err(|error| database_error("open raw test connection", error))
}

fn composition() -> CoreResult<Composition> {
    let canvas = Canvas::new(640, 360, Color::default())?;
    Composition::empty(canvas)
}

fn sample_project() -> Project {
    Project {
        project_id: ProjectId::new("project-1").expect("valid test project id"),
        workspace_id: WorkspaceId::new("default").expect("valid test workspace id"),
        name: "Test project".to_owned(),
        goal: VideoGoalSpec::new("Test goal"),
        head_revision_id: RevisionId::new("rev-1").expect("valid test revision id"),
        head_revision_number: 1,
        aggregate_version: 1,
        state: ProjectState::Active,
        metadata_version: 1,
        recycled_from_state: None,
        created_at_ms: NOW,
        updated_at_ms: NOW,
    }
}

fn sample_revision(
    revision_id: &str,
    revision_number: u64,
    parent_revision_id: Option<&str>,
) -> CoreResult<Revision> {
    Ok(Revision {
        revision_id: RevisionId::new(revision_id)?,
        project_id: ProjectId::new("project-1")?,
        revision_number,
        parent_revision_id: match parent_revision_id {
            Some(parent) => Some(RevisionId::new(parent)?),
            None => None,
        },
        composition: composition()?,
        adopted_artifacts: Vec::new(),
        command_digest: None,
        idempotency_key: None,
        pack_document_pins: Vec::new(),
        created_at_ms: NOW + i64::try_from(revision_number).unwrap_or(0) * 10,
        actor: "tester".to_owned(),
    })
}

fn sample_component_pack() -> CoreResult<RegisteredComponentPack> {
    RegisteredComponentPack::new(
        ComponentPackManifest {
            schema_version: COMPONENT_PACK_SCHEMA_VERSION,
            pack_id: PackId::new("pack-card")?,
            version: "1.0.0".to_owned(),
            license: ComponentPackLicense {
                identifier: "Apache-2.0".to_owned(),
                notice: None,
            },
            allowed_features: BTreeSet::from(["2d".to_owned()]),
            components: vec![ComponentDefinition {
                component_id: "card".to_owned(),
                stable_subobjects: vec!["background".to_owned()],
                semantics: Vec::new(),
                slots: Vec::new(),
                template: ComponentTemplate {
                    layers: vec![ComponentLayerTemplate {
                        subobject_id: "background".to_owned(),
                        parent: None,
                        transform: Default::default(),
                        opacity: TemplateNumber::Literal { value: 1.0 },
                        content: ComponentLayerContent::Rect(ComponentRectTemplate {
                            width: TemplateNumber::Literal { value: 100.0 },
                            height: TemplateNumber::Literal { value: 50.0 },
                            color: Color::opaque(10, 20, 30),
                            corner_radius: 0.0,
                        }),
                    }],
                    animations: Vec::new(),
                    dataset: None,
                },
                illustration: None,
                styles: Vec::new(),
                animation_intents: Vec::new(),
                required_features: BTreeSet::from(["2d".to_owned()]),
                editability: Some(ComponentEditability {
                    levels: BTreeSet::from([EditabilityLevel::E2]),
                    operations: BTreeSet::new(),
                }),
            }],
        },
        "review:pack-card@1.0.0",
        NOW,
    )
}

fn sample_idempotency(key: &str, revision_id: &str) -> CoreResult<StoredIdempotency> {
    Ok(StoredIdempotency {
        project_id: ProjectId::new("project-1")?,
        actor: "tester".to_owned(),
        idempotency_key: key.to_owned(),
        request_digest: hash(format!("request:{key}").as_bytes()),
        revision_id: RevisionId::new(revision_id)?,
        created_at_ms: NOW,
    })
}

fn sample_plan(plan_id: &str) -> CoreResult<PlanEnvelope> {
    let output_contract = OutputContract {
        media_type: "application/json".to_owned(),
        artifact_kind: ArtifactKind::MediaProbe,
        width: None,
        height: None,
        fps: None,
        frame_count: None,
    };
    let node_id = NodeId::new("probe-node")?;
    let provider_id = "test.media.probe".to_owned();
    let provider_version = "0.1.0".to_owned();
    let graph = MediaGraph {
        nodes: vec![GraphNode {
            node_id: node_id.clone(),
            capability: CapabilityId::MediaProbe,
            parameters: NodeParameters::MediaProbe {
                request: MediaProbeRequest {
                    source: FileSource {
                        path: "input/placeholder.bin".to_owned(),
                        content_hash: hash(b"input bytes"),
                        byte_len: 11,
                    },
                },
            },
            output_contract: output_contract.clone(),
        }],
        edges: Vec::new(),
    };
    let mut node_bindings = BTreeMap::new();
    node_bindings.insert(
        node_id,
        NodeBinding {
            capability: CapabilityId::MediaProbe,
            provider_id: provider_id.clone(),
            provider_version: provider_version.clone(),
        },
    );
    let mut provider_builds = BTreeMap::new();
    provider_builds.insert(
        provider_id.clone(),
        ProviderBuild {
            provider_id,
            version: provider_version,
            build_hash: hash(b"provider build"),
        },
    );
    let contract = PlanContract {
        schema_version: PLAN_SCHEMA_VERSION,
        scope: PlanScope::Workspace {
            workspace_id: WorkspaceId::new("default")?,
        },
        purpose: PlanPurpose::Probe,
        body: PlanBody::Operation(OperationSpec {
            operation_kind: OperationKind::Probe,
            input_refs: Vec::new(),
            output_contract,
        }),
        compiler_version: "compiler-test".to_owned(),
        rule_version: "rules-test".to_owned(),
        graph,
        node_bindings,
        fallback_allowlist: Vec::new(),
        input_asset_hashes: BTreeMap::new(),
        provider_builds,
        adapter_hashes: BTreeMap::new(),
        relevant_capability_snapshot_hash: hash(b"capability snapshot"),
        effects: BTreeSet::new(),
        approved_data_destinations: BTreeSet::new(),
        cost_upper_bound: 0,
        resource_limits: ResourceLimits::default(),
        expiry_ms: None,
    };
    PlanEnvelope::new(PlanId::new(plan_id)?, contract)
}

fn sample_job(plan: &PlanEnvelope) -> CoreResult<Job> {
    Ok(Job {
        job_id: JobId::new("job-1")?,
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        kind: JobKind::Operation,
        state: JobState::Queued,
        progress: JobProgress {
            completed_nodes: 0,
            total_nodes: 1,
            phase: None,
            indeterminate: true,
        },
        cancel_requested: false,
        aggregate_version: 1,
        created_at_ms: NOW,
        updated_at_ms: NOW,
        terminal_reason: None,
    })
}

fn sample_attempt(
    attempt_no: u32,
    lease_epoch: u64,
    lease_id: Option<&str>,
    state: AttemptState,
) -> CoreResult<JobNodeAttempt> {
    let lease_ref = match lease_id {
        Some(id) => Some(LeaseId::new(id)?),
        None => None,
    };
    Ok(JobNodeAttempt {
        job_id: JobId::new("job-1")?,
        plan_node_id: NodeId::new("probe-node")?,
        attempt_no,
        state,
        lease_epoch,
        lease_ref,
        checkpoint_ref: None,
        result_refs: Vec::new(),
        error: None,
        started_at_ms: None,
        ended_at_ms: None,
    })
}

fn sample_lease(
    lease_id: &str,
    attempt_no: u32,
    lease_epoch: u64,
    expires_at_ms: i64,
) -> CoreResult<Lease> {
    Ok(Lease {
        lease_id: LeaseId::new(lease_id)?,
        job_id: JobId::new("job-1")?,
        plan_node_id: NodeId::new("probe-node")?,
        attempt_no,
        lease_epoch,
        expires_at_ms,
    })
}

fn sample_grant() -> CoreResult<ApprovalGrant> {
    Ok(ApprovalGrant {
        grant_id: GrantId::new("grant-1")?,
        workspace_id: WorkspaceId::new("default")?,
        project_id: Some(ProjectId::new("project-1")?),
        actor: "tester".to_owned(),
        action: AuthorizationAction::LocalCompute,
        issuer: GrantIssuer::TrustedLocalUser,
        plan_id: None,
        plan_hash: None,
        agent_run_id: None,
        data_classes: BTreeSet::new(),
        destinations: BTreeSet::new(),
        cost_upper_bound: 0,
        resource_limits: None,
        issued_at_ms: NOW,
        expires_at_ms: None,
        policy_epoch: 1,
        remaining_uses: 1,
        revoked: false,
        revoked_at_ms: None,
    })
}

fn sample_budget_entry() -> CoreResult<BudgetEntry> {
    Ok(BudgetEntry {
        entry_id: "budget-1".to_owned(),
        grant_id: GrantId::new("grant-1")?,
        plan_hash: hash(b"plan hash"),
        amount: 10,
        state: BudgetState::Reserved,
        created_at_ms: NOW,
    })
}

fn sample_asset() -> CoreResult<Asset> {
    Ok(Asset {
        asset_id: AssetId::new("asset-1")?,
        content_hash: hash(b"asset bytes"),
        media_type: "image/png".to_owned(),
        byte_len: 11,
        original_name: Some("image.png".to_owned()),
        rights: RightsRecord::default(),
        created_at_ms: NOW,
        kind: autov_contracts::content::AssetKind::SourceAsset,
    })
}

fn sample_artifact() -> CoreResult<Artifact> {
    Ok(Artifact {
        artifact_id: ArtifactId::new("artifact-1")?,
        content_hash: hash(b"artifact bytes"),
        media_type: "application/json".to_owned(),
        byte_len: 14,
        kind: ArtifactKind::MediaProbe,
        created_at_ms: NOW,
    })
}

fn insert_project_and_initial_revision(
    unit_of_work: &mut SqliteUnitOfWork,
    project: &Project,
    initial: &Revision,
) -> CoreResult<()> {
    unit_of_work.transaction(&mut |repositories| {
        repositories.projects().insert_project(project)?;
        repositories.revisions().insert_revision(initial)?;
        Ok(())
    })
}

#[test]
fn open_migrates_and_is_idempotent() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-migrate");
    let database_path = temp.path().join("workspace.sqlite");

    let unit_of_work = SqliteUnitOfWork::open(&database_path)?;
    assert_eq!(unit_of_work.schema_version()?, SCHEMA_VERSION);
    drop(unit_of_work);

    let unit_of_work = SqliteUnitOfWork::open(&database_path)?;
    assert_eq!(unit_of_work.schema_version()?, SCHEMA_VERSION);
    drop(unit_of_work);

    let connection = open_raw(&database_path)?;
    let max_version: i64 = connection
        .query_row("SELECT MAX(version) FROM schema_migrations", [], |row| {
            row.get(0)
        })
        .map_err(|error| database_error("read schema version", error))?;
    let migration_count: i64 = connection
        .query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| {
            row.get(0)
        })
        .map_err(|error| database_error("count migrations", error))?;
    assert_eq!(max_version, i64::from(SCHEMA_VERSION));
    assert_eq!(migration_count, 1);
    Ok(())
}

#[test]
fn future_schema_version_is_rejected() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-future");
    let database_path = temp.path().join("workspace.sqlite");
    drop(SqliteUnitOfWork::open(&database_path)?);

    let connection = open_raw(&database_path)?;
    connection
        .execute(
            "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
            rusqlite::params![i64::from(SCHEMA_VERSION) + 1, NOW],
        )
        .map_err(|error| database_error("insert future schema version", error))?;
    drop(connection);

    let error = match SqliteUnitOfWork::open(&database_path) {
        Ok(_) => {
            return Err(CoreError::new(
                ErrorCode::Internal,
                "a future schema version must not be opened",
            ));
        }
        Err(error) => error,
    };
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
    Ok(())
}

#[test]
fn legacy_schema_version_requires_offline_migration() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-legacy-schema");
    let database_path = temp.path().join("workspace.sqlite");
    {
        let connection = open_raw(&database_path)?;
        connection
            .execute_batch(
                "CREATE TABLE schema_migrations (
                    version INTEGER PRIMARY KEY NOT NULL CHECK (version > 0),
                    applied_at_ms INTEGER NOT NULL
                );
                INSERT INTO schema_migrations (version, applied_at_ms) VALUES (14, 1);",
            )
            .map_err(|error| database_error("create legacy schema version", error))?;
    }
    let error = match SqliteUnitOfWork::open(&database_path) {
        Ok(_) => {
            return Err(CoreError::new(
                ErrorCode::Internal,
                "a legacy schema version must not be opened without offline migration",
            ));
        }
        Err(error) => error,
    };
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
    Ok(())
}

#[test]
fn in_memory_database_round_trips() -> CoreResult<()> {
    let project = sample_project();
    let initial = sample_revision("rev-1", 1, None)?;
    let mut unit_of_work = SqliteUnitOfWork::open_in_memory()?;
    assert_eq!(unit_of_work.schema_version()?, SCHEMA_VERSION);
    insert_project_and_initial_revision(&mut unit_of_work, &project, &initial)?;
    unit_of_work.transaction(&mut |repositories| {
        assert_eq!(
            repositories.projects().get_project(&project.project_id)?,
            Some(project.clone())
        );
        assert_eq!(
            repositories
                .revisions()
                .get_revision(&initial.revision_id)?,
            Some(initial.clone())
        );
        Ok(())
    })?;
    Ok(())
}

#[test]
fn committed_transaction_is_visible_after_reopen() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-commit");
    let database_path = temp.path().join("workspace.sqlite");
    let project = sample_project();
    let initial = sample_revision("rev-1", 1, None)?;
    let idempotency = sample_idempotency("key-1", "rev-1")?;

    {
        let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;
        unit_of_work.transaction(&mut |repositories| {
            repositories.projects().insert_project(&project)?;
            repositories.revisions().insert_revision(&initial)?;
            repositories.idempotency().insert(&idempotency)?;
            Ok(())
        })?;
    }

    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;
    unit_of_work.transaction(&mut |repositories| {
        assert_eq!(
            repositories.projects().get_project(&project.project_id)?,
            Some(project.clone())
        );
        assert_eq!(
            repositories
                .projects()
                .list_projects(&project.workspace_id)?,
            vec![project.clone()]
        );
        assert_eq!(
            repositories
                .revisions()
                .get_revision(&initial.revision_id)?,
            Some(initial.clone())
        );
        assert_eq!(
            repositories.idempotency().get(
                &idempotency.project_id,
                &idempotency.actor,
                &idempotency.idempotency_key,
            )?,
            Some(idempotency.clone())
        );
        Ok(())
    })?;
    Ok(())
}

#[test]
fn failed_second_repository_write_rolls_back_transaction() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-second-repo-failure");
    let database_path = temp.path().join("workspace.sqlite");
    let project = sample_project();
    let initial = sample_revision("rev-1", 1, None)?;
    let second = sample_revision("rev-2", 2, Some("rev-1"))?;
    let second_record = sample_idempotency("key-2", "rev-2")?;
    let initial_head = initial.revision_id.clone();
    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;
    insert_project_and_initial_revision(&mut unit_of_work, &project, &initial)?;

    let connection = open_raw(&database_path)?;
    connection
        .execute_batch(
            "CREATE TRIGGER fail_idempotency_insert
             BEFORE INSERT ON project_idempotency
             BEGIN
                 SELECT RAISE(ABORT, 'injected idempotency failure');
             END;",
        )
        .map_err(|error| database_error("install failure trigger", error))?;
    drop(connection);

    let outcome = unit_of_work.transaction(&mut |repositories| {
        repositories.revisions().insert_revision(&second)?;
        let head_updated = repositories.projects().update_head_cas(
            &project.project_id,
            &initial_head,
            1,
            &second.revision_id,
            2,
            NOW + 50,
        )?;
        assert!(
            head_updated,
            "the first repository write must succeed before the injected failure"
        );
        repositories.idempotency().insert(&second_record)?;
        Ok(())
    });
    let error = match outcome {
        Ok(()) => {
            return Err(CoreError::new(
                ErrorCode::Internal,
                "the injected second repository failure must surface",
            ));
        }
        Err(error) => error,
    };
    assert_eq!(error.code, ErrorCode::Database);

    unit_of_work.transaction(&mut |repositories| {
        let stored_project = repositories
            .projects()
            .get_project(&project.project_id)?
            .ok_or_else(|| CoreError::new(ErrorCode::NotFound, "project missing"))?;
        assert_eq!(stored_project.head_revision_id, initial.revision_id);
        assert_eq!(stored_project.head_revision_number, 1);
        assert_eq!(stored_project.aggregate_version, 1);
        assert_eq!(stored_project.updated_at_ms, project.updated_at_ms);
        assert_eq!(
            repositories.revisions().get_revision(&second.revision_id)?,
            None
        );
        assert_eq!(
            repositories.idempotency().get(
                &second_record.project_id,
                &second_record.actor,
                &second_record.idempotency_key,
            )?,
            None
        );
        Ok(())
    })?;

    let connection = open_raw(&database_path)?;
    connection
        .execute_batch("DROP TRIGGER fail_idempotency_insert;")
        .map_err(|error| database_error("drop failure trigger", error))?;
    drop(connection);

    unit_of_work.transaction(&mut |repositories| {
        repositories.revisions().insert_revision(&second)?;
        let head_updated = repositories.projects().update_head_cas(
            &project.project_id,
            &initial_head,
            1,
            &second.revision_id,
            2,
            NOW + 60,
        )?;
        assert!(head_updated);
        repositories.idempotency().insert(&second_record)?;
        Ok(())
    })?;
    unit_of_work.transaction(&mut |repositories| {
        let stored_project = repositories
            .projects()
            .get_project(&project.project_id)?
            .ok_or_else(|| CoreError::new(ErrorCode::NotFound, "project missing"))?;
        assert_eq!(stored_project.head_revision_id, second.revision_id);
        assert_eq!(stored_project.head_revision_number, 2);
        assert_eq!(stored_project.aggregate_version, 2);
        assert_eq!(
            repositories.revisions().get_revision(&second.revision_id)?,
            Some(second.clone())
        );
        Ok(())
    })?;
    Ok(())
}

#[test]
fn returned_error_rolls_back_transaction() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-error-rollback");
    let database_path = temp.path().join("workspace.sqlite");
    let project = sample_project();
    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;

    let outcome = unit_of_work.transaction(&mut |repositories| {
        repositories.projects().insert_project(&project)?;
        Err(CoreError::validation(
            "stop after the first repository write",
        ))
    });
    let error = match outcome {
        Ok(()) => {
            return Err(CoreError::new(
                ErrorCode::Internal,
                "returning an error must fail the transaction",
            ));
        }
        Err(error) => error,
    };
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    unit_of_work.transaction(&mut |repositories| {
        assert_eq!(
            repositories.projects().get_project(&project.project_id)?,
            None
        );
        assert!(repositories
            .projects()
            .list_projects(&project.workspace_id)?
            .is_empty());
        Ok(())
    })?;
    Ok(())
}

#[test]
fn head_cas_requires_matching_head_and_version() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-head-cas");
    let database_path = temp.path().join("workspace.sqlite");
    let project = sample_project();
    let initial = sample_revision("rev-1", 1, None)?;
    let second = sample_revision("rev-2", 2, Some("rev-1"))?;
    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;

    unit_of_work.transaction(&mut |repositories| {
        repositories.projects().insert_project(&project)?;
        repositories.revisions().insert_revision(&initial)?;
        repositories.revisions().insert_revision(&second)?;
        Ok(())
    })?;

    unit_of_work.transaction(&mut |repositories| {
        let wrong_version = repositories.projects().update_head_cas(
            &project.project_id,
            &initial.revision_id,
            2,
            &second.revision_id,
            2,
            NOW + 100,
        )?;
        assert!(!wrong_version);
        let wrong_head = repositories.projects().update_head_cas(
            &project.project_id,
            &second.revision_id,
            1,
            &second.revision_id,
            2,
            NOW + 100,
        )?;
        assert!(!wrong_head);
        let updated = repositories.projects().update_head_cas(
            &project.project_id,
            &initial.revision_id,
            1,
            &second.revision_id,
            2,
            NOW + 100,
        )?;
        assert!(updated);
        let stale = repositories.projects().update_head_cas(
            &project.project_id,
            &initial.revision_id,
            1,
            &second.revision_id,
            2,
            NOW + 200,
        )?;
        assert!(!stale);
        let stored = repositories
            .projects()
            .get_project(&project.project_id)?
            .ok_or_else(|| CoreError::new(ErrorCode::NotFound, "project missing"))?;
        assert_eq!(stored.head_revision_id, second.revision_id);
        assert_eq!(stored.head_revision_number, 2);
        assert_eq!(stored.aggregate_version, 2);
        assert_eq!(stored.updated_at_ms, NOW + 100);
        Ok(())
    })?;
    Ok(())
}

#[test]
fn idempotency_round_trip_and_duplicate_rejected() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-idempotency");
    let database_path = temp.path().join("workspace.sqlite");
    let project = sample_project();
    let revision = sample_revision("rev-1", 1, None)?;
    let record = sample_idempotency("key-1", "rev-1")?;
    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;
    insert_project_and_initial_revision(&mut unit_of_work, &project, &revision)?;

    unit_of_work.transaction(&mut |repositories| repositories.idempotency().insert(&record))?;
    unit_of_work.transaction(&mut |repositories| {
        assert_eq!(
            repositories.idempotency().get(
                &record.project_id,
                &record.actor,
                &record.idempotency_key,
            )?,
            Some(record.clone())
        );
        assert_eq!(
            repositories.idempotency().get(
                &record.project_id,
                "another-actor",
                &record.idempotency_key
            )?,
            None
        );
        Ok(())
    })?;

    let outcome =
        unit_of_work.transaction(&mut |repositories| repositories.idempotency().insert(&record));
    let error = match outcome {
        Ok(()) => {
            return Err(CoreError::new(
                ErrorCode::Internal,
                "duplicate idempotency record must be rejected",
            ));
        }
        Err(error) => error,
    };
    assert_eq!(error.code, ErrorCode::AlreadyExists);
    Ok(())
}

#[test]
fn content_assets_and_artifacts_round_trip() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-content");
    let database_path = temp.path().join("workspace.sqlite");
    let asset = sample_asset()?;
    let artifact = sample_artifact()?;
    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;

    unit_of_work.transaction(&mut |repositories| {
        repositories.content().insert_asset(&asset)?;
        repositories.content().insert_artifact(&artifact)?;
        Ok(())
    })?;
    unit_of_work.transaction(&mut |repositories| {
        assert_eq!(
            repositories.content().get_asset(&asset.asset_id)?,
            Some(asset.clone())
        );
        assert_eq!(
            repositories.content().get_artifact(&artifact.artifact_id)?,
            Some(artifact.clone())
        );
        assert_eq!(
            repositories
                .content()
                .get_asset(&AssetId::new("missing-asset")?)?,
            None
        );
        assert_eq!(
            repositories
                .content()
                .get_artifact(&ArtifactId::new("missing-artifact")?)?,
            None
        );
        Ok(())
    })?;
    Ok(())
}

#[test]
fn content_hub_representations_usage_and_lineage_round_trip() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-content-hub");
    let database_path = temp.path().join("workspace.sqlite");
    let source_asset = sample_asset()?;
    let mut media_asset = sample_asset()?;
    media_asset.asset_id = AssetId::new("asset-2")?;
    media_asset.kind = AssetKind::MediaAsset;
    let representation = Representation {
        representation_id: "asset-2-proxy".to_owned(),
        asset_id: media_asset.asset_id.clone(),
        artifact_id: None,
        content_hash: hash(b"proxy bytes"),
        purpose: "proxy".to_owned(),
        media_type: "image/png".to_owned(),
        created_at_ms: NOW,
        representation_kind: RepresentationKind::Proxy,
    };
    let usage = AssetUsage {
        usage_id: "usage-1".to_owned(),
        asset_id: media_asset.asset_id.clone(),
        content_hash: media_asset.content_hash.clone(),
        representation_id: Some(representation.representation_id.clone()),
        purpose: "preview".to_owned(),
        project_id: None,
        revision_id: None,
        created_at_ms: NOW,
    };
    let relation = AssetRelation {
        relation_id: "relation-1".to_owned(),
        from_asset_id: source_asset.asset_id.clone(),
        from_content_hash: source_asset.content_hash.clone(),
        to_asset_id: media_asset.asset_id.clone(),
        to_content_hash: media_asset.content_hash.clone(),
        relation_kind: AssetRelationKind::ProxyOf,
        project_id: None,
        revision_id: None,
        created_at_ms: NOW,
    };
    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;
    unit_of_work.transaction(&mut |repositories| {
        repositories.content().insert_asset(&source_asset)?;
        repositories.content().insert_asset(&media_asset)?;
        repositories
            .content()
            .insert_representation(&representation)?;
        repositories.content().insert_asset_usage(&usage)?;
        repositories.content().insert_asset_relation(&relation)?;
        Ok(())
    })?;
    unit_of_work.transaction(&mut |repositories| {
        let assets = repositories.content().list_assets()?;
        assert_eq!(assets, vec![source_asset.clone(), media_asset.clone()]);
        assert_eq!(
            repositories
                .content()
                .list_representations(&media_asset.asset_id)?,
            vec![representation.clone()]
        );
        assert_eq!(
            repositories
                .content()
                .list_asset_usages(&media_asset.asset_id)?,
            vec![usage.clone()]
        );
        assert_eq!(
            repositories
                .content()
                .list_asset_relations(&source_asset.asset_id)?,
            vec![relation.clone()]
        );
        assert_eq!(
            repositories
                .content()
                .list_asset_relations(&media_asset.asset_id)?,
            vec![relation.clone()]
        );
        Ok(())
    })?;
    assert!(!RepresentationKind::Proxy.production_input_allowed());
    assert!(!RepresentationKind::Thumbnail.production_input_allowed());
    assert!(RepresentationKind::Original.production_input_allowed());
    assert!(RepresentationKind::Mezzanine.production_input_allowed());
    Ok(())
}

#[test]
fn import_sessions_round_trip_and_choose_latest_attempt() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-import-sessions");
    let database_path = temp.path().join("workspace.sqlite");
    let plan = sample_plan("plan-1")?;
    let job = sample_job(&plan)?;
    let first = ImportSession {
        import_id: ImportSessionId::new("session-1")?,
        job_id: job.job_id.clone(),
        plan_id: plan.plan_id.clone(),
        source_kind: ImportSourceKind::LocalFile,
        source_name: "first.png".to_owned(),
        purpose: SourceFetchPurpose::ImportForEditing,
        state: ImportSessionState::Running,
        asset_id: None,
        content_hash: None,
        media_type: None,
        byte_len: None,
        error: None,
        created_at_ms: 10,
        closed_at_ms: None,
    };
    let mut second = first.clone();
    second.import_id = ImportSessionId::new("session-2")?;
    second.source_name = "second.png".to_owned();
    second.created_at_ms = 20;
    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;
    unit_of_work.transaction(&mut |repositories| {
        repositories.plans().insert_plan(&plan)?;
        repositories.jobs().insert_job(&job)?;
        repositories.content().insert_import_session(&first)?;
        repositories.content().insert_import_session(&second)?;
        Ok(())
    })?;
    unit_of_work.transaction(&mut |repositories| {
        assert_eq!(
            repositories
                .content()
                .get_import_session(&first.import_id)?,
            Some(first.clone())
        );
        assert_eq!(
            repositories
                .content()
                .get_latest_import_session_for_job(&job.job_id)?,
            Some(second.clone())
        );
        Ok(())
    })?;
    second.state = ImportSessionState::Failed;
    second.error = Some("corrupt source".to_owned());
    second.closed_at_ms = Some(30);
    unit_of_work.transaction(&mut |repositories| {
        repositories.content().update_import_session(&second)?;
        assert_eq!(
            repositories
                .content()
                .get_import_session(&second.import_id)?,
            Some(second.clone())
        );
        Ok(())
    })?;
    Ok(())
}

#[test]
fn plan_and_job_round_trip_with_job_cas() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-plan-job");
    let database_path = temp.path().join("workspace.sqlite");
    let plan = sample_plan("plan-1")?;
    let mut job = sample_job(&plan)?;
    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;

    unit_of_work.transaction(&mut |repositories| {
        repositories.plans().insert_plan(&plan)?;
        repositories.jobs().insert_job(&job)?;
        Ok(())
    })?;
    unit_of_work.transaction(&mut |repositories| {
        assert_eq!(
            repositories.plans().get_plan(&plan.plan_id)?,
            Some(plan.clone())
        );
        assert_eq!(repositories.jobs().get_job(&job.job_id)?, Some(job.clone()));
        Ok(())
    })?;

    let previous = job.transition(JobState::Running)?;
    assert_eq!(previous, JobState::Queued);
    assert_eq!(job.aggregate_version, 2);
    job.updated_at_ms = NOW + 20;
    unit_of_work.transaction(&mut |repositories| {
        assert!(repositories.jobs().update_job_cas(&job, 1)?);
        assert!(!repositories.jobs().update_job_cas(&job, 1)?);
        let stored = repositories
            .jobs()
            .get_job(&job.job_id)?
            .ok_or_else(|| CoreError::new(ErrorCode::NotFound, "job missing"))?;
        assert_eq!(stored.state, JobState::Running);
        assert_eq!(stored.aggregate_version, 2);
        assert_eq!(stored.updated_at_ms, NOW + 20);
        Ok(())
    })?;

    let mut stale = job.clone();
    stale.state = JobState::Verifying;
    stale.aggregate_version = 3;
    unit_of_work.transaction(&mut |repositories| {
        assert!(!repositories.jobs().update_job_cas(&stale, 1)?);
        let stored = repositories
            .jobs()
            .get_job(&job.job_id)?
            .ok_or_else(|| CoreError::new(ErrorCode::NotFound, "job missing"))?;
        assert_eq!(stored.state, JobState::Running);
        assert_eq!(stored.aggregate_version, 2);
        assert_eq!(
            repositories.plans().get_plan(&plan.plan_id)?,
            Some(plan.clone())
        );
        Ok(())
    })?;
    Ok(())
}

#[test]
fn job_insert_requires_persisted_plan() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-job-fk");
    let database_path = temp.path().join("workspace.sqlite");
    let plan = sample_plan("plan-1")?;
    let job = sample_job(&plan)?;
    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;

    let outcome =
        unit_of_work.transaction(&mut |repositories| repositories.jobs().insert_job(&job));
    let error = match outcome {
        Ok(()) => {
            return Err(CoreError::new(
                ErrorCode::Internal,
                "a job must reference a persisted plan",
            ));
        }
        Err(error) => error,
    };
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    unit_of_work.transaction(&mut |repositories| {
        assert_eq!(repositories.jobs().get_job(&job.job_id)?, None);
        Ok(())
    })?;
    Ok(())
}

#[test]
fn job_attempts_and_leases_round_trip_with_latest_queries() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-attempts-leases");
    let database_path = temp.path().join("workspace.sqlite");
    let plan = sample_plan("plan-1")?;
    let job = sample_job(&plan)?;
    let mut attempt_one = sample_attempt(1, 1, Some("lease-1"), AttemptState::Claimed)?;
    attempt_one.started_at_ms = Some(NOW + 1);
    let mut attempt_two = sample_attempt(2, 2, Some("lease-2"), AttemptState::Running)?;
    attempt_two.started_at_ms = Some(NOW + 5);
    let lease_one = sample_lease("lease-1", 1, 1, NOW + 100)?;
    let lease_two = sample_lease("lease-2", 1, 2, NOW + 200)?;
    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;

    unit_of_work.transaction(&mut |repositories| {
        repositories.plans().insert_plan(&plan)?;
        repositories.jobs().insert_job(&job)?;
        repositories.jobs().insert_lease(&lease_one)?;
        repositories.jobs().insert_lease(&lease_two)?;
        repositories.jobs().insert_attempt(&attempt_one)?;
        repositories.jobs().insert_attempt(&attempt_two)?;
        Ok(())
    })?;

    let node_id = NodeId::new("probe-node")?;
    let mut finished = attempt_two.clone();
    finished.state = AttemptState::Succeeded;
    finished.ended_at_ms = Some(NOW + 50);
    finished.result_refs = vec![ArtifactRef::new(
        ArtifactId::new("artifact-1")?,
        hash(b"result bytes"),
    )];
    unit_of_work.transaction(&mut |repositories| {
        assert_eq!(
            repositories.jobs().get_attempt(&job.job_id, &node_id, 1)?,
            Some(attempt_one.clone())
        );
        assert_eq!(
            repositories.jobs().get_attempt(&job.job_id, &node_id, 3)?,
            None
        );
        assert_eq!(
            repositories.jobs().latest_attempt(&job.job_id, &node_id)?,
            Some(attempt_two.clone())
        );
        assert_eq!(
            repositories.jobs().get_lease(&lease_one.lease_id)?,
            Some(lease_one.clone())
        );
        assert_eq!(
            repositories.jobs().latest_lease(&job.job_id, &node_id)?,
            Some(lease_two.clone())
        );
        repositories.jobs().update_attempt(&finished)?;
        assert_eq!(
            repositories.jobs().get_attempt(&job.job_id, &node_id, 2)?,
            Some(finished.clone())
        );
        assert_eq!(
            repositories.jobs().latest_attempt(&job.job_id, &node_id)?,
            Some(finished.clone())
        );
        Ok(())
    })?;

    let missing_attempt = sample_attempt(3, 3, None, AttemptState::Claimed)?;
    let outcome = unit_of_work
        .transaction(&mut |repositories| repositories.jobs().update_attempt(&missing_attempt));
    let error = match outcome {
        Ok(()) => {
            return Err(CoreError::new(
                ErrorCode::Internal,
                "updating a missing attempt must fail",
            ));
        }
        Err(error) => error,
    };
    assert_eq!(error.code, ErrorCode::NotFound);
    Ok(())
}

#[test]
fn policy_grants_and_budget_entries_round_trip() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-policy");
    let database_path = temp.path().join("workspace.sqlite");
    let grant = sample_grant()?;
    let budget_entry = sample_budget_entry()?;
    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;

    unit_of_work.transaction(&mut |repositories| {
        repositories.policy().insert_grant(&grant)?;
        repositories.policy().insert_budget_entry(&budget_entry)?;
        Ok(())
    })?;
    unit_of_work.transaction(&mut |repositories| {
        assert_eq!(
            repositories.policy().get_grant(&grant.grant_id)?,
            Some(grant.clone())
        );
        assert_eq!(
            repositories
                .policy()
                .get_budget_entry(&budget_entry.entry_id)?,
            Some(budget_entry.clone())
        );
        Ok(())
    })?;

    let mut revoked = grant.clone();
    revoked.revoked = true;
    revoked.revoked_at_ms = Some(NOW + 30);
    revoked.remaining_uses = 2;
    let mut committed = budget_entry.clone();
    committed.state = BudgetState::Committed;
    unit_of_work.transaction(&mut |repositories| {
        repositories.policy().update_grant(&revoked)?;
        repositories.policy().update_budget_entry(&committed)?;
        assert_eq!(
            repositories.policy().get_grant(&grant.grant_id)?,
            Some(revoked.clone())
        );
        assert_eq!(
            repositories
                .policy()
                .get_budget_entry(&budget_entry.entry_id)?,
            Some(committed.clone())
        );
        Ok(())
    })?;

    let mut missing_entry = budget_entry.clone();
    missing_entry.entry_id = "missing-budget".to_owned();
    let outcome = unit_of_work
        .transaction(&mut |repositories| repositories.policy().update_budget_entry(&missing_entry));
    let error = match outcome {
        Ok(()) => {
            return Err(CoreError::new(
                ErrorCode::Internal,
                "updating a missing budget entry must fail",
            ));
        }
        Err(error) => error,
    };
    assert_eq!(error.code, ErrorCode::NotFound);
    Ok(())
}

#[test]
fn corrupt_revision_snapshot_is_rejected_on_read() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-corrupt-revision");
    let database_path = temp.path().join("workspace.sqlite");
    let project = sample_project();
    let revision = sample_revision("rev-1", 1, None)?;
    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;
    insert_project_and_initial_revision(&mut unit_of_work, &project, &revision)?;

    let connection = open_raw(&database_path)?;
    connection
        .execute(
            "UPDATE project_revisions SET composition_json = ?1 WHERE revision_id = ?2",
            rusqlite::params!["{not valid json", revision.revision_id.as_str()],
        )
        .map_err(|error| database_error("corrupt stored revision snapshot", error))?;
    drop(connection);

    let outcome = unit_of_work.transaction(&mut |repositories| {
        let _ = repositories
            .revisions()
            .get_revision(&revision.revision_id)?;
        Ok(())
    });
    let error = match outcome {
        Ok(_) => {
            return Err(CoreError::new(
                ErrorCode::Internal,
                "a corrupt revision snapshot must be rejected",
            ));
        }
        Err(error) => error,
    };
    assert_eq!(error.code, ErrorCode::Database);
    Ok(())
}

#[test]
fn legacy_composition_snapshot_is_rejected_by_validation() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-legacy-composition");
    let database_path = temp.path().join("workspace.sqlite");
    let project = sample_project();
    let revision = sample_revision("rev-1", 1, None)?;
    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;
    insert_project_and_initial_revision(&mut unit_of_work, &project, &revision)?;

    let mut legacy = revision.composition.clone();
    legacy.schema_version = COMPOSITION_SCHEMA_VERSION - 1;
    let legacy_json = serde_json::to_string(&legacy).expect("serialize legacy composition");
    let connection = open_raw(&database_path)?;
    connection
        .execute(
            "UPDATE project_revisions SET composition_json = ?1 WHERE revision_id = ?2",
            rusqlite::params![legacy_json, revision.revision_id.as_str()],
        )
        .map_err(|error| database_error("store legacy revision snapshot", error))?;
    drop(connection);

    let outcome = unit_of_work.transaction(&mut |repositories| {
        let _ = repositories
            .revisions()
            .get_revision(&revision.revision_id)?;
        Ok(())
    });
    let error = match outcome {
        Ok(_) => {
            return Err(CoreError::new(
                ErrorCode::Internal,
                "a legacy composition snapshot must be rejected on read",
            ));
        }
        Err(error) => error,
    };
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
    Ok(())
}

#[test]
fn component_pack_registration_round_trips_and_rejects_tampering() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-component-pack");
    let database_path = temp.path().join("workspace.sqlite");
    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;
    let pack = sample_component_pack()?;
    let pack_id = pack.manifest.pack_id.clone();
    let version = pack.manifest.version.clone();
    unit_of_work
        .transaction(&mut |repositories| repositories.content().insert_component_pack(&pack))?;

    let mut stored = None;
    let mut listed = Vec::new();
    unit_of_work.transaction(&mut |repositories| {
        stored = repositories
            .content()
            .get_component_pack(&pack_id, &version)?;
        listed = repositories.content().list_component_packs()?;
        Ok(())
    })?;
    assert_eq!(stored, Some(pack.clone()));
    assert_eq!(listed, vec![pack.clone()]);

    let connection = open_raw(&database_path)?;
    let tampered_hash = "f".repeat(64);
    connection
        .execute(
            "UPDATE content_component_packs SET content_hash = ?1 WHERE pack_id = ?2",
            rusqlite::params![tampered_hash, pack_id.as_str()],
        )
        .map_err(|error| database_error("tamper component pack hash", error))?;
    drop(connection);

    let mut tampered = None;
    let outcome = unit_of_work.transaction(&mut |repositories| {
        tampered = repositories
            .content()
            .get_component_pack(&pack_id, &version)?;
        Ok(())
    });
    let error = match outcome {
        Ok(()) => {
            return Err(CoreError::new(
                ErrorCode::Internal,
                "tampered component pack must be rejected",
            ));
        }
        Err(error) => error,
    };
    assert_eq!(error.code, ErrorCode::Database);
    assert!(tampered.is_none());
    Ok(())
}

#[test]
fn tampered_plan_is_rejected_on_read() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-tampered-plan");
    let database_path = temp.path().join("workspace.sqlite");
    let plan = sample_plan("plan-1")?;
    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;
    unit_of_work.transaction(&mut |repositories| repositories.plans().insert_plan(&plan))?;

    let mut tampered = plan.clone();
    tampered.canonical_plan_hash = hash(b"tampered plan hash");
    let tampered_json = serde_json::to_string(&tampered)
        .map_err(|error| CoreError::new(ErrorCode::Internal, error.to_string()))?;
    let connection = open_raw(&database_path)?;
    connection
        .execute(
            "UPDATE plan_plans SET plan_json = ?1 WHERE plan_id = ?2",
            rusqlite::params![tampered_json, plan.plan_id.as_str()],
        )
        .map_err(|error| database_error("tamper stored plan snapshot", error))?;
    drop(connection);

    let outcome = unit_of_work.transaction(&mut |repositories| {
        let _ = repositories.plans().get_plan(&plan.plan_id)?;
        Ok(())
    });
    let error = match outcome {
        Ok(_) => {
            return Err(CoreError::new(
                ErrorCode::Internal,
                "a plan whose hash no longer matches its contract must be rejected",
            ));
        }
        Err(error) => error,
    };
    assert_eq!(error.code, ErrorCode::PlanStructure);
    Ok(())
}

#[test]
fn snapshot_to_writes_a_consistent_database_copy() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-snapshot");
    let database_path = temp.path().join("workspace.sqlite");
    let snapshot_path = temp.path().join("snapshot.sqlite");
    let project = sample_project();
    let initial = sample_revision("rev-snapshot", 1, None)?;
    {
        let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;
        unit_of_work.transaction(&mut |repositories| {
            repositories.projects().insert_project(&project)?;
            repositories.revisions().insert_revision(&initial)?;
            Ok(())
        })?;
        unit_of_work.snapshot_to(&snapshot_path)?;
    }
    let snapshot = SqliteUnitOfWork::open(&snapshot_path)?;
    assert_eq!(snapshot.schema_version()?, SCHEMA_VERSION);
    let mut snapshot = snapshot;
    snapshot.transaction(&mut |repositories| {
        assert_eq!(
            repositories
                .projects()
                .get_project(&project.project_id)?
                .map(|item| item.name),
            Some(project.name.clone())
        );
        assert_eq!(
            repositories
                .revisions()
                .get_revision(&initial.revision_id)?
                .map(|item| item.revision_id),
            Some(initial.revision_id.clone())
        );
        Ok(())
    })?;
    Ok(())
}

#[test]
fn v21_schema_auto_migrates_to_current_manifest_tables() -> CoreResult<()> {
    let temp = TempDir::new("sqlite-v21-to-v22-cache");
    let database_path = temp.path().join("workspace.sqlite");
    {
        let connection = open_raw(&database_path)?;
        connection
            .execute_batch(
                "CREATE TABLE schema_migrations (
                    version INTEGER PRIMARY KEY NOT NULL CHECK (version > 0),
                    applied_at_ms INTEGER NOT NULL
                );
                INSERT INTO schema_migrations (version, applied_at_ms) VALUES (21, 1);
                CREATE TABLE content_artifacts (
                    artifact_id TEXT PRIMARY KEY NOT NULL
                );
                CREATE TABLE project_revisions (
                    revision_id TEXT PRIMARY KEY NOT NULL
                );
                CREATE TABLE project_proposals (
                    proposal_id TEXT PRIMARY KEY NOT NULL,
                    updated_at_ms INTEGER NOT NULL
                );
                CREATE TABLE content_knowledge_entries (
                    knowledge_id TEXT PRIMARY KEY NOT NULL,
                    kind TEXT NOT NULL,
                    scope TEXT NOT NULL,
                    project_id TEXT,
                    source_ref TEXT NOT NULL,
                    source_hash TEXT NOT NULL,
                    locator TEXT NOT NULL,
                    version INTEGER NOT NULL,
                    status TEXT NOT NULL,
                    applicability_json TEXT NOT NULL,
                    rights_ref TEXT NOT NULL,
                    review_ref TEXT,
                    title TEXT NOT NULL,
                    body TEXT NOT NULL,
                    tags_json TEXT NOT NULL,
                    keywords_json TEXT NOT NULL,
                    search_text TEXT NOT NULL,
                    created_at_ms INTEGER NOT NULL,
                    updated_at_ms INTEGER NOT NULL
                );",
            )
            .map_err(|error| database_error("create v21 schema", error))?;
    }
    let unit_of_work = SqliteUnitOfWork::open(&database_path)?;
    assert_eq!(unit_of_work.schema_version()?, SCHEMA_VERSION);
    drop(unit_of_work);
    let connection = open_raw(&database_path)?;
    let exists: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'segment_cache'",
            [],
            |row| row.get(0),
        )
        .map_err(|error| database_error("check segment_cache table", error))?;
    assert_eq!(exists, 1);
    let exists: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'content_pack_documents'",
            [],
            |row| row.get(0),
        )
        .map_err(|error| database_error("check content_pack_documents table", error))?;
    assert_eq!(exists, 1);
    let trust_tier_column: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('content_knowledge_entries') WHERE name = 'trust_tier'",
            [],
            |row| row.get(0),
        )
        .map_err(|error| database_error("check v32 trust_tier column", error))?;
    assert_eq!(trust_tier_column, 1);
    let pack_document_sql: String = connection
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'content_pack_documents'",
            [],
            |row| row.get(0),
        )
        .map_err(|error| database_error("check v33 pack document kind constraint", error))?;
    assert!(
        pack_document_sql.contains("'recipe'"),
        "migrated content_pack_documents must accept the recipe kind"
    );
    let stored_version: i64 = connection
        .query_row("SELECT MAX(version) FROM schema_migrations", [], |row| {
            row.get(0)
        })
        .map_err(|error| database_error("check migrated version", error))?;
    assert_eq!(stored_version, i64::from(SCHEMA_VERSION));
    Ok(())
}

#[test]
fn segment_cache_repository_round_trips_and_deletes() -> CoreResult<()> {
    use autov_contracts::ports::StoredSegmentCacheEntry;
    let temp = TempDir::new("sqlite-segment-cache");
    let database_path = temp.path().join("workspace.sqlite");
    let artifact = sample_artifact()?;
    let entry = StoredSegmentCacheEntry {
        cache_key: "a".repeat(64),
        dependency_json: "{\"schema_version\":1}".to_owned(),
        job_id: JobId::new("cache-job")?,
        artifact_id: artifact.artifact_id.clone(),
        content_hash: artifact.content_hash.clone(),
        plan_node_id: NodeId::new("cache-node")?,
        created_at_ms: NOW,
    };
    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;
    unit_of_work.transaction(&mut |repositories| {
        repositories.content().insert_artifact(&artifact)?;
        repositories.render_cache().insert_segment_cache(&entry)?;
        assert_eq!(
            repositories
                .render_cache()
                .get_segment_cache(&entry.cache_key)?,
            Some(entry.clone())
        );
        assert!(repositories
            .render_cache()
            .delete_segment_cache(&entry.cache_key)?);
        assert_eq!(
            repositories
                .render_cache()
                .get_segment_cache(&entry.cache_key)?,
            None
        );
        assert!(!repositories
            .render_cache()
            .delete_segment_cache(&entry.cache_key)?);
        Ok(())
    })?;
    Ok(())
}

#[test]
fn execution_record_repository_round_trips_miss_and_hit() -> CoreResult<()> {
    use autov_contracts::job::ExecutionRecord;
    let temp = TempDir::new("sqlite-execution-records");
    let database_path = temp.path().join("workspace.sqlite");
    let job_id = JobId::new("execution-job")?;
    let base = ExecutionRecord {
        job_id: job_id.clone(),
        plan_hash: ContentHash::from_bytes(b"plan"),
        node_id: NodeId::new("render-node")?,
        attempt_no: 1,
        lease_epoch: 7,
        actual_provider: "skia-scene2d".to_owned(),
        actual_route: "local".to_owned(),
        actual_cache_hit: false,
        input_output_hashes: vec![
            ContentHash::from_bytes(b"input-a"),
            ContentHash::from_bytes(b"input-b"),
        ],
        actual_duration_ms: Some(123),
        resource_use: Some("cpu:2".to_owned()),
        billed_or_unknown_cost: 0,
        cost_unknown: false,
        diagnostic_refs: vec![ContentHash::from_bytes(b"diag-a")],
        observed_dependencies: Vec::new(),
        cache_undeclared: false,
    };
    let mut hit = base.clone();
    hit.actual_cache_hit = true;
    hit.actual_duration_ms = Some(0);
    hit.resource_use = None;
    let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;
    unit_of_work.transaction(&mut |repositories| {
        repositories
            .execution_records()
            .insert_execution_record(&base, 1)?;
        repositories
            .execution_records()
            .insert_execution_record(&hit, 2)?;
        repositories
            .execution_records()
            .insert_execution_record(&hit, 3)?;
        let records = repositories
            .execution_records()
            .list_execution_records(&job_id)?;
        assert_eq!(records, vec![base.clone(), hit.clone()]);
        Ok(())
    })?;
    Ok(())
}

#[test]
fn pack_document_registration_round_trips_and_rejects_same_version_variant() -> CoreResult<()> {
    use autov_contracts::capability::FontResource;
    use autov_contracts::pack_document::{PackDocumentKind, RegisteredPackDocument};
    use autov_contracts::template_pack::{
        TemplateAspectRatio, TemplatePackManifest, TEMPLATE_PACK_SCHEMA_VERSION,
    };

    let temp = TempDir::new("sqlite-pack-document");
    let database_path = temp.path().join("workspace.sqlite");
    let mut uow = SqliteUnitOfWork::open(&database_path)?;
    let component = sample_component_pack()?.manifest;
    let template = TemplatePackManifest {
        schema_version: TEMPLATE_PACK_SCHEMA_VERSION,
        pack_id: PackId::new("pack-template")?,
        version: "1.0.0".to_owned(),
        license: component.license.clone(),
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        aspect_ratios: vec![TemplateAspectRatio {
            width: 16,
            height: 9,
        }],
        slots: component.components[0].slots.clone(),
        layout: component.components[0].template.clone(),
        fonts: vec![FontResource {
            family: "Test Sans".to_owned(),
            path: "C:/fixtures/TestSans.ttf".to_owned(),
            sha256: hash(b"pack-document-font"),
        }],
        assets: Vec::new(),
        preview: None,
    };
    let document =
        RegisteredPackDocument::new_template(&template, "review:pack-template@1.0.0", NOW)?;
    uow.transaction(&mut |repositories| {
        repositories.content().insert_pack_document(&document)?;
        let stored = repositories
            .content()
            .get_pack_document(
                PackDocumentKind::Template,
                &document.pack_id,
                &document.version,
            )?
            .expect("stored template pack");
        assert_eq!(stored, document);
        let listed = repositories
            .content()
            .list_pack_documents(PackDocumentKind::Template)?;
        assert_eq!(listed, vec![document.clone()]);
        Ok(())
    })?;
    let mut changed = template.clone();
    changed.allowed_features.insert("other".to_owned());
    let variant =
        RegisteredPackDocument::new_template(&changed, "review:pack-template@1.0.0", NOW + 1)?;
    assert_ne!(variant.content_hash, document.content_hash);
    let error = uow
        .transaction(&mut |repositories| repositories.content().insert_pack_document(&variant))
        .expect_err("same pack version with different content must be rejected");
    assert!(error.to_string().contains("UNIQUE") || error.to_string().contains("constraint"));
    Ok(())
}

#[test]
fn revision_pack_document_pins_round_trip() -> CoreResult<()> {
    use autov_contracts::pack_document::{PackDocumentKind, PackDocumentPin};
    let mut revision = sample_revision("rev-1", 1, None)?;
    revision.pack_document_pins = vec![PackDocumentPin {
        kind: PackDocumentKind::Template,
        pack_id: PackId::new("pack-template")?,
        version: "1.0.0".to_owned(),
        content_hash: hash(b"template pin"),
    }];
    let project = sample_project();
    let mut uow = SqliteUnitOfWork::open_in_memory()?;
    insert_project_and_initial_revision(&mut uow, &project, &revision)?;
    uow.transaction(&mut |repositories| {
        let stored = repositories
            .revisions()
            .get_revision(&revision.revision_id)?
            .expect("revision exists");
        assert_eq!(stored.pack_document_pins, revision.pack_document_pins);
        let listed = repositories
            .revisions()
            .list_project_revisions(&project.project_id)?;
        assert_eq!(listed[0].pack_document_pins, revision.pack_document_pins);
        Ok(())
    })?;
    Ok(())
}

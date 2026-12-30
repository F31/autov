//! Typed repository implementations that share one SQLite transaction.
//!
//! None of these methods can commit, roll back or open a connection. The
//! borrowed `Transaction` belongs to [`super::SqliteUnitOfWork`]; it commits
//! only after the whole use-case closure succeeds.

use super::codec::{
    corrupt, encode_json, encode_token, parse_optional_stored_hash, parse_optional_stored_id,
    parse_stored_hash, parse_stored_id, parse_stored_json, parse_stored_token, parse_u32,
    parse_u64, row_error, to_sql_unsigned,
};
use crate::error::sqlite_error;
use autov_contracts::agent_run::AgentRunRecord;
use autov_contracts::analysis::{AnalysisArtifact, AnalysisArtifactKind, AnalysisArtifactRecord};
use autov_contracts::analysis_chunks::{AnalysisChunkPlan, ChunkCheckpoint};
use autov_contracts::capability::CapabilityRegistrySnapshot;
use autov_contracts::capability::SourceFetchPurpose;
use autov_contracts::component_pack::{ComponentPackManifest, RegisteredComponentPack};
use autov_contracts::composition::Composition;
use autov_contracts::content::{
    ensure_non_empty_media_type, Artifact, ArtifactKind, ArtifactRef, Asset, AssetKind, AssetRef,
    AssetRelation, AssetRelationKind, AssetUsage, ContentHash, ContentRetentionRoot, ImportReport,
    ImportSession, ImportSessionState, ImportSourceKind, KnowledgeApplicability, KnowledgeEntry,
    KnowledgeKind, KnowledgeScope, KnowledgeStatus, KnowledgeTrustTier, Representation,
    RepresentationKind, RetentionRootKind, RetentionTarget, RightsRecord,
};
use autov_contracts::content_library::{
    AssetAccess, AssetAccessScope, AssetReferencePurpose, ProjectAssetReference,
    StoredAssetReferenceRequest,
};
use autov_contracts::delivery::{AcceptanceReport, ExportReceipt};
use autov_contracts::delivery_profile::{DeliveryProfile, DeliveryRevision};
use autov_contracts::draft::{DraftKind, DraftTarget, EditingDraft, StoredDraftRequest};
use autov_contracts::editor::{EditorSelection, EditorView, ProjectResumePosition};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::events::{EventCursor, EventEnvelope};
use autov_contracts::ids::{
    ArtifactId, AssetId, DraftId, GrantId, ImportSessionId, JobId, KnowledgeEntryId, LeaseId,
    NamedVersionId, NodeId, PackId, PlanId, ProjectId, ProposalId, RevisionId, SceneId,
    WorkspaceId,
};
use autov_contracts::job::{
    AttemptState, ExecutionRecord, Job, JobKind, JobNodeAttempt, JobProgress, JobState, Lease,
    RemoteOperation,
};
use autov_contracts::pack_document::{PackDocumentKind, RegisteredPackDocument};
use autov_contracts::pack_lifecycle::{
    CapabilityPackLifecycleState, CapabilityPackSupplyChain, HostSkillInstallRecord,
};
use autov_contracts::plan::{PlanEnvelope, PlanEstimate, RouteDecision};
use autov_contracts::policy::{ApprovalGrant, BudgetEntry, INITIAL_POLICY_EPOCH};
use autov_contracts::ports::{
    AgentRunRepository, AnalysisRepository, CapabilityRepository, ContentRepository,
    DeliveryRepository, ExecutionRecordRepository, IdempotencyRepository, JobRepository,
    OutboxRepository, PlanRepository, PolicyRepository, ProjectRepository, Repositories,
    RevisionRepository, SegmentCacheRepository, SettingsRepository, StoredIdempotency,
    StoredSegmentCacheEntry,
};
use autov_contracts::project::{
    ChangedObject, CompositionCommand, NamedVersion, Project, ProjectOrigin, ProjectState,
    Revision, VideoGoalSpec,
};
use autov_contracts::proposal::{
    ProposalDisposition, ProposalInputDraft, ProposalRecord, RecipeProposalProvenance,
    StoredProposalAdoption,
};
use autov_contracts::settings::WorkspaceSettings;
use autov_contracts::time::RationalTime;
use rusqlite::types::Value as SqlValue;
use rusqlite::{params, OptionalExtension, Transaction};

/// Repository set bound to the single transaction owned by a unit of work.
pub struct SqliteRepositories<'tx, 'conn> {
    transaction: &'tx Transaction<'conn>,
}

impl<'tx, 'conn> SqliteRepositories<'tx, 'conn> {
    pub(super) fn new(transaction: &'tx Transaction<'conn>) -> Self {
        Self { transaction }
    }
}

impl Repositories for SqliteRepositories<'_, '_> {
    fn projects(&mut self) -> &mut dyn ProjectRepository {
        self
    }

    fn revisions(&mut self) -> &mut dyn RevisionRepository {
        self
    }

    fn idempotency(&mut self) -> &mut dyn IdempotencyRepository {
        self
    }

    fn content(&mut self) -> &mut dyn ContentRepository {
        self
    }

    fn plans(&mut self) -> &mut dyn PlanRepository {
        self
    }

    fn jobs(&mut self) -> &mut dyn JobRepository {
        self
    }

    fn policy(&mut self) -> &mut dyn PolicyRepository {
        self
    }

    fn outbox(&mut self) -> &mut dyn OutboxRepository {
        self
    }

    fn delivery(&mut self) -> &mut dyn DeliveryRepository {
        self
    }

    fn capabilities(&mut self) -> &mut dyn CapabilityRepository {
        self
    }

    fn render_cache(&mut self) -> &mut dyn SegmentCacheRepository {
        self
    }

    fn execution_records(&mut self) -> &mut dyn ExecutionRecordRepository {
        self
    }

    fn settings(&mut self) -> &mut dyn SettingsRepository {
        self
    }

    fn analysis(&mut self) -> &mut dyn AnalysisRepository {
        self
    }

    fn agent_activity(&mut self) -> &mut dyn AgentRunRepository {
        self
    }
}

impl AgentRunRepository for SqliteRepositories<'_, '_> {
    fn get_agent_run(&mut self, run_id: &str) -> CoreResult<Option<AgentRunRecord>> {
        let record = self
            .transaction
            .query_row(
                "SELECT run_json FROM agent_runs WHERE run_id = ?1",
                params![run_id],
                |row| parse_stored_json::<AgentRunRecord>(row.get(0)?, 0),
            )
            .optional()
            .map_err(|error| sqlite_error("read agent run", error))?;
        if let Some(record) = &record {
            record.validate()?;
            if record.run_id != run_id {
                return Err(CoreError::validation(
                    "agent run row id does not match its payload",
                ));
            }
        }
        Ok(record)
    }

    fn insert_agent_run(&mut self, run: &AgentRunRecord) -> CoreResult<()> {
        run.validate()?;
        let run_json = encode_json(run, "agent run")?;
        self.transaction
            .execute(
                "INSERT INTO agent_runs
                    (run_id, project_id, revision_id, run_json, started_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    run.run_id.as_str(),
                    run.project_id.as_str(),
                    run.revision_id.as_str(),
                    run_json,
                    run.started_at_ms,
                    run.updated_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert agent run", error))?;
        Ok(())
    }

    fn update_agent_run(&mut self, run: &AgentRunRecord) -> CoreResult<()> {
        run.validate()?;
        let run_json = encode_json(run, "agent run")?;
        let updated = self
            .transaction
            .execute(
                "UPDATE agent_runs
                 SET run_json = ?1, updated_at_ms = ?2
                 WHERE run_id = ?3",
                params![run_json, run.updated_at_ms, run.run_id.as_str()],
            )
            .map_err(|error| sqlite_error("update agent run", error))?;
        if updated == 0 {
            return Err(CoreError::not_found(format!(
                "agent run {} does not exist",
                run.run_id
            )));
        }
        Ok(())
    }

    fn list_agent_runs_for_project(
        &mut self,
        project_id: &ProjectId,
    ) -> CoreResult<Vec<AgentRunRecord>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT run_json FROM agent_runs
                 WHERE project_id = ?1
                 ORDER BY updated_at_ms, run_id",
            )
            .map_err(|error| sqlite_error("prepare agent run list", error))?;
        let rows = statement
            .query_map(params![project_id.as_str()], |row| {
                parse_stored_json::<AgentRunRecord>(row.get(0)?, 0)
            })
            .map_err(|error| sqlite_error("query agent runs", error))?;
        let mut records = Vec::new();
        for row in rows {
            let record = row.map_err(|error| sqlite_error("read agent run", error))?;
            record.validate()?;
            records.push(record);
        }
        Ok(records)
    }
}

impl SettingsRepository for SqliteRepositories<'_, '_> {
    fn get_workspace_settings(&mut self) -> CoreResult<Option<WorkspaceSettings>> {
        let settings = self
            .transaction
            .query_row(
                "SELECT settings_json FROM workspace_settings WHERE singleton_id = 1",
                [],
                |row| {
                    let text: String = row.get(0)?;
                    parse_stored_json::<WorkspaceSettings>(text, 0)
                },
            )
            .optional()
            .map_err(|error| sqlite_error("read workspace settings", error))?;
        if let Some(settings) = &settings {
            settings.validate()?;
        }
        Ok(settings)
    }

    fn upsert_workspace_settings(
        &mut self,
        settings: &WorkspaceSettings,
        updated_at_ms: i64,
    ) -> CoreResult<()> {
        settings.validate()?;
        if updated_at_ms < 0 {
            return Err(CoreError::validation(
                "workspace settings updated_at_ms must not be negative",
            ));
        }
        let settings_json = encode_json(settings, "workspace settings")?;
        self.transaction
            .execute(
                "INSERT INTO workspace_settings (singleton_id, settings_json, updated_at_ms)
                 VALUES (1, ?1, ?2)
                 ON CONFLICT(singleton_id) DO UPDATE SET
                    settings_json = excluded.settings_json,
                    updated_at_ms = excluded.updated_at_ms",
                params![settings_json, updated_at_ms],
            )
            .map_err(|error| sqlite_error("upsert workspace settings", error))?;
        Ok(())
    }
}

fn analysis_artifact_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AnalysisArtifactRecord> {
    let analysis_version: String = row.get(0)?;
    let _kind: AnalysisArtifactKind = parse_stored_token(row.get(1)?, 1)?;
    let artifact: AnalysisArtifact = parse_stored_json(row.get(2)?, 2)?;
    let created_at_ms: i64 = row.get(3)?;
    Ok(AnalysisArtifactRecord {
        analysis_version,
        source: artifact.artifact_source().clone(),
        artifact,
        created_at_ms,
    })
}

impl AnalysisRepository for SqliteRepositories<'_, '_> {
    fn get_analysis_artifact(
        &mut self,
        analysis_version: &str,
        kind: AnalysisArtifactKind,
    ) -> CoreResult<Option<AnalysisArtifactRecord>> {
        let record = self
            .transaction
            .query_row(
                "SELECT analysis_version, artifact_kind, artifact_json, created_at_ms
                 FROM analysis_artifacts
                 WHERE analysis_version = ?1 AND artifact_kind = ?2",
                params![analysis_version, kind.as_str()],
                analysis_artifact_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read analysis artifact", error))?;
        if let Some(record) = &record {
            record.validate()?;
            if record.artifact.kind() != kind || record.analysis_version != analysis_version {
                return Err(CoreError::new(
                    ErrorCode::Database,
                    "analysis artifact row kind/version does not match its payload",
                ));
            }
        }
        Ok(record)
    }

    fn list_analysis_artifacts(&mut self) -> CoreResult<Vec<AnalysisArtifactRecord>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT analysis_version, artifact_kind, artifact_json, created_at_ms
                 FROM analysis_artifacts
                 ORDER BY created_at_ms, analysis_version, artifact_kind",
            )
            .map_err(|error| sqlite_error("prepare analysis artifact list", error))?;
        let rows = statement
            .query_map([], analysis_artifact_from_row)
            .map_err(|error| sqlite_error("query analysis artifacts", error))?;
        let mut records = Vec::new();
        for row in rows {
            let record = row.map_err(|error| sqlite_error("read analysis artifact row", error))?;
            record.validate()?;
            records.push(record);
        }
        Ok(records)
    }

    fn insert_analysis_artifact(&mut self, record: &AnalysisArtifactRecord) -> CoreResult<()> {
        record.validate()?;
        let artifact_json = encode_json(&record.artifact, "analysis artifact")?;
        self.transaction
            .execute(
                "INSERT INTO analysis_artifacts
                 (analysis_version, artifact_kind, artifact_json, created_at_ms)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    record.analysis_version.as_str(),
                    record.artifact.kind().as_str(),
                    artifact_json,
                    record.created_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert analysis artifact", error))?;
        Ok(())
    }

    fn update_analysis_artifact(&mut self, record: &AnalysisArtifactRecord) -> CoreResult<()> {
        record.validate()?;
        let artifact_json = encode_json(&record.artifact, "analysis artifact")?;
        let updated = self
            .transaction
            .execute(
                "UPDATE analysis_artifacts
                 SET artifact_json = ?1, created_at_ms = ?2
                 WHERE analysis_version = ?3 AND artifact_kind = ?4",
                params![
                    artifact_json,
                    record.created_at_ms,
                    record.analysis_version.as_str(),
                    record.artifact.kind().as_str(),
                ],
            )
            .map_err(|error| sqlite_error("update analysis artifact", error))?;
        if updated == 0 {
            return Err(CoreError::not_found(format!(
                "analysis artifact {} does not exist",
                record.analysis_version
            )));
        }
        Ok(())
    }

    fn get_analysis_chunk_plan(
        &mut self,
        analysis_version: &str,
    ) -> CoreResult<Option<AnalysisChunkPlan>> {
        let plan = self
            .transaction
            .query_row(
                "SELECT chunk_plan_json FROM analysis_chunk_plans WHERE analysis_version = ?1",
                params![analysis_version],
                |row| {
                    let text: String = row.get(0)?;
                    parse_stored_json::<AnalysisChunkPlan>(text, 0)
                },
            )
            .optional()
            .map_err(|error| sqlite_error("read analysis chunk plan", error))?;
        if let Some(plan) = &plan {
            plan.validate()?;
            if plan.analysis_version != analysis_version {
                return Err(CoreError::new(
                    ErrorCode::Database,
                    "analysis chunk plan row version does not match its payload",
                ));
            }
        }
        Ok(plan)
    }

    fn save_analysis_chunk_plan(
        &mut self,
        plan: &AnalysisChunkPlan,
        now_ms: i64,
    ) -> CoreResult<()> {
        plan.validate()?;
        if now_ms <= 0 {
            return Err(CoreError::validation(
                "analysis chunk plan time must be positive",
            ));
        }
        if let Some(existing) = self.get_analysis_chunk_plan(&plan.analysis_version)? {
            if existing == *plan {
                return Ok(());
            }
            return Err(CoreError::new(
                ErrorCode::AlreadyExists,
                "analysis chunk plan already exists with different content",
            ));
        }
        let plan_json = encode_json(plan, "analysis chunk plan")?;
        self.transaction
            .execute(
                "INSERT INTO analysis_chunk_plans (analysis_version, chunk_plan_json, created_at_ms)
                 VALUES (?1, ?2, ?3)",
                params![plan.analysis_version.as_str(), plan_json, now_ms],
            )
            .map_err(|error| sqlite_error("insert analysis chunk plan", error))?;
        Ok(())
    }

    fn list_chunk_checkpoints(
        &mut self,
        analysis_version: &str,
    ) -> CoreResult<Vec<ChunkCheckpoint>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT checkpoint_json FROM analysis_chunk_checkpoints
                 WHERE analysis_version = ?1
                 ORDER BY chunk_index",
            )
            .map_err(|error| sqlite_error("prepare chunk checkpoint list", error))?;
        let rows = statement
            .query_map(params![analysis_version], |row| {
                let text: String = row.get(0)?;
                parse_stored_json::<ChunkCheckpoint>(text, 0)
            })
            .map_err(|error| sqlite_error("query chunk checkpoints", error))?;
        let mut checkpoints = Vec::new();
        for row in rows {
            let checkpoint =
                row.map_err(|error| sqlite_error("read chunk checkpoint row", error))?;
            checkpoint.validate()?;
            if checkpoint.analysis_version != analysis_version {
                return Err(CoreError::new(
                    ErrorCode::Database,
                    "chunk checkpoint row version does not match its payload",
                ));
            }
            checkpoints.push(checkpoint);
        }
        Ok(checkpoints)
    }

    fn upsert_chunk_checkpoint(
        &mut self,
        checkpoint: &ChunkCheckpoint,
        saved_at_ms: i64,
    ) -> CoreResult<()> {
        checkpoint.validate()?;
        if saved_at_ms < 0 {
            return Err(CoreError::validation(
                "chunk checkpoint saved time must not be negative",
            ));
        }
        let checkpoint_json = encode_json(checkpoint, "chunk checkpoint")?;
        self.transaction
            .execute(
                "INSERT INTO analysis_chunk_checkpoints
                    (analysis_version, chunk_index, checkpoint_json, saved_at_ms)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(analysis_version, chunk_index) DO UPDATE SET
                    checkpoint_json = excluded.checkpoint_json,
                    saved_at_ms = excluded.saved_at_ms",
                params![
                    checkpoint.analysis_version.as_str(),
                    i64::from(checkpoint.chunk_index),
                    checkpoint_json,
                    saved_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("upsert chunk checkpoint", error))?;
        Ok(())
    }
}

impl ProjectRepository for SqliteRepositories<'_, '_> {
    fn get_project(&mut self, project_id: &ProjectId) -> CoreResult<Option<Project>> {
        let project = self
            .transaction
            .query_row(
                "SELECT project_id, workspace_id, name, goal_json, head_revision_id,
                        head_revision_number, aggregate_version, state, metadata_version,
                        recycled_from_state, created_at_ms, updated_at_ms
                 FROM project_projects
                 WHERE project_id = ?1",
                params![project_id.as_str()],
                project_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read project", error))?;
        if let Some(project) = &project {
            project.goal.validate()?;
        }
        Ok(project)
    }

    fn list_projects(&mut self, workspace_id: &WorkspaceId) -> CoreResult<Vec<Project>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT project_id, workspace_id, name, goal_json, head_revision_id,
                        head_revision_number, aggregate_version, state, metadata_version,
                        recycled_from_state, created_at_ms, updated_at_ms
                 FROM project_projects
                 WHERE workspace_id = ?1
                 ORDER BY created_at_ms, project_id",
            )
            .map_err(|error| sqlite_error("read projects", error))?;
        let rows = statement
            .query_map(params![workspace_id.as_str()], project_from_row)
            .map_err(|error| sqlite_error("read projects", error))?;
        let mut projects = Vec::new();
        for row in rows {
            let project = row.map_err(|error| sqlite_error("read project", error))?;
            project.goal.validate()?;
            projects.push(project);
        }
        Ok(projects)
    }

    fn insert_project(&mut self, project: &Project) -> CoreResult<()> {
        project.goal.validate()?;
        let goal_json = encode_json(&project.goal, "video goal")?;
        let state = encode_token(&project.state, "project state")?;
        let recycled_from = match project.recycled_from_state {
            Some(state) => Some(encode_token(&state, "recycled project state")?),
            None => None,
        };
        self.transaction
            .execute(
                "INSERT INTO project_projects (
                    project_id, workspace_id, name, goal_json, head_revision_id,
                    head_revision_number, aggregate_version, state, metadata_version,
                    recycled_from_state, created_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    project.project_id.as_str(),
                    project.workspace_id.as_str(),
                    project.name.as_str(),
                    goal_json.as_str(),
                    project.head_revision_id.as_str(),
                    to_sql_unsigned(project.head_revision_number, "head_revision_number")?,
                    to_sql_unsigned(project.aggregate_version, "aggregate_version")?,
                    state,
                    to_sql_unsigned(project.metadata_version, "metadata_version")?,
                    recycled_from,
                    project.created_at_ms,
                    project.updated_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert project", error))?;
        Ok(())
    }

    fn update_head_cas(
        &mut self,
        project_id: &ProjectId,
        expected_head: &RevisionId,
        expected_version: u64,
        new_head: &RevisionId,
        new_revision_number: u64,
        updated_at_ms: i64,
    ) -> CoreResult<bool> {
        let expected_version = to_sql_unsigned(expected_version, "aggregate_version")?;
        let next_version = expected_version.checked_add(1).ok_or_else(|| {
            CoreError::validation("project aggregate version overflow").with_stage("storage.sqlite")
        })?;
        let new_revision_number = to_sql_unsigned(new_revision_number, "head_revision_number")?;
        let updated = self
            .transaction
            .execute(
                "UPDATE project_projects
                 SET head_revision_id = ?1,
                     head_revision_number = ?2,
                     aggregate_version = ?3,
                     updated_at_ms = ?4
                 WHERE project_id = ?5
                   AND head_revision_id = ?6
                   AND aggregate_version = ?7",
                params![
                    new_head.as_str(),
                    new_revision_number,
                    next_version,
                    updated_at_ms,
                    project_id.as_str(),
                    expected_head.as_str(),
                    expected_version,
                ],
            )
            .map_err(|error| sqlite_error("update project head", error))?;
        Ok(updated == 1)
    }

    fn update_metadata_cas(
        &mut self,
        project_id: &ProjectId,
        expected_metadata_version: u64,
        name: &str,
        state: ProjectState,
        recycled_from_state: Option<ProjectState>,
        updated_at_ms: i64,
    ) -> CoreResult<bool> {
        let expected_version = to_sql_unsigned(expected_metadata_version, "metadata_version")?;
        let next_version = expected_version.checked_add(1).ok_or_else(|| {
            CoreError::validation("project metadata version overflow").with_stage("storage.sqlite")
        })?;
        let state = encode_token(&state, "project state")?;
        let recycled_from = match recycled_from_state {
            Some(state) => Some(encode_token(&state, "recycled project state")?),
            None => None,
        };
        let updated = self
            .transaction
            .execute(
                "UPDATE project_projects
                 SET name = ?1,
                     state = ?2,
                     recycled_from_state = ?3,
                     metadata_version = ?4,
                     updated_at_ms = ?5
                 WHERE project_id = ?6
                   AND metadata_version = ?7",
                params![
                    name,
                    state,
                    recycled_from,
                    next_version,
                    updated_at_ms,
                    project_id.as_str(),
                    expected_version,
                ],
            )
            .map_err(|error| sqlite_error("update project metadata", error))?;
        Ok(updated == 1)
    }

    fn update_goal_cas(
        &mut self,
        project_id: &ProjectId,
        expected_metadata_version: u64,
        goal: &VideoGoalSpec,
        updated_at_ms: i64,
    ) -> CoreResult<bool> {
        let expected_version = to_sql_unsigned(expected_metadata_version, "metadata_version")?;
        let next_version = expected_version.checked_add(1).ok_or_else(|| {
            CoreError::validation("project metadata version overflow").with_stage("storage.sqlite")
        })?;
        let goal_json = encode_json(goal, "video goal")?;
        let updated = self
            .transaction
            .execute(
                "UPDATE project_projects
                 SET goal_json = ?1,
                     metadata_version = ?2,
                     updated_at_ms = ?3
                 WHERE project_id = ?4
                   AND metadata_version = ?5",
                params![
                    goal_json.as_str(),
                    next_version,
                    updated_at_ms,
                    project_id.as_str(),
                    expected_version,
                ],
            )
            .map_err(|error| sqlite_error("update project goal", error))?;
        Ok(updated == 1)
    }

    fn insert_origin(&mut self, origin: &ProjectOrigin) -> CoreResult<()> {
        let source_kind = encode_token(&origin.source_kind, "project origin kind")?;
        self.transaction
            .execute(
                "INSERT INTO project_origins (
                    project_id, source_project_id, source_revision_id, source_kind,
                    source_named_version_id, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    origin.project_id.as_str(),
                    origin.source_project_id.as_str(),
                    origin.source_revision_id.as_str(),
                    source_kind,
                    origin
                        .source_named_version_id
                        .as_ref()
                        .map(|id| id.as_str()),
                    origin.created_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert project origin", error))?;
        Ok(())
    }

    fn get_origin(&mut self, project_id: &ProjectId) -> CoreResult<Option<ProjectOrigin>> {
        self.transaction
            .query_row(
                "SELECT project_id, source_project_id, source_revision_id, source_kind,
                        source_named_version_id, created_at_ms
                 FROM project_origins
                 WHERE project_id = ?1",
                params![project_id.as_str()],
                project_origin_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read project origin", error))
    }

    fn insert_named_version(&mut self, version: &NamedVersion) -> CoreResult<()> {
        self.transaction
            .execute(
                "INSERT INTO project_named_versions (
                    version_id, project_id, revision_id, label, created_by, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    version.version_id.as_str(),
                    version.project_id.as_str(),
                    version.revision_id.as_str(),
                    version.label.as_str(),
                    version.created_by.as_str(),
                    version.created_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert named version", error))?;
        Ok(())
    }

    fn get_named_version(
        &mut self,
        version_id: &NamedVersionId,
    ) -> CoreResult<Option<NamedVersion>> {
        self.transaction
            .query_row(
                "SELECT version_id, project_id, revision_id, label, created_by, created_at_ms
                 FROM project_named_versions
                 WHERE version_id = ?1",
                params![version_id.as_str()],
                named_version_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read named version", error))
    }

    fn list_named_versions(&mut self, project_id: &ProjectId) -> CoreResult<Vec<NamedVersion>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT version_id, project_id, revision_id, label, created_by, created_at_ms
                 FROM project_named_versions
                 WHERE project_id = ?1
                 ORDER BY created_at_ms, version_id",
            )
            .map_err(|error| sqlite_error("prepare named versions", error))?;
        let rows = statement
            .query_map(params![project_id.as_str()], named_version_from_row)
            .map_err(|error| sqlite_error("read named versions", error))?;
        let mut versions = Vec::new();
        for row in rows {
            versions.push(row.map_err(|error| sqlite_error("read named version", error))?);
        }
        Ok(versions)
    }

    fn get_editing_draft(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        actor_id: &str,
        kind: DraftKind,
        target_key: &str,
    ) -> CoreResult<Option<EditingDraft>> {
        let kind = encode_token(&kind, "draft kind")?;
        self.transaction
            .query_row(
                "SELECT draft_id, workspace_id, project_id, actor_id, kind, target_key,
                        target_json, base_revision_id, draft_seq, schema_version,
                        payload_json, asset_refs_json, updated_at_ms
                 FROM project_editing_drafts
                 WHERE workspace_id = ?1
                   AND project_id = ?2
                   AND actor_id = ?3
                   AND kind = ?4
                   AND target_key = ?5",
                params![
                    workspace_id.as_str(),
                    project_id.as_str(),
                    actor_id,
                    kind,
                    target_key
                ],
                editing_draft_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read editing draft", error))
    }

    fn insert_editing_draft(&mut self, draft: &EditingDraft) -> CoreResult<()> {
        draft.validate()?;
        let kind = encode_token(&draft.kind, "draft kind")?;
        let target_json = encode_json(&draft.target, "draft target")?;
        let target_key = draft.target.key();
        let payload_json = encode_json(&draft.payload, "draft payload")?;
        let asset_refs_json = encode_json(&draft.asset_refs, "draft asset refs")?;
        self.transaction
            .execute(
                "INSERT INTO project_editing_drafts (
                    workspace_id, project_id, actor_id, kind, target_key, target_json,
                    draft_id, base_revision_id, draft_seq, schema_version, payload_json,
                    asset_refs_json, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    draft.workspace_id.as_str(),
                    draft.project_id.as_str(),
                    draft.actor_id.as_str(),
                    kind,
                    target_key,
                    target_json,
                    draft.draft_id.as_str(),
                    draft.base_revision_id.as_str(),
                    to_sql_unsigned(draft.draft_seq, "draft_seq")?,
                    i64::from(draft.schema_version),
                    payload_json,
                    asset_refs_json,
                    draft.updated_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert editing draft", error))?;
        Ok(())
    }

    fn update_editing_draft(
        &mut self,
        draft: &EditingDraft,
        expected_seq: u64,
    ) -> CoreResult<bool> {
        draft.validate()?;
        let kind = encode_token(&draft.kind, "draft kind")?;
        let target_key = draft.target.key();
        let payload_json = encode_json(&draft.payload, "draft payload")?;
        let asset_refs_json = encode_json(&draft.asset_refs, "draft asset refs")?;
        let updated = self
            .transaction
            .execute(
                "UPDATE project_editing_drafts
                 SET base_revision_id = ?1,
                     draft_seq = ?2,
                     schema_version = ?3,
                     payload_json = ?4,
                     asset_refs_json = ?5,
                     updated_at_ms = ?6
                 WHERE workspace_id = ?7
                   AND project_id = ?8
                   AND actor_id = ?9
                   AND kind = ?10
                   AND target_key = ?11
                   AND draft_id = ?12
                   AND draft_seq = ?13",
                params![
                    draft.base_revision_id.as_str(),
                    to_sql_unsigned(draft.draft_seq, "draft_seq")?,
                    i64::from(draft.schema_version),
                    payload_json,
                    asset_refs_json,
                    draft.updated_at_ms,
                    draft.workspace_id.as_str(),
                    draft.project_id.as_str(),
                    draft.actor_id.as_str(),
                    kind,
                    target_key,
                    draft.draft_id.as_str(),
                    to_sql_unsigned(expected_seq, "expected_seq")?,
                ],
            )
            .map_err(|error| sqlite_error("update editing draft", error))?;
        Ok(updated == 1)
    }

    fn list_editing_drafts(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        actor_id: &str,
    ) -> CoreResult<Vec<EditingDraft>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT draft_id, workspace_id, project_id, actor_id, kind, target_key,
                        target_json, base_revision_id, draft_seq, schema_version,
                        payload_json, asset_refs_json, updated_at_ms
                 FROM project_editing_drafts
                 WHERE workspace_id = ?1 AND project_id = ?2 AND actor_id = ?3
                 ORDER BY updated_at_ms DESC, draft_id",
            )
            .map_err(|error| sqlite_error("prepare editing drafts", error))?;
        let rows = statement
            .query_map(
                params![workspace_id.as_str(), project_id.as_str(), actor_id],
                editing_draft_from_row,
            )
            .map_err(|error| sqlite_error("read editing drafts", error))?;
        let mut drafts = Vec::new();
        for row in rows {
            drafts.push(row.map_err(|error| sqlite_error("read editing draft", error))?);
        }
        Ok(drafts)
    }

    fn list_editing_drafts_for_actor(
        &mut self,
        workspace_id: &WorkspaceId,
        actor_id: &str,
    ) -> CoreResult<Vec<EditingDraft>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT draft_id, workspace_id, project_id, actor_id, kind, target_key,
                        target_json, base_revision_id, draft_seq, schema_version,
                        payload_json, asset_refs_json, updated_at_ms
                 FROM project_editing_drafts
                 WHERE workspace_id = ?1 AND actor_id = ?2
                 ORDER BY project_id, updated_at_ms DESC, draft_id",
            )
            .map_err(|error| sqlite_error("prepare actor editing drafts", error))?;
        let rows = statement
            .query_map(
                params![workspace_id.as_str(), actor_id],
                editing_draft_from_row,
            )
            .map_err(|error| sqlite_error("read actor editing drafts", error))?;
        let mut drafts = Vec::new();
        for row in rows {
            drafts.push(row.map_err(|error| sqlite_error("read actor editing draft", error))?);
        }
        Ok(drafts)
    }

    fn list_all_editing_drafts(&mut self) -> CoreResult<Vec<EditingDraft>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT draft_id, workspace_id, project_id, actor_id, kind, target_key,
                        target_json, base_revision_id, draft_seq, schema_version,
                        payload_json, asset_refs_json, updated_at_ms
                 FROM project_editing_drafts
                 ORDER BY workspace_id, project_id, actor_id, kind, target_key",
            )
            .map_err(|error| sqlite_error("prepare all editing drafts", error))?;
        let rows = statement
            .query_map([], editing_draft_from_row)
            .map_err(|error| sqlite_error("read all editing drafts", error))?;
        let mut drafts = Vec::new();
        for row in rows {
            drafts.push(row.map_err(|error| sqlite_error("read editing draft", error))?);
        }
        Ok(drafts)
    }

    fn get_editing_draft_by_id(&mut self, draft_id: &DraftId) -> CoreResult<Option<EditingDraft>> {
        self.transaction
            .query_row(
                "SELECT draft_id, workspace_id, project_id, actor_id, kind, target_key,
                        target_json, base_revision_id, draft_seq, schema_version,
                        payload_json, asset_refs_json, updated_at_ms
                 FROM project_editing_drafts
                 WHERE draft_id = ?1",
                params![draft_id.as_str()],
                editing_draft_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read editing draft by id", error))
    }

    fn delete_editing_draft(&mut self, draft_id: &DraftId, expected_seq: u64) -> CoreResult<bool> {
        let deleted = self
            .transaction
            .execute(
                "DELETE FROM project_editing_drafts
                 WHERE draft_id = ?1 AND draft_seq = ?2",
                params![
                    draft_id.as_str(),
                    to_sql_unsigned(expected_seq, "draft_seq")?
                ],
            )
            .map_err(|error| sqlite_error("delete editing draft", error))?;
        Ok(deleted == 1)
    }

    fn get_draft_request(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        actor_id: &str,
        request_key: &str,
    ) -> CoreResult<Option<StoredDraftRequest>> {
        self.transaction
            .query_row(
                "SELECT workspace_id, project_id, actor_id, request_key, request_digest,
                        draft_id, draft_seq, schema_version, saved_at_ms, stale,
                        content_digest
                 FROM project_draft_requests
                 WHERE workspace_id = ?1
                   AND project_id = ?2
                   AND actor_id = ?3
                   AND request_key = ?4",
                params![
                    workspace_id.as_str(),
                    project_id.as_str(),
                    actor_id,
                    request_key
                ],
                draft_request_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read draft request", error))
    }

    fn insert_draft_request(&mut self, request: &StoredDraftRequest) -> CoreResult<()> {
        self.transaction
            .execute(
                "INSERT INTO project_draft_requests (
                    workspace_id, project_id, actor_id, request_key, request_digest,
                    draft_id, draft_seq, schema_version, saved_at_ms, stale, content_digest
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    request.workspace_id.as_str(),
                    request.project_id.as_str(),
                    request.actor_id.as_str(),
                    request.request_key.as_str(),
                    request.request_digest.as_str(),
                    request.draft_id.as_str(),
                    to_sql_unsigned(request.draft_seq, "draft_seq")?,
                    i64::from(request.schema_version),
                    request.saved_at_ms,
                    request.stale,
                    request.content_digest.as_str(),
                ],
            )
            .map_err(|error| sqlite_error("insert draft request", error))?;
        Ok(())
    }

    fn get_resume_position(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        actor_id: &str,
    ) -> CoreResult<Option<ProjectResumePosition>> {
        self.transaction
            .query_row(
                "SELECT workspace_id, project_id, actor_id, revision_id, view,
                        selection_json, playhead_json, schema_version, updated_at_ms
                 FROM project_resume_positions
                 WHERE workspace_id = ?1 AND project_id = ?2 AND actor_id = ?3",
                params![workspace_id.as_str(), project_id.as_str(), actor_id],
                resume_position_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read resume position", error))
    }

    fn list_resume_positions_for_actor(
        &mut self,
        workspace_id: &WorkspaceId,
        actor_id: &str,
    ) -> CoreResult<Vec<ProjectResumePosition>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT workspace_id, project_id, actor_id, revision_id, view,
                        selection_json, playhead_json, schema_version, updated_at_ms
                 FROM project_resume_positions
                 WHERE workspace_id = ?1 AND actor_id = ?2
                 ORDER BY updated_at_ms DESC, project_id",
            )
            .map_err(|error| sqlite_error("prepare resume position list", error))?;
        let rows = statement
            .query_map(
                params![workspace_id.as_str(), actor_id],
                resume_position_from_row,
            )
            .map_err(|error| sqlite_error("query resume positions", error))?;
        let mut positions = Vec::new();
        for row in rows {
            let position = row.map_err(|error| sqlite_error("read resume position", error))?;
            position.validate()?;
            positions.push(position);
        }
        Ok(positions)
    }

    fn upsert_resume_position(&mut self, position: &ProjectResumePosition) -> CoreResult<()> {
        position.validate()?;
        let view = encode_token(&position.view, "editor view")?;
        let selection_json = encode_json(&position.selection, "editor selection")?;
        let playhead_json = encode_json(&position.playhead, "editor playhead")?;
        self.transaction
            .execute(
                "INSERT INTO project_resume_positions (
                    workspace_id, project_id, actor_id, revision_id, view,
                    selection_json, playhead_json, schema_version, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT (workspace_id, project_id, actor_id) DO UPDATE SET
                    revision_id = excluded.revision_id,
                    view = excluded.view,
                    selection_json = excluded.selection_json,
                    playhead_json = excluded.playhead_json,
                    schema_version = excluded.schema_version,
                    updated_at_ms = excluded.updated_at_ms",
                params![
                    position.workspace_id.as_str(),
                    position.project_id.as_str(),
                    position.actor_id.as_str(),
                    position.revision_id.as_str(),
                    view,
                    selection_json,
                    playhead_json,
                    i64::from(position.schema_version),
                    position.updated_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("upsert resume position", error))?;
        Ok(())
    }

    fn insert_proposal(&mut self, proposal: &ProposalRecord) -> CoreResult<()> {
        proposal.validate()?;
        let disposition = encode_token(&proposal.disposition, "proposal disposition")?;
        let targets_json = encode_json(&proposal.targets, "proposal targets")?;
        let input_drafts_json = encode_json(&proposal.input_drafts, "proposal input drafts")?;
        let commands_json = encode_json(&proposal.commands, "proposal commands")?;
        let changed_objects_json =
            encode_json(&proposal.changed_objects, "proposal changed objects")?;
        let affected_scene_ids_json =
            encode_json(&proposal.affected_scene_ids, "proposal affected scenes")?;
        let warnings_json = encode_json(&proposal.warnings, "proposal warnings")?;
        let missing_requirements_json = encode_json(
            &proposal.missing_requirements,
            "proposal missing requirements",
        )?;
        let consumed_drafts_json =
            encode_json(&proposal.consumed_drafts, "proposal consumed drafts")?;
        let adopted_changed_objects_json = encode_json(
            &proposal.adopted_changed_objects,
            "proposal adopted changes",
        )?;
        let recipe_provenance_json = match &proposal.recipe {
            Some(recipe) => Some(encode_json(recipe, "proposal recipe provenance")?),
            None => None,
        };
        self.transaction
            .execute(
                "INSERT INTO project_proposals (
                    proposal_id, workspace_id, project_id, actor_id, base_revision_id,
                    targets_json, input_drafts_json, commands_json, command_digest,
                    changed_objects_json, affected_scene_ids_json, warnings_json,
                    missing_requirements_json, disposition, adopted_revision_id,
                    adopted_unchanged, consumed_drafts_json, adopted_changed_objects_json,
                    created_at_ms, updated_at_ms, recipe_provenance_json
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                    ?16, ?17, ?18, ?19, ?20, ?21
                 )",
                params![
                    proposal.proposal_id.as_str(),
                    proposal.workspace_id.as_str(),
                    proposal.project_id.as_str(),
                    proposal.actor_id.as_str(),
                    proposal.base_revision_id.as_str(),
                    targets_json,
                    input_drafts_json,
                    commands_json,
                    proposal.command_digest.as_str(),
                    changed_objects_json,
                    affected_scene_ids_json,
                    warnings_json,
                    missing_requirements_json,
                    disposition,
                    proposal
                        .adopted_revision_id
                        .as_ref()
                        .map(|revision_id| revision_id.as_str()),
                    proposal.adopted_unchanged,
                    consumed_drafts_json,
                    adopted_changed_objects_json,
                    proposal.created_at_ms,
                    proposal.updated_at_ms,
                    recipe_provenance_json,
                ],
            )
            .map_err(|error| sqlite_error("insert proposal", error))?;
        Ok(())
    }

    fn get_proposal(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        actor_id: &str,
        proposal_id: &ProposalId,
    ) -> CoreResult<Option<ProposalRecord>> {
        self.transaction
            .query_row(
                "SELECT proposal_id, workspace_id, project_id, actor_id, base_revision_id,
                        targets_json, input_drafts_json, commands_json, command_digest,
                        changed_objects_json, affected_scene_ids_json, warnings_json,
                        missing_requirements_json, disposition, adopted_revision_id,
                        adopted_unchanged, consumed_drafts_json,
                        adopted_changed_objects_json, created_at_ms, updated_at_ms,
                        recipe_provenance_json
                 FROM project_proposals
                 WHERE workspace_id = ?1
                   AND project_id = ?2
                   AND actor_id = ?3
                   AND proposal_id = ?4",
                params![
                    workspace_id.as_str(),
                    project_id.as_str(),
                    actor_id,
                    proposal_id.as_str()
                ],
                proposal_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read proposal", error))
    }

    fn list_proposals(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        actor_id: &str,
        disposition: Option<ProposalDisposition>,
    ) -> CoreResult<Vec<ProposalRecord>> {
        let mut proposals = Vec::new();
        let sql = if disposition.is_some() {
            "SELECT proposal_id, workspace_id, project_id, actor_id, base_revision_id,
                    targets_json, input_drafts_json, commands_json, command_digest,
                    changed_objects_json, affected_scene_ids_json, warnings_json,
                    missing_requirements_json, disposition, adopted_revision_id,
                    adopted_unchanged, consumed_drafts_json, adopted_changed_objects_json,
                    created_at_ms, updated_at_ms, recipe_provenance_json
             FROM project_proposals
             WHERE workspace_id = ?1 AND project_id = ?2 AND actor_id = ?3
               AND disposition = ?4
             ORDER BY created_at_ms, proposal_id"
        } else {
            "SELECT proposal_id, workspace_id, project_id, actor_id, base_revision_id,
                    targets_json, input_drafts_json, commands_json, command_digest,
                    changed_objects_json, affected_scene_ids_json, warnings_json,
                    missing_requirements_json, disposition, adopted_revision_id,
                    adopted_unchanged, consumed_drafts_json, adopted_changed_objects_json,
                    created_at_ms, updated_at_ms, recipe_provenance_json
             FROM project_proposals
             WHERE workspace_id = ?1 AND project_id = ?2 AND actor_id = ?3
             ORDER BY created_at_ms, proposal_id"
        };
        let mut statement = self
            .transaction
            .prepare(sql)
            .map_err(|error| sqlite_error("prepare proposals", error))?;
        if let Some(disposition) = disposition {
            let token = encode_token(&disposition, "proposal disposition")?;
            let rows = statement
                .query_map(
                    params![workspace_id.as_str(), project_id.as_str(), actor_id, token],
                    proposal_from_row,
                )
                .map_err(|error| sqlite_error("read proposals", error))?;
            for row in rows {
                proposals.push(row.map_err(|error| sqlite_error("read proposal", error))?);
            }
        } else {
            let rows = statement
                .query_map(
                    params![workspace_id.as_str(), project_id.as_str(), actor_id],
                    proposal_from_row,
                )
                .map_err(|error| sqlite_error("read proposals", error))?;
            for row in rows {
                proposals.push(row.map_err(|error| sqlite_error("read proposal", error))?);
            }
        }
        Ok(proposals)
    }

    fn list_all_proposals(
        &mut self,
        disposition: Option<ProposalDisposition>,
    ) -> CoreResult<Vec<ProposalRecord>> {
        let mut proposals = Vec::new();
        let sql = if disposition.is_some() {
            "SELECT proposal_id, workspace_id, project_id, actor_id, base_revision_id,
                    targets_json, input_drafts_json, commands_json, command_digest,
                    changed_objects_json, affected_scene_ids_json, warnings_json,
                    missing_requirements_json, disposition, adopted_revision_id,
                    adopted_unchanged, consumed_drafts_json, adopted_changed_objects_json,
                    created_at_ms, updated_at_ms, recipe_provenance_json
             FROM project_proposals
             WHERE disposition = ?1
             ORDER BY workspace_id, project_id, actor_id, created_at_ms, proposal_id"
        } else {
            "SELECT proposal_id, workspace_id, project_id, actor_id, base_revision_id,
                    targets_json, input_drafts_json, commands_json, command_digest,
                    changed_objects_json, affected_scene_ids_json, warnings_json,
                    missing_requirements_json, disposition, adopted_revision_id,
                    adopted_unchanged, consumed_drafts_json, adopted_changed_objects_json,
                    created_at_ms, updated_at_ms, recipe_provenance_json
             FROM project_proposals
             ORDER BY workspace_id, project_id, actor_id, created_at_ms, proposal_id"
        };
        let mut statement = self
            .transaction
            .prepare(sql)
            .map_err(|error| sqlite_error("prepare all proposals", error))?;
        if let Some(disposition) = disposition {
            let token = encode_token(&disposition, "proposal disposition")?;
            let rows = statement
                .query_map(params![token], proposal_from_row)
                .map_err(|error| sqlite_error("read all proposals", error))?;
            for row in rows {
                proposals.push(row.map_err(|error| sqlite_error("read proposal", error))?);
            }
        } else {
            let rows = statement
                .query_map([], proposal_from_row)
                .map_err(|error| sqlite_error("read all proposals", error))?;
            for row in rows {
                proposals.push(row.map_err(|error| sqlite_error("read proposal", error))?);
            }
        }
        Ok(proposals)
    }

    fn update_proposal(
        &mut self,
        proposal: &ProposalRecord,
        expected_disposition: ProposalDisposition,
    ) -> CoreResult<bool> {
        proposal.validate()?;
        let disposition = encode_token(&proposal.disposition, "proposal disposition")?;
        let expected = encode_token(&expected_disposition, "proposal disposition")?;
        let consumed_drafts_json =
            encode_json(&proposal.consumed_drafts, "proposal consumed drafts")?;
        let adopted_changed_objects_json = encode_json(
            &proposal.adopted_changed_objects,
            "proposal adopted changes",
        )?;
        let updated = self
            .transaction
            .execute(
                "UPDATE project_proposals
                 SET disposition = ?1,
                     adopted_revision_id = ?2,
                     adopted_unchanged = ?3,
                     consumed_drafts_json = ?4,
                     adopted_changed_objects_json = ?5,
                     updated_at_ms = ?6
                 WHERE proposal_id = ?7
                   AND workspace_id = ?8
                   AND project_id = ?9
                   AND actor_id = ?10
                   AND disposition = ?11",
                params![
                    disposition,
                    proposal
                        .adopted_revision_id
                        .as_ref()
                        .map(|revision_id| revision_id.as_str()),
                    proposal.adopted_unchanged,
                    consumed_drafts_json,
                    adopted_changed_objects_json,
                    proposal.updated_at_ms,
                    proposal.proposal_id.as_str(),
                    proposal.workspace_id.as_str(),
                    proposal.project_id.as_str(),
                    proposal.actor_id.as_str(),
                    expected,
                ],
            )
            .map_err(|error| sqlite_error("update proposal", error))?;
        Ok(updated == 1)
    }

    fn get_proposal_adoption(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        actor_id: &str,
        idempotency_key: &str,
    ) -> CoreResult<Option<StoredProposalAdoption>> {
        self.transaction
            .query_row(
                "SELECT workspace_id, project_id, actor_id, idempotency_key,
                        request_digest, proposal_id, created_at_ms
                 FROM project_proposal_adoptions
                 WHERE workspace_id = ?1
                   AND project_id = ?2
                   AND actor_id = ?3
                   AND idempotency_key = ?4",
                params![
                    workspace_id.as_str(),
                    project_id.as_str(),
                    actor_id,
                    idempotency_key
                ],
                proposal_adoption_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read proposal adoption", error))
    }

    fn insert_proposal_adoption(&mut self, adoption: &StoredProposalAdoption) -> CoreResult<()> {
        self.transaction
            .execute(
                "INSERT INTO project_proposal_adoptions (
                    workspace_id, project_id, actor_id, idempotency_key,
                    request_digest, proposal_id, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    adoption.workspace_id.as_str(),
                    adoption.project_id.as_str(),
                    adoption.actor_id.as_str(),
                    adoption.idempotency_key.as_str(),
                    adoption.request_digest.as_str(),
                    adoption.proposal_id.as_str(),
                    adoption.created_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert proposal adoption", error))?;
        Ok(())
    }
}

impl RevisionRepository for SqliteRepositories<'_, '_> {
    fn get_revision(&mut self, revision_id: &RevisionId) -> CoreResult<Option<Revision>> {
        let revision = self
            .transaction
            .query_row(
                "SELECT revision_id, project_id, revision_number, parent_revision_id,
                        composition_json, adopted_artifacts_json, command_digest,
                        idempotency_key, created_at_ms, actor, pack_document_pins_json
                 FROM project_revisions
                 WHERE revision_id = ?1",
                params![revision_id.as_str()],
                revision_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read revision", error))?;
        if let Some(revision) = &revision {
            revision.composition.validate()?;
        }
        Ok(revision)
    }

    fn insert_revision(&mut self, revision: &Revision) -> CoreResult<()> {
        revision.composition.validate()?;
        let composition_json = encode_json(&revision.composition, "composition snapshot")?;
        let adopted_artifacts_json = encode_json(&revision.adopted_artifacts, "adopted artifacts")?;
        let pack_document_pins_json =
            encode_json(&revision.pack_document_pins, "revision pack pins")?;
        self.transaction
            .execute(
                "INSERT INTO project_revisions (
                    revision_id, project_id, revision_number, parent_revision_id,
                    composition_json, adopted_artifacts_json, command_digest,
                    idempotency_key, created_at_ms, actor, pack_document_pins_json
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    revision.revision_id.as_str(),
                    revision.project_id.as_str(),
                    to_sql_unsigned(revision.revision_number, "revision_number")?,
                    revision.parent_revision_id.as_ref().map(RevisionId::as_str),
                    composition_json.as_str(),
                    adopted_artifacts_json.as_str(),
                    revision.command_digest.as_ref().map(ContentHash::as_str),
                    revision.idempotency_key.as_deref(),
                    revision.created_at_ms,
                    revision.actor.as_str(),
                    pack_document_pins_json.as_str(),
                ],
            )
            .map_err(|error| sqlite_error("insert revision", error))?;
        Ok(())
    }

    fn list_revisions(&mut self) -> CoreResult<Vec<Revision>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT revision_id, project_id, revision_number, parent_revision_id,
                        composition_json, adopted_artifacts_json, command_digest,
                        idempotency_key, created_at_ms, actor, pack_document_pins_json
                 FROM project_revisions
                 ORDER BY created_at_ms, revision_id",
            )
            .map_err(|error| sqlite_error("prepare revision list", error))?;
        let rows = statement
            .query_map([], revision_from_row)
            .map_err(|error| sqlite_error("query revision list", error))?;
        let mut revisions = Vec::new();
        for row in rows {
            let revision = row.map_err(|error| sqlite_error("read revision row", error))?;
            revision.composition.validate()?;
            revisions.push(revision);
        }
        Ok(revisions)
    }

    fn list_project_revisions(&mut self, project_id: &ProjectId) -> CoreResult<Vec<Revision>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT revision_id, project_id, revision_number, parent_revision_id,
                        composition_json, adopted_artifacts_json, command_digest,
                        idempotency_key, created_at_ms, actor, pack_document_pins_json
                 FROM project_revisions
                 WHERE project_id = ?1
                 ORDER BY revision_number",
            )
            .map_err(|error| sqlite_error("prepare project revision list", error))?;
        let rows = statement
            .query_map(params![project_id.as_str()], revision_from_row)
            .map_err(|error| sqlite_error("query project revision list", error))?;
        let mut revisions = Vec::new();
        for row in rows {
            let revision = row.map_err(|error| sqlite_error("read project revision row", error))?;
            revision.composition.validate()?;
            revisions.push(revision);
        }
        Ok(revisions)
    }
}

impl IdempotencyRepository for SqliteRepositories<'_, '_> {
    fn get(
        &mut self,
        project_id: &ProjectId,
        actor: &str,
        idempotency_key: &str,
    ) -> CoreResult<Option<StoredIdempotency>> {
        self.transaction
            .query_row(
                "SELECT project_id, actor, idempotency_key, request_digest, revision_id,
                        created_at_ms
                 FROM project_idempotency
                 WHERE project_id = ?1 AND actor = ?2 AND idempotency_key = ?3",
                params![project_id.as_str(), actor, idempotency_key],
                |row| {
                    let stored_project_id = parse_stored_id::<ProjectId>(row.get(0)?, 0)?;
                    let actor: String = row.get(1)?;
                    let idempotency_key: String = row.get(2)?;
                    let request_digest = parse_stored_hash(row.get(3)?, 3)?;
                    let revision_id = parse_stored_id::<RevisionId>(row.get(4)?, 4)?;
                    let created_at_ms: i64 = row.get(5)?;
                    Ok(StoredIdempotency {
                        project_id: stored_project_id,
                        actor,
                        idempotency_key,
                        request_digest,
                        revision_id,
                        created_at_ms,
                    })
                },
            )
            .optional()
            .map_err(|error| sqlite_error("read idempotency record", error))
    }

    fn insert(&mut self, record: &StoredIdempotency) -> CoreResult<()> {
        self.transaction
            .execute(
                "INSERT INTO project_idempotency (
                    project_id, actor, idempotency_key, request_digest, revision_id, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    record.project_id.as_str(),
                    record.actor.as_str(),
                    record.idempotency_key.as_str(),
                    record.request_digest.as_str(),
                    record.revision_id.as_str(),
                    record.created_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert idempotency record", error))?;
        Ok(())
    }
}

impl ContentRepository for SqliteRepositories<'_, '_> {
    fn get_asset(&mut self, asset_id: &AssetId) -> CoreResult<Option<Asset>> {
        let asset = self
            .transaction
            .query_row(
                "SELECT asset_id, content_hash, media_type, byte_len, original_name, rights_json,
                        created_at_ms, asset_kind
                 FROM content_assets
                 WHERE asset_id = ?1",
                params![asset_id.as_str()],
                asset_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read asset", error))?;
        if let Some(asset) = &asset {
            ensure_non_empty_media_type(&asset.media_type)?;
        }
        Ok(asset)
    }

    fn list_assets(&mut self) -> CoreResult<Vec<Asset>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT asset_id, content_hash, media_type, byte_len, original_name, rights_json,
                        created_at_ms, asset_kind
                 FROM content_assets
                 ORDER BY created_at_ms, asset_id",
            )
            .map_err(|error| sqlite_error("prepare asset list", error))?;
        let rows = statement
            .query_map([], asset_from_row)
            .map_err(|error| sqlite_error("query asset list", error))?;
        let mut assets = Vec::new();
        for row in rows {
            let asset = row.map_err(|error| sqlite_error("read asset row", error))?;
            ensure_non_empty_media_type(&asset.media_type)?;
            assets.push(asset);
        }
        Ok(assets)
    }

    fn insert_asset(&mut self, asset: &Asset) -> CoreResult<()> {
        ensure_non_empty_media_type(&asset.media_type)?;
        let rights_json = encode_json(&asset.rights, "rights record")?;
        let kind = encode_token(&asset.kind, "asset kind")?;
        self.transaction
            .execute(
                "INSERT INTO content_assets (
                    asset_id, content_hash, media_type, byte_len, original_name, rights_json,
                    created_at_ms, asset_kind
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    asset.asset_id.as_str(),
                    asset.content_hash.as_str(),
                    asset.media_type.as_str(),
                    to_sql_unsigned(asset.byte_len, "byte_len")?,
                    asset.original_name.as_deref(),
                    rights_json.as_str(),
                    asset.created_at_ms,
                    kind.as_str(),
                ],
            )
            .map_err(|error| sqlite_error("insert asset", error))?;
        Ok(())
    }

    fn update_asset(&mut self, asset: &Asset) -> CoreResult<bool> {
        ensure_non_empty_media_type(&asset.media_type)?;
        let rights_json = encode_json(&asset.rights, "rights record")?;
        let changed = self
            .transaction
            .execute(
                "UPDATE content_assets SET rights_json = ?2 WHERE asset_id = ?1",
                params![asset.asset_id.as_str(), rights_json.as_str()],
            )
            .map_err(|error| sqlite_error("update asset", error))?;
        Ok(changed > 0)
    }

    fn get_asset_access(&mut self, asset_id: &AssetId) -> CoreResult<Option<AssetAccess>> {
        self.transaction
            .query_row(
                "SELECT asset_id, access_scope, owner_project_id, updated_at_ms
                 FROM content_asset_access
                 WHERE asset_id = ?1",
                params![asset_id.as_str()],
                asset_access_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read asset access", error))
    }

    fn upsert_asset_access(&mut self, access: &AssetAccess) -> CoreResult<()> {
        access.validate()?;
        let scope = encode_token(&access.scope, "asset access scope")?;
        self.transaction
            .execute(
                "INSERT INTO content_asset_access (
                    asset_id, access_scope, owner_project_id, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (asset_id) DO UPDATE SET
                    access_scope = excluded.access_scope,
                    owner_project_id = excluded.owner_project_id,
                    updated_at_ms = excluded.updated_at_ms",
                params![
                    access.asset_id.as_str(),
                    scope.as_str(),
                    access.owner_project_id.as_ref().map(ProjectId::as_str),
                    access.updated_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("upsert asset access", error))?;
        Ok(())
    }

    fn get_asset_reference(
        &mut self,
        reference_id: &str,
    ) -> CoreResult<Option<ProjectAssetReference>> {
        self.transaction
            .query_row(
                "SELECT reference_id, workspace_id, project_id, asset_id, content_hash,
                        purpose, access_scope, owner_project_id, attached_by, created_at_ms
                 FROM content_asset_references
                 WHERE reference_id = ?1",
                params![reference_id],
                asset_reference_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read asset reference", error))
    }

    fn get_asset_reference_by_key(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        asset_id: &AssetId,
        content_hash: &ContentHash,
        purpose: AssetReferencePurpose,
    ) -> CoreResult<Option<ProjectAssetReference>> {
        let purpose = encode_token(&purpose, "asset reference purpose")?;
        self.transaction
            .query_row(
                "SELECT reference_id, workspace_id, project_id, asset_id, content_hash,
                        purpose, access_scope, owner_project_id, attached_by, created_at_ms
                 FROM content_asset_references
                 WHERE workspace_id = ?1 AND project_id = ?2 AND asset_id = ?3
                   AND content_hash = ?4 AND purpose = ?5",
                params![
                    workspace_id.as_str(),
                    project_id.as_str(),
                    asset_id.as_str(),
                    content_hash.as_str(),
                    purpose.as_str(),
                ],
                asset_reference_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read asset reference by key", error))
    }

    fn list_asset_references(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
    ) -> CoreResult<Vec<ProjectAssetReference>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT reference_id, workspace_id, project_id, asset_id, content_hash,
                        purpose, access_scope, owner_project_id, attached_by, created_at_ms
                 FROM content_asset_references
                 WHERE workspace_id = ?1 AND project_id = ?2
                 ORDER BY created_at_ms, reference_id",
            )
            .map_err(|error| sqlite_error("prepare asset reference list", error))?;
        let rows = statement
            .query_map(
                params![workspace_id.as_str(), project_id.as_str()],
                asset_reference_from_row,
            )
            .map_err(|error| sqlite_error("read asset reference list", error))?;
        let mut references = Vec::new();
        for row in rows {
            references.push(row.map_err(|error| sqlite_error("read asset reference", error))?);
        }
        Ok(references)
    }

    fn list_all_asset_references(&mut self) -> CoreResult<Vec<ProjectAssetReference>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT reference_id, workspace_id, project_id, asset_id, content_hash,
                        purpose, access_scope, owner_project_id, attached_by, created_at_ms
                 FROM content_asset_references
                 ORDER BY workspace_id, project_id, created_at_ms, reference_id",
            )
            .map_err(|error| sqlite_error("prepare all asset references", error))?;
        let rows = statement
            .query_map([], asset_reference_from_row)
            .map_err(|error| sqlite_error("read all asset references", error))?;
        let mut references = Vec::new();
        for row in rows {
            references.push(row.map_err(|error| sqlite_error("read asset reference", error))?);
        }
        Ok(references)
    }

    fn insert_asset_reference(&mut self, reference: &ProjectAssetReference) -> CoreResult<()> {
        reference.validate()?;
        let purpose = encode_token(&reference.purpose, "asset reference purpose")?;
        let scope = encode_token(&reference.access_scope, "asset access scope")?;
        self.transaction
            .execute(
                "INSERT INTO content_asset_references (
                    reference_id, workspace_id, project_id, asset_id, content_hash, purpose,
                    access_scope, owner_project_id, attached_by, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    reference.reference_id.as_str(),
                    reference.workspace_id.as_str(),
                    reference.project_id.as_str(),
                    reference.asset_id.as_str(),
                    reference.content_hash.as_str(),
                    purpose.as_str(),
                    scope.as_str(),
                    reference.owner_project_id.as_ref().map(ProjectId::as_str),
                    reference.attached_by.as_str(),
                    reference.created_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert asset reference", error))?;
        Ok(())
    }

    fn delete_asset_reference(&mut self, reference_id: &str) -> CoreResult<bool> {
        let changed = self
            .transaction
            .execute(
                "DELETE FROM content_asset_references WHERE reference_id = ?1",
                params![reference_id],
            )
            .map_err(|error| sqlite_error("delete asset reference", error))?;
        Ok(changed > 0)
    }

    fn get_asset_reference_request(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        actor_id: &str,
        request_key: &str,
    ) -> CoreResult<Option<StoredAssetReferenceRequest>> {
        self.transaction
            .query_row(
                "SELECT workspace_id, project_id, actor_id, request_key, request_digest,
                        reference_json, created_at_ms
                 FROM content_asset_reference_requests
                 WHERE workspace_id = ?1 AND project_id = ?2 AND actor_id = ?3
                   AND request_key = ?4",
                params![
                    workspace_id.as_str(),
                    project_id.as_str(),
                    actor_id,
                    request_key
                ],
                |row| {
                    let workspace_id = parse_stored_id::<WorkspaceId>(row.get(0)?, 0)?;
                    let project_id = parse_stored_id::<ProjectId>(row.get(1)?, 1)?;
                    let actor_id: String = row.get(2)?;
                    let request_key: String = row.get(3)?;
                    let request_digest = parse_stored_hash(row.get(4)?, 4)?;
                    let reference: ProjectAssetReference = parse_stored_json(row.get(5)?, 5)?;
                    let created_at_ms: i64 = row.get(6)?;
                    Ok(StoredAssetReferenceRequest {
                        workspace_id,
                        project_id,
                        actor_id,
                        request_key,
                        request_digest,
                        reference,
                        created_at_ms,
                    })
                },
            )
            .optional()
            .map_err(|error| sqlite_error("read asset reference request", error))
    }

    fn insert_asset_reference_request(
        &mut self,
        request: &StoredAssetReferenceRequest,
    ) -> CoreResult<()> {
        let reference_json = encode_json(&request.reference, "asset reference")?;
        self.transaction
            .execute(
                "INSERT INTO content_asset_reference_requests (
                    workspace_id, project_id, actor_id, request_key, request_digest,
                    reference_json, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    request.workspace_id.as_str(),
                    request.project_id.as_str(),
                    request.actor_id.as_str(),
                    request.request_key.as_str(),
                    request.request_digest.as_str(),
                    reference_json.as_str(),
                    request.created_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert asset reference request", error))?;
        Ok(())
    }

    fn get_component_pack(
        &mut self,
        pack_id: &PackId,
        version: &str,
    ) -> CoreResult<Option<RegisteredComponentPack>> {
        self.transaction
            .query_row(
                "SELECT pack_id, version, content_hash, manifest_json, review_ref, registered_at_ms,
                    lifecycle_state, lifecycle_updated_at_ms
                 FROM content_component_packs
                 WHERE pack_id = ?1 AND version = ?2",
                params![pack_id.as_str(), version],
                component_pack_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read component pack", error))
    }

    fn list_component_packs(&mut self) -> CoreResult<Vec<RegisteredComponentPack>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT pack_id, version, content_hash, manifest_json, review_ref, registered_at_ms,
                    lifecycle_state, lifecycle_updated_at_ms
                 FROM content_component_packs
                 ORDER BY registered_at_ms, pack_id, version",
            )
            .map_err(|error| sqlite_error("prepare component pack list", error))?;
        let rows = statement
            .query_map([], component_pack_from_row)
            .map_err(|error| sqlite_error("query component pack list", error))?;
        let mut packs = Vec::new();
        for row in rows {
            packs.push(row.map_err(|error| sqlite_error("read component pack row", error))?);
        }
        Ok(packs)
    }

    fn insert_component_pack(&mut self, pack: &RegisteredComponentPack) -> CoreResult<()> {
        pack.validate()?;
        let manifest_json = encode_json(&pack.manifest, "component pack manifest")?;
        self.transaction
            .execute(
                "INSERT INTO content_component_packs (
                    pack_id, version, content_hash, manifest_json, review_ref, registered_at_ms,
                    lifecycle_state, lifecycle_updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    pack.manifest.pack_id.as_str(),
                    pack.manifest.version.as_str(),
                    pack.content_hash.as_str(),
                    manifest_json.as_str(),
                    pack.review_ref.as_str(),
                    pack.registered_at_ms,
                    pack.lifecycle_state.as_str(),
                    pack.lifecycle_updated_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert component pack", error))?;
        Ok(())
    }

    fn update_component_pack_lifecycle(
        &mut self,
        pack: &RegisteredComponentPack,
    ) -> CoreResult<()> {
        pack.validate()?;
        let updated = self
            .transaction
            .execute(
                "UPDATE content_component_packs
                 SET lifecycle_state = ?1, lifecycle_updated_at_ms = ?2
                 WHERE pack_id = ?3 AND version = ?4",
                params![
                    pack.lifecycle_state.as_str(),
                    pack.lifecycle_updated_at_ms,
                    pack.manifest.pack_id.as_str(),
                    pack.manifest.version.as_str(),
                ],
            )
            .map_err(|error| sqlite_error("update component pack lifecycle", error))?;
        if updated == 0 {
            return Err(autov_contracts::error::CoreError::not_found(format!(
                "component pack {}@{} is not registered",
                pack.manifest.pack_id, pack.manifest.version
            )));
        }
        Ok(())
    }

    fn get_host_skill(
        &mut self,
        skill_id: &str,
        version: &str,
    ) -> CoreResult<Option<HostSkillInstallRecord>> {
        self.transaction
            .query_row(
                "SELECT skill_id, version, content_hash, license_identifier, license_notice,
                    sbom_hash, lifecycle_state, installed_at_ms, updated_at_ms
                 FROM content_host_skills
                 WHERE skill_id = ?1 AND version = ?2",
                params![skill_id, version],
                host_skill_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read host skill", error))
    }

    fn list_host_skills(&mut self) -> CoreResult<Vec<HostSkillInstallRecord>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT skill_id, version, content_hash, license_identifier, license_notice,
                    sbom_hash, lifecycle_state, installed_at_ms, updated_at_ms
                 FROM content_host_skills
                 ORDER BY installed_at_ms, skill_id, version",
            )
            .map_err(|error| sqlite_error("prepare host skill list", error))?;
        let rows = statement
            .query_map([], host_skill_from_row)
            .map_err(|error| sqlite_error("query host skill list", error))?;
        let mut skills = Vec::new();
        for row in rows {
            skills.push(row.map_err(|error| sqlite_error("read host skill row", error))?);
        }
        Ok(skills)
    }

    fn insert_host_skill(&mut self, skill: &HostSkillInstallRecord) -> CoreResult<()> {
        skill.validate()?;
        self.transaction
            .execute(
                "INSERT INTO content_host_skills (
                    skill_id, version, content_hash, license_identifier, license_notice,
                    sbom_hash, lifecycle_state, installed_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    skill.skill_id.as_str(),
                    skill.version.as_str(),
                    skill.content_hash.as_str(),
                    skill.supply_chain.license_identifier.as_str(),
                    skill.supply_chain.license_notice.as_deref(),
                    skill.supply_chain.sbom_hash.as_str(),
                    skill.state.as_str(),
                    skill.installed_at_ms,
                    skill.updated_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert host skill", error))?;
        Ok(())
    }

    fn update_host_skill_lifecycle(&mut self, skill: &HostSkillInstallRecord) -> CoreResult<()> {
        skill.validate()?;
        let updated = self
            .transaction
            .execute(
                "UPDATE content_host_skills
                 SET lifecycle_state = ?1, updated_at_ms = ?2
                 WHERE skill_id = ?3 AND version = ?4",
                params![
                    skill.state.as_str(),
                    skill.updated_at_ms,
                    skill.skill_id.as_str(),
                    skill.version.as_str(),
                ],
            )
            .map_err(|error| sqlite_error("update host skill lifecycle", error))?;
        if updated == 0 {
            return Err(autov_contracts::error::CoreError::not_found(format!(
                "host skill {}@{} is not installed",
                skill.skill_id, skill.version
            )));
        }
        Ok(())
    }

    fn get_pack_document(
        &mut self,
        kind: PackDocumentKind,
        pack_id: &PackId,
        version: &str,
    ) -> CoreResult<Option<RegisteredPackDocument>> {
        self.transaction
            .query_row(
                "SELECT pack_kind, pack_id, version, content_hash, document_json, review_ref, registered_at_ms
                 FROM content_pack_documents
                 WHERE pack_kind = ?1 AND pack_id = ?2 AND version = ?3",
                params![kind.as_str(), pack_id.as_str(), version],
                pack_document_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read pack document", error))
    }

    fn list_pack_documents(
        &mut self,
        kind: PackDocumentKind,
    ) -> CoreResult<Vec<RegisteredPackDocument>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT pack_kind, pack_id, version, content_hash, document_json, review_ref, registered_at_ms
                 FROM content_pack_documents
                 WHERE pack_kind = ?1
                 ORDER BY registered_at_ms, pack_id, version",
            )
            .map_err(|error| sqlite_error("prepare pack document list", error))?;
        let rows = statement
            .query_map(params![kind.as_str()], pack_document_from_row)
            .map_err(|error| sqlite_error("query pack document list", error))?;
        let mut documents = Vec::new();
        for row in rows {
            documents.push(row.map_err(|error| sqlite_error("read pack document row", error))?);
        }
        Ok(documents)
    }

    fn insert_pack_document(&mut self, document: &RegisteredPackDocument) -> CoreResult<()> {
        document.validate()?;
        self.transaction
            .execute(
                "INSERT INTO content_pack_documents (
                    pack_kind, pack_id, version, content_hash, document_json, review_ref, registered_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    document.kind.as_str(),
                    document.pack_id.as_str(),
                    document.version.as_str(),
                    document.content_hash.as_str(),
                    document.manifest_json.as_str(),
                    document.review_ref.as_str(),
                    document.registered_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert pack document", error))?;
        Ok(())
    }

    fn get_representation(
        &mut self,
        representation_id: &str,
    ) -> CoreResult<Option<Representation>> {
        let representation = self
            .transaction
            .query_row(
                "SELECT representation_id, asset_id, artifact_id, content_hash, purpose,
                        representation_kind, media_type, created_at_ms
                 FROM content_representations
                 WHERE representation_id = ?1",
                params![representation_id],
                representation_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read representation", error))?;
        if let Some(representation) = &representation {
            representation.validate()?;
        }
        Ok(representation)
    }

    fn list_representations(&mut self, asset_id: &AssetId) -> CoreResult<Vec<Representation>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT representation_id, asset_id, artifact_id, content_hash, purpose,
                        representation_kind, media_type, created_at_ms
                 FROM content_representations
                 WHERE asset_id = ?1
                 ORDER BY created_at_ms, representation_id",
            )
            .map_err(|error| sqlite_error("prepare representation list", error))?;
        let rows = statement
            .query_map(params![asset_id.as_str()], representation_from_row)
            .map_err(|error| sqlite_error("query representation list", error))?;
        let mut representations = Vec::new();
        for row in rows {
            let representation =
                row.map_err(|error| sqlite_error("read representation row", error))?;
            representation.validate()?;
            representations.push(representation);
        }
        Ok(representations)
    }

    fn insert_representation(&mut self, representation: &Representation) -> CoreResult<()> {
        representation.validate()?;
        let kind = encode_token(&representation.representation_kind, "representation kind")?;
        self.transaction
            .execute(
                "INSERT INTO content_representations (
                    representation_id, asset_id, artifact_id, content_hash, purpose,
                    representation_kind, media_type, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    representation.representation_id.as_str(),
                    representation.asset_id.as_str(),
                    representation.artifact_id.as_ref().map(ArtifactId::as_str),
                    representation.content_hash.as_str(),
                    representation.purpose.as_str(),
                    kind.as_str(),
                    representation.media_type.as_str(),
                    representation.created_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert representation", error))?;
        Ok(())
    }

    fn list_asset_usages(&mut self, asset_id: &AssetId) -> CoreResult<Vec<AssetUsage>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT usage_id, asset_id, content_hash, representation_id, purpose,
                        project_id, revision_id, created_at_ms
                 FROM content_asset_usages
                 WHERE asset_id = ?1
                 ORDER BY created_at_ms, usage_id",
            )
            .map_err(|error| sqlite_error("prepare asset usage list", error))?;
        let rows = statement
            .query_map(params![asset_id.as_str()], asset_usage_from_row)
            .map_err(|error| sqlite_error("query asset usage list", error))?;
        let mut usages = Vec::new();
        for row in rows {
            let usage = row.map_err(|error| sqlite_error("read asset usage row", error))?;
            usage.validate()?;
            usages.push(usage);
        }
        Ok(usages)
    }

    fn insert_asset_usage(&mut self, usage: &AssetUsage) -> CoreResult<()> {
        usage.validate()?;
        self.transaction
            .execute(
                "INSERT INTO content_asset_usages (
                    usage_id, asset_id, content_hash, representation_id, purpose,
                    project_id, revision_id, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    usage.usage_id.as_str(),
                    usage.asset_id.as_str(),
                    usage.content_hash.as_str(),
                    usage.representation_id.as_deref(),
                    usage.purpose.as_str(),
                    usage.project_id.as_ref().map(ProjectId::as_str),
                    usage.revision_id.as_ref().map(RevisionId::as_str),
                    usage.created_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert asset usage", error))?;
        Ok(())
    }

    fn list_asset_relations(&mut self, asset_id: &AssetId) -> CoreResult<Vec<AssetRelation>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT relation_id, from_asset_id, from_content_hash, to_asset_id,
                        to_content_hash, relation_kind, project_id, revision_id, created_at_ms
                 FROM content_asset_relations
                 WHERE from_asset_id = ?1 OR to_asset_id = ?1
                 ORDER BY created_at_ms, relation_id",
            )
            .map_err(|error| sqlite_error("prepare asset relation list", error))?;
        let rows = statement
            .query_map(params![asset_id.as_str()], asset_relation_from_row)
            .map_err(|error| sqlite_error("query asset relation list", error))?;
        let mut relations = Vec::new();
        for row in rows {
            let relation = row.map_err(|error| sqlite_error("read asset relation row", error))?;
            relation.validate()?;
            relations.push(relation);
        }
        Ok(relations)
    }

    fn insert_asset_relation(&mut self, relation: &AssetRelation) -> CoreResult<()> {
        relation.validate()?;
        let kind = encode_token(&relation.relation_kind, "asset relation kind")?;
        self.transaction
            .execute(
                "INSERT INTO content_asset_relations (
                    relation_id, from_asset_id, from_content_hash, to_asset_id,
                    to_content_hash, relation_kind, project_id, revision_id, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    relation.relation_id.as_str(),
                    relation.from_asset_id.as_str(),
                    relation.from_content_hash.as_str(),
                    relation.to_asset_id.as_str(),
                    relation.to_content_hash.as_str(),
                    kind.as_str(),
                    relation.project_id.as_ref().map(ProjectId::as_str),
                    relation.revision_id.as_ref().map(RevisionId::as_str),
                    relation.created_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert asset relation", error))?;
        Ok(())
    }

    fn get_import_session(
        &mut self,
        import_id: &ImportSessionId,
    ) -> CoreResult<Option<ImportSession>> {
        let session = self
            .transaction
            .query_row(
                "SELECT import_id, job_id, plan_id, source_kind, source_name, purpose, state,
                        asset_id, content_hash, media_type, byte_len, error, created_at_ms,
                        closed_at_ms
                 FROM content_import_sessions
                 WHERE import_id = ?1",
                params![import_id.as_str()],
                import_session_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read import session", error))?;
        if let Some(session) = &session {
            session.validate()?;
        }
        Ok(session)
    }

    fn get_latest_import_session_for_job(
        &mut self,
        job_id: &JobId,
    ) -> CoreResult<Option<ImportSession>> {
        let session = self
            .transaction
            .query_row(
                "SELECT import_id, job_id, plan_id, source_kind, source_name, purpose, state,
                        asset_id, content_hash, media_type, byte_len, error, created_at_ms,
                        closed_at_ms
                 FROM content_import_sessions
                 WHERE job_id = ?1
                 ORDER BY created_at_ms DESC, import_id DESC
                 LIMIT 1",
                params![job_id.as_str()],
                import_session_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read latest import session", error))?;
        if let Some(session) = &session {
            session.validate()?;
        }
        Ok(session)
    }

    fn insert_import_session(&mut self, session: &ImportSession) -> CoreResult<()> {
        session.validate()?;
        let source_kind = encode_token(&session.source_kind, "import source kind")?;
        let purpose = encode_token(&session.purpose, "import purpose")?;
        let state = encode_token(&session.state, "import session state")?;
        self.transaction
            .execute(
                "INSERT INTO content_import_sessions (
                    import_id, job_id, plan_id, source_kind, source_name, purpose, state,
                    asset_id, content_hash, media_type, byte_len, error, created_at_ms,
                    closed_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                params![
                    session.import_id.as_str(),
                    session.job_id.as_str(),
                    session.plan_id.as_str(),
                    source_kind.as_str(),
                    session.source_name.as_str(),
                    purpose.as_str(),
                    state.as_str(),
                    session.asset_id.as_ref().map(AssetId::as_str),
                    session.content_hash.as_ref().map(ContentHash::as_str),
                    session.media_type.as_deref(),
                    session
                        .byte_len
                        .map(|value| to_sql_unsigned(value, "import byte_len"))
                        .transpose()?,
                    session.error.as_deref(),
                    session.created_at_ms,
                    session.closed_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert import session", error))?;
        Ok(())
    }

    fn update_import_session(&mut self, session: &ImportSession) -> CoreResult<()> {
        session.validate()?;
        let source_kind = encode_token(&session.source_kind, "import source kind")?;
        let purpose = encode_token(&session.purpose, "import purpose")?;
        let state = encode_token(&session.state, "import session state")?;
        self.transaction
            .execute(
                "UPDATE content_import_sessions
                 SET job_id = ?2, plan_id = ?3, source_kind = ?4, source_name = ?5,
                     purpose = ?6, state = ?7, asset_id = ?8, content_hash = ?9,
                     media_type = ?10, byte_len = ?11, error = ?12, created_at_ms = ?13,
                     closed_at_ms = ?14
                 WHERE import_id = ?1",
                params![
                    session.import_id.as_str(),
                    session.job_id.as_str(),
                    session.plan_id.as_str(),
                    source_kind.as_str(),
                    session.source_name.as_str(),
                    purpose.as_str(),
                    state.as_str(),
                    session.asset_id.as_ref().map(AssetId::as_str),
                    session.content_hash.as_ref().map(ContentHash::as_str),
                    session.media_type.as_deref(),
                    session
                        .byte_len
                        .map(|value| to_sql_unsigned(value, "import byte_len"))
                        .transpose()?,
                    session.error.as_deref(),
                    session.created_at_ms,
                    session.closed_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("update import session", error))?;
        Ok(())
    }

    fn get_import_report(&mut self, job_id: &JobId) -> CoreResult<Option<ImportReport>> {
        let report = self
            .transaction
            .query_row(
                "SELECT report_json FROM content_import_reports WHERE job_id = ?1",
                params![job_id.as_str()],
                |row| parse_stored_json::<ImportReport>(row.get(0)?, 0),
            )
            .optional()
            .map_err(|error| sqlite_error("read import report", error))?;
        if let Some(report) = &report {
            report.validate()?;
        }
        Ok(report)
    }

    fn get_import_report_by_import_id(
        &mut self,
        import_id: &ImportSessionId,
    ) -> CoreResult<Option<ImportReport>> {
        let report = self
            .transaction
            .query_row(
                "SELECT report_json FROM content_import_reports WHERE import_id = ?1",
                params![import_id.as_str()],
                |row| parse_stored_json::<ImportReport>(row.get(0)?, 0),
            )
            .optional()
            .map_err(|error| sqlite_error("read import report by import id", error))?;
        if let Some(report) = &report {
            report.validate()?;
        }
        Ok(report)
    }

    fn insert_import_report(&mut self, report: &ImportReport) -> CoreResult<()> {
        report.validate()?;
        let report_json = encode_json(report, "import report")?;
        self.transaction
            .execute(
                "INSERT INTO content_import_reports (
                    job_id, import_id, plan_id, report_json, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    report.job_id.as_str(),
                    report.import_id.as_str(),
                    report.plan_id.as_str(),
                    report_json.as_str(),
                    report.created_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert import report", error))?;
        Ok(())
    }

    fn get_artifact(&mut self, artifact_id: &ArtifactId) -> CoreResult<Option<Artifact>> {
        let artifact = self
            .transaction
            .query_row(
                "SELECT artifact_id, content_hash, media_type, byte_len, kind, created_at_ms
                 FROM content_artifacts
                 WHERE artifact_id = ?1",
                params![artifact_id.as_str()],
                artifact_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read artifact", error))?;
        if let Some(artifact) = &artifact {
            ensure_non_empty_media_type(&artifact.media_type)?;
        }
        Ok(artifact)
    }

    fn insert_artifact(&mut self, artifact: &Artifact) -> CoreResult<()> {
        ensure_non_empty_media_type(&artifact.media_type)?;
        let kind = encode_token(&artifact.kind, "artifact kind")?;
        self.transaction
            .execute(
                "INSERT INTO content_artifacts (
                    artifact_id, content_hash, media_type, byte_len, kind, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    artifact.artifact_id.as_str(),
                    artifact.content_hash.as_str(),
                    artifact.media_type.as_str(),
                    to_sql_unsigned(artifact.byte_len, "byte_len")?,
                    kind.as_str(),
                    artifact.created_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert artifact", error))?;
        Ok(())
    }

    fn get_knowledge_entry(
        &mut self,
        knowledge_id: &KnowledgeEntryId,
    ) -> CoreResult<Option<KnowledgeEntry>> {
        let entry = self
            .transaction
            .query_row(
                "SELECT knowledge_id, kind, scope, project_id, source_ref, source_hash, locator,
                        version, status, applicability_json, rights_ref, review_ref, title, body,
                        tags_json, keywords_json, created_at_ms, updated_at_ms, trust_tier
                 FROM content_knowledge_entries
                 WHERE knowledge_id = ?1",
                params![knowledge_id.as_str()],
                knowledge_entry_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read knowledge entry", error))?;
        if let Some(entry) = &entry {
            entry.validate()?;
        }
        Ok(entry)
    }

    fn search_knowledge_entries(
        &mut self,
        project_id: Option<&ProjectId>,
        query: Option<&str>,
        reference: Option<&str>,
    ) -> CoreResult<Vec<KnowledgeEntry>> {
        let revoked = encode_token(&KnowledgeStatus::Revoked, "knowledge status")?;
        let stale = encode_token(&KnowledgeStatus::Stale, "knowledge status")?;
        let mut sql = String::from(
            "SELECT knowledge_id, kind, scope, project_id, source_ref, source_hash, locator,
                    version, status, applicability_json, rights_ref, review_ref, title, body,
                    tags_json, keywords_json, created_at_ms, updated_at_ms, trust_tier
             FROM content_knowledge_entries
             WHERE status NOT IN (?, ?)",
        );
        let mut parameters = vec![SqlValue::Text(revoked), SqlValue::Text(stale)];
        match project_id {
            Some(project_id) => {
                sql.push_str(" AND (project_id IS NULL OR project_id = ?)");
                parameters.push(SqlValue::Text(project_id.as_str().to_owned()));
            }
            None => sql.push_str(" AND project_id IS NULL"),
        }
        if let Some(query) = query {
            sql.push_str(" AND instr(search_text, ?) > 0");
            parameters.push(SqlValue::Text(query.to_lowercase()));
        }
        if let Some(reference) = reference {
            sql.push_str(" AND (knowledge_id = ? OR source_ref = ?)");
            parameters.push(SqlValue::Text(reference.to_owned()));
            parameters.push(SqlValue::Text(reference.to_owned()));
        }
        sql.push_str(" ORDER BY knowledge_id");
        let mut statement = self
            .transaction
            .prepare(&sql)
            .map_err(|error| sqlite_error("prepare knowledge search", error))?;
        let rows = statement
            .query_map(
                rusqlite::params_from_iter(parameters.iter()),
                knowledge_entry_from_row,
            )
            .map_err(|error| sqlite_error("query knowledge entries", error))?;
        let mut entries = Vec::new();
        for row in rows {
            let entry = row.map_err(|error| sqlite_error("read knowledge entry row", error))?;
            entry.validate()?;
            entries.push(entry);
        }
        Ok(entries)
    }

    fn list_all_knowledge_entries(&mut self) -> CoreResult<Vec<KnowledgeEntry>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT knowledge_id, kind, scope, project_id, source_ref, source_hash, locator,
                        version, status, applicability_json, rights_ref, review_ref, title, body,
                        tags_json, keywords_json, created_at_ms, updated_at_ms, trust_tier
                 FROM content_knowledge_entries
                 ORDER BY knowledge_id",
            )
            .map_err(|error| sqlite_error("prepare knowledge entry list", error))?;
        let rows = statement
            .query_map([], knowledge_entry_from_row)
            .map_err(|error| sqlite_error("query knowledge entries", error))?;
        let mut entries = Vec::new();
        for row in rows {
            let entry = row.map_err(|error| sqlite_error("read knowledge entry row", error))?;
            entry.validate()?;
            entries.push(entry);
        }
        Ok(entries)
    }

    fn insert_knowledge_entry(&mut self, entry: &KnowledgeEntry) -> CoreResult<()> {
        entry.validate()?;
        let (kind, scope, status) = knowledge_tokens(entry)?;
        let applicability_json = encode_json(&entry.applicability, "knowledge applicability")?;
        let tags_json = encode_json(&entry.tags, "knowledge tags")?;
        let keywords_json = encode_json(&entry.keywords, "knowledge keywords")?;
        self.transaction
            .execute(
                "INSERT INTO content_knowledge_entries (
                    knowledge_id, kind, scope, project_id, source_ref, source_hash, locator,
                    version, status, applicability_json, rights_ref, review_ref, title, body,
                    tags_json, keywords_json, search_text, created_at_ms, updated_at_ms, trust_tier
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                    ?17, ?18, ?19, ?20
                 )",
                params![
                    entry.knowledge_id.as_str(),
                    kind.as_str(),
                    scope.as_str(),
                    entry.project_id.as_ref().map(ProjectId::as_str),
                    entry.source_ref.as_str(),
                    entry.source_hash.as_str(),
                    entry.locator.as_str(),
                    to_sql_unsigned(u64::from(entry.version), "knowledge version")?,
                    status.as_str(),
                    applicability_json.as_str(),
                    entry.rights_ref.as_str(),
                    entry.review_ref.as_deref(),
                    entry.title.as_str(),
                    entry.body.as_str(),
                    tags_json.as_str(),
                    keywords_json.as_str(),
                    entry.search_text(),
                    entry.created_at_ms,
                    entry.updated_at_ms,
                    entry.trust_tier.as_str(),
                ],
            )
            .map_err(|error| sqlite_error("insert knowledge entry", error))?;
        Ok(())
    }

    fn update_knowledge_entry(&mut self, entry: &KnowledgeEntry) -> CoreResult<()> {
        entry.validate()?;
        let (kind, scope, status) = knowledge_tokens(entry)?;
        let applicability_json = encode_json(&entry.applicability, "knowledge applicability")?;
        let tags_json = encode_json(&entry.tags, "knowledge tags")?;
        let keywords_json = encode_json(&entry.keywords, "knowledge keywords")?;
        let updated = self
            .transaction
            .execute(
                "UPDATE content_knowledge_entries
                 SET kind = ?2, scope = ?3, project_id = ?4, source_ref = ?5,
                     source_hash = ?6, locator = ?7, version = ?8, status = ?9,
                     applicability_json = ?10, rights_ref = ?11, review_ref = ?12,
                     title = ?13, body = ?14, tags_json = ?15, keywords_json = ?16,
                     search_text = ?17, created_at_ms = ?18, updated_at_ms = ?19,
                     trust_tier = ?20
                 WHERE knowledge_id = ?1",
                params![
                    entry.knowledge_id.as_str(),
                    kind.as_str(),
                    scope.as_str(),
                    entry.project_id.as_ref().map(ProjectId::as_str),
                    entry.source_ref.as_str(),
                    entry.source_hash.as_str(),
                    entry.locator.as_str(),
                    to_sql_unsigned(u64::from(entry.version), "knowledge version")?,
                    status.as_str(),
                    applicability_json.as_str(),
                    entry.rights_ref.as_str(),
                    entry.review_ref.as_deref(),
                    entry.title.as_str(),
                    entry.body.as_str(),
                    tags_json.as_str(),
                    keywords_json.as_str(),
                    entry.search_text(),
                    entry.created_at_ms,
                    entry.updated_at_ms,
                    entry.trust_tier.as_str(),
                ],
            )
            .map_err(|error| sqlite_error("update knowledge entry", error))?;
        if updated != 1 {
            return Err(missing_record(format!(
                "knowledge entry {}",
                entry.knowledge_id
            )));
        }
        Ok(())
    }

    fn list_artifacts(&mut self) -> CoreResult<Vec<Artifact>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT artifact_id, content_hash, media_type, byte_len, kind, created_at_ms
                 FROM content_artifacts
                 ORDER BY created_at_ms, artifact_id",
            )
            .map_err(|error| sqlite_error("prepare artifact list", error))?;
        let rows = statement
            .query_map([], artifact_from_row)
            .map_err(|error| sqlite_error("query artifact list", error))?;
        let mut artifacts = Vec::new();
        for row in rows {
            let artifact = row.map_err(|error| sqlite_error("read artifact row", error))?;
            ensure_non_empty_media_type(&artifact.media_type)?;
            artifacts.push(artifact);
        }
        Ok(artifacts)
    }

    fn list_all_representations(&mut self) -> CoreResult<Vec<Representation>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT representation_id, asset_id, artifact_id, content_hash, purpose,
                        representation_kind, media_type, created_at_ms
                 FROM content_representations
                 ORDER BY created_at_ms, representation_id",
            )
            .map_err(|error| sqlite_error("prepare representation list", error))?;
        let rows = statement
            .query_map([], representation_from_row)
            .map_err(|error| sqlite_error("query representation list", error))?;
        let mut representations = Vec::new();
        for row in rows {
            let representation =
                row.map_err(|error| sqlite_error("read representation row", error))?;
            representation.validate()?;
            representations.push(representation);
        }
        Ok(representations)
    }

    fn delete_representation(&mut self, representation_id: &str) -> CoreResult<bool> {
        let updated = self
            .transaction
            .execute(
                "DELETE FROM content_representations WHERE representation_id = ?1",
                params![representation_id],
            )
            .map_err(|error| sqlite_error("delete representation", error))?;
        Ok(updated == 1)
    }

    fn delete_artifact(&mut self, artifact_id: &ArtifactId) -> CoreResult<bool> {
        let updated = self
            .transaction
            .execute(
                "DELETE FROM content_artifacts WHERE artifact_id = ?1",
                params![artifact_id.as_str()],
            )
            .map_err(|error| sqlite_error("delete artifact", error))?;
        Ok(updated == 1)
    }

    fn get_retention_root(
        &mut self,
        target: &RetentionTarget,
        kind: RetentionRootKind,
    ) -> CoreResult<Option<ContentRetentionRoot>> {
        let kind = encode_token(&kind, "retention root kind")?;
        let root = self
            .transaction
            .query_row(
                "SELECT target_kind, target_id, root_kind, reason, created_by, created_at_ms
                 FROM content_retention_roots
                 WHERE target_kind = ?1 AND target_id = ?2 AND root_kind = ?3",
                params![target.kind_label(), target.target_id(), kind.as_str()],
                retention_root_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read retention root", error))?;
        if let Some(root) = &root {
            root.validate()?;
        }
        Ok(root)
    }

    fn list_retention_roots(&mut self) -> CoreResult<Vec<ContentRetentionRoot>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT target_kind, target_id, root_kind, reason, created_by, created_at_ms
                 FROM content_retention_roots
                 ORDER BY target_kind, target_id, root_kind",
            )
            .map_err(|error| sqlite_error("prepare retention root list", error))?;
        let rows = statement
            .query_map([], retention_root_from_row)
            .map_err(|error| sqlite_error("query retention roots", error))?;
        let mut roots = Vec::new();
        for row in rows {
            let root = row.map_err(|error| sqlite_error("read retention root row", error))?;
            root.validate()?;
            roots.push(root);
        }
        Ok(roots)
    }

    fn insert_retention_root(&mut self, root: &ContentRetentionRoot) -> CoreResult<()> {
        root.validate()?;
        let kind = encode_token(&root.kind, "retention root kind")?;
        self.transaction
            .execute(
                "INSERT INTO content_retention_roots (
                    target_kind, target_id, root_kind, reason, created_by, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    root.target.kind_label(),
                    root.target.target_id(),
                    kind.as_str(),
                    root.reason.as_str(),
                    root.created_by.as_str(),
                    root.created_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert retention root", error))?;
        Ok(())
    }

    fn delete_retention_root(
        &mut self,
        target: &RetentionTarget,
        kind: RetentionRootKind,
    ) -> CoreResult<bool> {
        let kind = encode_token(&kind, "retention root kind")?;
        let updated = self
            .transaction
            .execute(
                "DELETE FROM content_retention_roots
                 WHERE target_kind = ?1 AND target_id = ?2 AND root_kind = ?3",
                params![target.kind_label(), target.target_id(), kind.as_str()],
            )
            .map_err(|error| sqlite_error("delete retention root", error))?;
        Ok(updated == 1)
    }
}

impl PlanRepository for SqliteRepositories<'_, '_> {
    fn get_plan(&mut self, plan_id: &PlanId) -> CoreResult<Option<PlanEnvelope>> {
        let plan = self
            .transaction
            .query_row(
                "SELECT plan_json FROM plan_plans WHERE plan_id = ?1",
                params![plan_id.as_str()],
                |row| parse_stored_json::<PlanEnvelope>(row.get(0)?, 0),
            )
            .optional()
            .map_err(|error| sqlite_error("read plan", error))?;
        if let Some(plan) = &plan {
            if plan.plan_id.as_str() != plan_id.as_str() {
                return Err(corrupt(format!(
                    "plan row {plan_id} contains a snapshot for plan {}",
                    plan.plan_id
                )));
            }
            plan.contract.validate()?;
            plan.verify_hash()?;
        }
        Ok(plan)
    }

    fn insert_plan(&mut self, plan: &PlanEnvelope) -> CoreResult<()> {
        plan.contract.validate()?;
        plan.verify_hash()?;
        let plan_json = encode_json(plan, "plan envelope")?;
        self.transaction
            .execute(
                "INSERT INTO plan_plans (plan_id, plan_json) VALUES (?1, ?2)",
                params![plan.plan_id.as_str(), plan_json.as_str()],
            )
            .map_err(|error| sqlite_error("insert plan", error))?;
        Ok(())
    }

    fn list_plans(&mut self) -> CoreResult<Vec<PlanEnvelope>> {
        let mut statement = self
            .transaction
            .prepare("SELECT plan_id, plan_json FROM plan_plans ORDER BY plan_id")
            .map_err(|error| sqlite_error("prepare plan list", error))?;
        let rows = statement
            .query_map([], |row| {
                let plan_id: String = row.get(0)?;
                let plan: PlanEnvelope = parse_stored_json(row.get(1)?, 1)?;
                Ok((plan_id, plan))
            })
            .map_err(|error| sqlite_error("query plan list", error))?;
        let mut plans = Vec::new();
        for row in rows {
            let (plan_id, plan) = row.map_err(|error| sqlite_error("read plan row", error))?;
            if plan.plan_id.as_str() != plan_id {
                return Err(corrupt(format!(
                    "plan row {plan_id} contains a snapshot for plan {}",
                    plan.plan_id
                )));
            }
            plan.contract.validate()?;
            plan.verify_hash()?;
            plans.push(plan);
        }
        Ok(plans)
    }

    fn insert_plan_estimate(&mut self, estimate: &PlanEstimate) -> CoreResult<()> {
        estimate.validate()?;
        let estimate_json = encode_json(estimate, "plan estimate")?;
        self.transaction
            .execute(
                "INSERT INTO plan_estimates (
                    estimate_id, plan_id, estimate_json, observed_at_ms
                 ) VALUES (?1, ?2, ?3, ?4)",
                params![
                    estimate.estimate_id.as_str(),
                    estimate.plan_id.as_str(),
                    estimate_json.as_str(),
                    estimate.observed_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert plan estimate", error))?;
        Ok(())
    }

    fn list_plan_estimates(&mut self, plan_id: &PlanId) -> CoreResult<Vec<PlanEstimate>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT plan_id, estimate_json
                 FROM plan_estimates
                 WHERE plan_id = ?1
                 ORDER BY observed_at_ms, estimate_id",
            )
            .map_err(|error| sqlite_error("prepare plan estimate query", error))?;
        let rows = statement
            .query_map(params![plan_id.as_str()], |row| {
                let stored_plan_id: String = row.get(0)?;
                let estimate: PlanEstimate = parse_stored_json(row.get(1)?, 1)?;
                Ok((stored_plan_id, estimate))
            })
            .map_err(|error| sqlite_error("query plan estimates", error))?;
        let mut estimates = Vec::new();
        for row in rows {
            let (stored_plan_id, estimate) =
                row.map_err(|error| sqlite_error("read plan estimate", error))?;
            if estimate.plan_id.as_str() != stored_plan_id {
                return Err(corrupt(format!(
                    "plan estimate {} contains a different plan",
                    estimate.estimate_id
                )));
            }
            estimate.validate()?;
            estimates.push(estimate);
        }
        Ok(estimates)
    }

    fn insert_route_decision(&mut self, decision: &RouteDecision) -> CoreResult<()> {
        decision.validate()?;
        let decision_json = encode_json(decision, "route decision")?;
        self.transaction
            .execute(
                "INSERT INTO plan_route_decisions (
                    decision_id, plan_id, decision_json, observed_at_ms
                 ) VALUES (?1, ?2, ?3, ?4)",
                params![
                    decision.decision_id.as_str(),
                    decision.plan_id.as_str(),
                    decision_json.as_str(),
                    decision.observed_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert route decision", error))?;
        Ok(())
    }

    fn list_route_decisions(&mut self, plan_id: &PlanId) -> CoreResult<Vec<RouteDecision>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT plan_id, decision_json
                 FROM plan_route_decisions
                 WHERE plan_id = ?1
                 ORDER BY observed_at_ms, decision_id",
            )
            .map_err(|error| sqlite_error("prepare route decision query", error))?;
        let rows = statement
            .query_map(params![plan_id.as_str()], |row| {
                let stored_plan_id: String = row.get(0)?;
                let decision: RouteDecision = parse_stored_json(row.get(1)?, 1)?;
                Ok((stored_plan_id, decision))
            })
            .map_err(|error| sqlite_error("query route decisions", error))?;
        let mut decisions = Vec::new();
        for row in rows {
            let (stored_plan_id, decision) =
                row.map_err(|error| sqlite_error("read route decision", error))?;
            if decision.plan_id.as_str() != stored_plan_id {
                return Err(corrupt(format!(
                    "route decision {} contains a different plan",
                    decision.decision_id
                )));
            }
            decision.validate()?;
            decisions.push(decision);
        }
        Ok(decisions)
    }
}

impl JobRepository for SqliteRepositories<'_, '_> {
    fn insert_job(&mut self, job: &Job) -> CoreResult<()> {
        job.validate()?;
        let kind = encode_token(&job.kind, "job kind")?;
        let state = encode_token(&job.state, "job state")?;
        let progress_json = encode_json(&job.progress, "job progress")?;
        self.transaction
            .execute(
                "INSERT INTO job_jobs (
                    job_id, plan_id, plan_hash, kind, state, progress_json, cancel_requested,
                    aggregate_version, created_at_ms, updated_at_ms, terminal_reason
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    job.job_id.as_str(),
                    job.plan_id.as_str(),
                    job.plan_hash.as_str(),
                    kind.as_str(),
                    state.as_str(),
                    progress_json.as_str(),
                    job.cancel_requested,
                    to_sql_unsigned(job.aggregate_version, "aggregate_version")?,
                    job.created_at_ms,
                    job.updated_at_ms,
                    job.terminal_reason.as_deref(),
                ],
            )
            .map_err(|error| sqlite_error("insert job", error))?;
        Ok(())
    }

    fn get_job(&mut self, job_id: &JobId) -> CoreResult<Option<Job>> {
        let job = self
            .transaction
            .query_row(
                "SELECT job_id, plan_id, plan_hash, kind, state, progress_json, cancel_requested,
                        aggregate_version, created_at_ms, updated_at_ms, terminal_reason
                 FROM job_jobs
                 WHERE job_id = ?1",
                params![job_id.as_str()],
                job_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read job", error))?;
        if let Some(job) = &job {
            job.validate()?;
        }
        Ok(job)
    }

    fn list_queued_jobs(&mut self) -> CoreResult<Vec<Job>> {
        let queued = encode_token(&JobState::Queued, "job state")?;
        let mut statement = self
            .transaction
            .prepare(
                "SELECT job_id, plan_id, plan_hash, kind, state, progress_json, cancel_requested,
                        aggregate_version, created_at_ms, updated_at_ms, terminal_reason
                 FROM job_jobs
                 WHERE state = ?1
                 ORDER BY created_at_ms, job_id",
            )
            .map_err(|error| sqlite_error("prepare queued jobs query", error))?;
        let rows = statement
            .query_map(params![queued.as_str()], job_from_row)
            .map_err(|error| sqlite_error("query queued jobs", error))?;
        let mut jobs = Vec::new();
        for row in rows {
            let job = row.map_err(|error| sqlite_error("read queued job", error))?;
            job.validate()?;
            jobs.push(job);
        }
        Ok(jobs)
    }

    fn list_jobs(&mut self) -> CoreResult<Vec<Job>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT job_id, plan_id, plan_hash, kind, state, progress_json, cancel_requested,
                        aggregate_version, created_at_ms, updated_at_ms, terminal_reason
                 FROM job_jobs
                 ORDER BY created_at_ms, job_id",
            )
            .map_err(|error| sqlite_error("prepare job list", error))?;
        let rows = statement
            .query_map([], job_from_row)
            .map_err(|error| sqlite_error("query job list", error))?;
        let mut jobs = Vec::new();
        for row in rows {
            let job = row.map_err(|error| sqlite_error("read job row", error))?;
            job.validate()?;
            jobs.push(job);
        }
        Ok(jobs)
    }

    fn list_attempts_for_job(&mut self, job_id: &JobId) -> CoreResult<Vec<JobNodeAttempt>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT job_id, plan_node_id, attempt_no, state, lease_epoch, lease_ref,
                        checkpoint_ref, result_refs_json, error_json, started_at_ms, ended_at_ms
                 FROM job_attempts
                 WHERE job_id = ?1
                 ORDER BY plan_node_id, attempt_no",
            )
            .map_err(|error| sqlite_error("prepare job attempt list", error))?;
        let rows = statement
            .query_map(params![job_id.as_str()], attempt_from_row)
            .map_err(|error| sqlite_error("query job attempt list", error))?;
        let mut attempts = Vec::new();
        for row in rows {
            let attempt = row.map_err(|error| sqlite_error("read job attempt row", error))?;
            attempt.validate()?;
            attempts.push(attempt);
        }
        Ok(attempts)
    }

    fn insert_remote_operation(&mut self, operation: &RemoteOperation) -> CoreResult<()> {
        operation.validate()?;
        let state = encode_token(&operation.state, "remote operation state")?;
        let error_json = operation
            .error
            .as_ref()
            .map(|error| encode_json(error, "remote operation error"))
            .transpose()?;
        self.transaction
            .execute(
                "INSERT INTO job_remote_operations (
                    operation_id, job_id, plan_node_id, attempt_no, lease_epoch, provider,
                    request_fingerprint, provider_task_id, state, budget_entry_id,
                    created_at_ms, updated_at_ms, resolved_at_ms, error_json
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                params![
                    operation.operation_id,
                    operation.job_id.as_str(),
                    operation.plan_node_id.as_str(),
                    operation.attempt_no,
                    to_sql_unsigned(operation.lease_epoch, "lease_epoch")?,
                    operation.provider,
                    operation.request_fingerprint.as_str(),
                    operation.provider_task_id.as_deref(),
                    state.as_str(),
                    operation.budget_entry_id,
                    operation.created_at_ms,
                    operation.updated_at_ms,
                    operation.resolved_at_ms,
                    error_json.as_deref(),
                ],
            )
            .map_err(|error| sqlite_error("insert remote operation", error))?;
        Ok(())
    }

    fn get_remote_operation(&mut self, operation_id: &str) -> CoreResult<Option<RemoteOperation>> {
        let operation = self
            .transaction
            .query_row(
                "SELECT operation_id, job_id, plan_node_id, attempt_no, lease_epoch, provider,
                        request_fingerprint, provider_task_id, state, budget_entry_id,
                        created_at_ms, updated_at_ms, resolved_at_ms, error_json
                 FROM job_remote_operations
                 WHERE operation_id = ?1",
                params![operation_id],
                remote_operation_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read remote operation", error))?;
        if let Some(operation) = &operation {
            operation.validate()?;
        }
        Ok(operation)
    }

    fn update_remote_operation(&mut self, operation: &RemoteOperation) -> CoreResult<()> {
        operation.validate()?;
        let state = encode_token(&operation.state, "remote operation state")?;
        let error_json = operation
            .error
            .as_ref()
            .map(|error| encode_json(error, "remote operation error"))
            .transpose()?;
        let updated = self
            .transaction
            .execute(
                "UPDATE job_remote_operations
                 SET provider_task_id = ?1,
                     state = ?2,
                     budget_entry_id = ?3,
                     updated_at_ms = ?4,
                     resolved_at_ms = ?5,
                     error_json = ?6
                 WHERE operation_id = ?7",
                params![
                    operation.provider_task_id.as_deref(),
                    state.as_str(),
                    operation.budget_entry_id,
                    operation.updated_at_ms,
                    operation.resolved_at_ms,
                    error_json.as_deref(),
                    operation.operation_id,
                ],
            )
            .map_err(|error| sqlite_error("update remote operation", error))?;
        if updated != 1 {
            return Err(CoreError::not_found(format!(
                "remote operation {} not found",
                operation.operation_id
            )));
        }
        Ok(())
    }

    fn list_remote_operations_for_job(
        &mut self,
        job_id: &JobId,
    ) -> CoreResult<Vec<RemoteOperation>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT operation_id, job_id, plan_node_id, attempt_no, lease_epoch, provider,
                        request_fingerprint, provider_task_id, state, budget_entry_id,
                        created_at_ms, updated_at_ms, resolved_at_ms, error_json
                 FROM job_remote_operations
                 WHERE job_id = ?1
                 ORDER BY created_at_ms, operation_id",
            )
            .map_err(|error| sqlite_error("prepare remote operation list", error))?;
        let rows = statement
            .query_map(params![job_id.as_str()], remote_operation_from_row)
            .map_err(|error| sqlite_error("query remote operation list", error))?;
        let mut operations = Vec::new();
        for row in rows {
            let operation =
                row.map_err(|error| sqlite_error("read remote operation row", error))?;
            operation.validate()?;
            operations.push(operation);
        }
        Ok(operations)
    }

    fn list_unknown_remote_operations(&mut self, limit: usize) -> CoreResult<Vec<RemoteOperation>> {
        let unknown = encode_token(
            &autov_contracts::job::RemoteOperationState::Unknown,
            "remote operation state",
        )?;
        let limit = i64::try_from(limit)
            .map_err(|_| CoreError::invalid_input("remote operation list limit is out of range"))?;
        let mut statement = self
            .transaction
            .prepare(
                "SELECT operation_id, job_id, plan_node_id, attempt_no, lease_epoch, provider,
                        request_fingerprint, provider_task_id, state, budget_entry_id,
                        created_at_ms, updated_at_ms, resolved_at_ms, error_json
                 FROM job_remote_operations
                 WHERE state = ?1
                 ORDER BY updated_at_ms, operation_id
                 LIMIT ?2",
            )
            .map_err(|error| sqlite_error("prepare unknown remote operation list", error))?;
        let rows = statement
            .query_map(params![unknown.as_str(), limit], remote_operation_from_row)
            .map_err(|error| sqlite_error("query unknown remote operation list", error))?;
        let mut operations = Vec::new();
        for row in rows {
            let operation =
                row.map_err(|error| sqlite_error("read unknown remote operation row", error))?;
            operation.validate()?;
            operations.push(operation);
        }
        Ok(operations)
    }

    fn list_expired_active_leases(&mut self, now_ms: i64) -> CoreResult<Vec<Lease>> {
        let running_attempt = encode_token(&AttemptState::Running, "attempt state")?;
        let running_job = encode_token(&JobState::Running, "job state")?;
        let cancelling_job = encode_token(&JobState::Cancelling, "job state")?;
        let mut statement = self
            .transaction
            .prepare(
                "SELECT l.lease_id, l.job_id, l.plan_node_id, l.attempt_no, l.lease_epoch,
                        l.expires_at_ms
                 FROM job_leases l
                 JOIN job_attempts a
                   ON a.job_id = l.job_id
                  AND a.plan_node_id = l.plan_node_id
                  AND a.attempt_no = l.attempt_no
                 JOIN job_jobs j ON j.job_id = l.job_id
                 WHERE l.expires_at_ms < ?1
                   AND a.state = ?2
                   AND j.state IN (?3, ?4)
                   AND NOT EXISTS (
                       SELECT 1 FROM job_leases newer
                       WHERE newer.job_id = l.job_id
                         AND newer.plan_node_id = l.plan_node_id
                         AND (
                             newer.lease_epoch > l.lease_epoch
                             OR (
                                 newer.lease_epoch = l.lease_epoch
                                 AND newer.attempt_no > l.attempt_no
                             )
                         )
                   )
                 ORDER BY l.job_id, l.plan_node_id",
            )
            .map_err(|error| sqlite_error("prepare expired leases query", error))?;
        let rows = statement
            .query_map(
                params![
                    now_ms,
                    running_attempt.as_str(),
                    running_job.as_str(),
                    cancelling_job.as_str()
                ],
                lease_from_row,
            )
            .map_err(|error| sqlite_error("query expired leases", error))?;
        let mut leases = Vec::new();
        for row in rows {
            leases.push(row.map_err(|error| sqlite_error("read expired lease", error))?);
        }
        Ok(leases)
    }

    fn list_active_leases(&mut self) -> CoreResult<Vec<Lease>> {
        let running_attempt = encode_token(&AttemptState::Running, "attempt state")?;
        let running_job = encode_token(&JobState::Running, "job state")?;
        let cancelling_job = encode_token(&JobState::Cancelling, "job state")?;
        let mut statement = self
            .transaction
            .prepare(
                "SELECT l.lease_id, l.job_id, l.plan_node_id, l.attempt_no, l.lease_epoch,
                        l.expires_at_ms
                 FROM job_leases l
                 JOIN job_attempts a
                   ON a.job_id = l.job_id
                  AND a.plan_node_id = l.plan_node_id
                  AND a.attempt_no = l.attempt_no
                 JOIN job_jobs j ON j.job_id = l.job_id
                 WHERE a.state = ?1
                   AND j.state IN (?2, ?3)
                   AND NOT EXISTS (
                       SELECT 1 FROM job_leases newer
                       WHERE newer.job_id = l.job_id
                         AND newer.plan_node_id = l.plan_node_id
                         AND (
                             newer.lease_epoch > l.lease_epoch
                             OR (
                                 newer.lease_epoch = l.lease_epoch
                                 AND newer.attempt_no > l.attempt_no
                             )
                         )
                   )
                 ORDER BY l.job_id, l.plan_node_id",
            )
            .map_err(|error| sqlite_error("prepare active leases query", error))?;
        let rows = statement
            .query_map(
                params![
                    running_attempt.as_str(),
                    running_job.as_str(),
                    cancelling_job.as_str()
                ],
                lease_from_row,
            )
            .map_err(|error| sqlite_error("query active leases", error))?;
        let mut leases = Vec::new();
        for row in rows {
            leases.push(row.map_err(|error| sqlite_error("read active lease", error))?);
        }
        Ok(leases)
    }

    fn renew_lease(&mut self, lease: &Lease, new_expires_at_ms: i64) -> CoreResult<bool> {
        let running_attempt = encode_token(&AttemptState::Running, "attempt state")?;
        let lease_epoch = to_sql_unsigned(lease.lease_epoch, "lease_epoch")?;
        let updated = self
            .transaction
            .execute(
                "UPDATE job_leases
                 SET expires_at_ms = ?1
                 WHERE lease_id = ?2
                   AND job_id = ?3
                   AND plan_node_id = ?4
                   AND attempt_no = ?5
                   AND lease_epoch = ?6
                   AND EXISTS (
                       SELECT 1 FROM job_attempts a
                       WHERE a.job_id = job_leases.job_id
                         AND a.plan_node_id = job_leases.plan_node_id
                         AND a.attempt_no = job_leases.attempt_no
                         AND a.lease_epoch = job_leases.lease_epoch
                         AND a.state = ?7
                   )
                   AND NOT EXISTS (
                       SELECT 1 FROM job_leases newer
                       WHERE newer.job_id = job_leases.job_id
                         AND newer.plan_node_id = job_leases.plan_node_id
                         AND (
                             newer.lease_epoch > job_leases.lease_epoch
                             OR (
                                 newer.lease_epoch = job_leases.lease_epoch
                                 AND newer.attempt_no > job_leases.attempt_no
                             )
                         )
                   )",
                params![
                    new_expires_at_ms,
                    lease.lease_id.as_str(),
                    lease.job_id.as_str(),
                    lease.plan_node_id.as_str(),
                    lease.attempt_no,
                    lease_epoch,
                    running_attempt.as_str()
                ],
            )
            .map_err(|error| sqlite_error("renew active lease", error))?;
        Ok(updated == 1)
    }

    fn update_job_cas(&mut self, job: &Job, expected_version: u64) -> CoreResult<bool> {
        job.validate()?;
        let kind = encode_token(&job.kind, "job kind")?;
        let state = encode_token(&job.state, "job state")?;
        let progress_json = encode_json(&job.progress, "job progress")?;
        let expected_version = to_sql_unsigned(expected_version, "aggregate_version")?;
        let updated = self
            .transaction
            .execute(
                "UPDATE job_jobs
                 SET plan_id = ?1,
                     plan_hash = ?2,
                     kind = ?3,
                     state = ?4,
                     progress_json = ?5,
                     cancel_requested = ?6,
                     aggregate_version = ?7,
                     created_at_ms = ?8,
                     updated_at_ms = ?9,
                     terminal_reason = ?10
                 WHERE job_id = ?11 AND aggregate_version = ?12",
                params![
                    job.plan_id.as_str(),
                    job.plan_hash.as_str(),
                    kind.as_str(),
                    state.as_str(),
                    progress_json.as_str(),
                    job.cancel_requested,
                    to_sql_unsigned(job.aggregate_version, "aggregate_version")?,
                    job.created_at_ms,
                    job.updated_at_ms,
                    job.terminal_reason.as_deref(),
                    job.job_id.as_str(),
                    expected_version,
                ],
            )
            .map_err(|error| sqlite_error("update job with CAS", error))?;
        Ok(updated == 1)
    }

    fn insert_attempt(&mut self, attempt: &JobNodeAttempt) -> CoreResult<()> {
        attempt.validate()?;
        let state = encode_token(&attempt.state, "attempt state")?;
        let result_refs_json = encode_json(&attempt.result_refs, "attempt result refs")?;
        let error_json = match &attempt.error {
            Some(error) => Some(encode_json(error, "attempt error")?),
            None => None,
        };
        self.transaction
            .execute(
                "INSERT INTO job_attempts (
                    job_id, plan_node_id, attempt_no, state, lease_epoch, lease_ref,
                    checkpoint_ref, result_refs_json, error_json, started_at_ms, ended_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    attempt.job_id.as_str(),
                    attempt.plan_node_id.as_str(),
                    i64::from(attempt.attempt_no),
                    state.as_str(),
                    to_sql_unsigned(attempt.lease_epoch, "lease_epoch")?,
                    attempt.lease_ref.as_ref().map(LeaseId::as_str),
                    attempt.checkpoint_ref.as_ref().map(ContentHash::as_str),
                    result_refs_json.as_str(),
                    error_json.as_deref(),
                    attempt.started_at_ms,
                    attempt.ended_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert job attempt", error))?;
        Ok(())
    }

    fn get_attempt(
        &mut self,
        job_id: &JobId,
        node_id: &NodeId,
        attempt_no: u32,
    ) -> CoreResult<Option<JobNodeAttempt>> {
        let attempt = self
            .transaction
            .query_row(
                "SELECT job_id, plan_node_id, attempt_no, state, lease_epoch, lease_ref,
                        checkpoint_ref, result_refs_json, error_json, started_at_ms, ended_at_ms
                 FROM job_attempts
                 WHERE job_id = ?1 AND plan_node_id = ?2 AND attempt_no = ?3",
                params![job_id.as_str(), node_id.as_str(), i64::from(attempt_no)],
                attempt_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read job attempt", error))?;
        if let Some(attempt) = &attempt {
            attempt.validate()?;
        }
        Ok(attempt)
    }

    fn update_attempt(&mut self, attempt: &JobNodeAttempt) -> CoreResult<()> {
        attempt.validate()?;
        let state = encode_token(&attempt.state, "attempt state")?;
        let result_refs_json = encode_json(&attempt.result_refs, "attempt result refs")?;
        let error_json = match &attempt.error {
            Some(error) => Some(encode_json(error, "attempt error")?),
            None => None,
        };
        let updated = self
            .transaction
            .execute(
                "UPDATE job_attempts
                 SET state = ?1,
                     lease_epoch = ?2,
                     lease_ref = ?3,
                     checkpoint_ref = ?4,
                     result_refs_json = ?5,
                     error_json = ?6,
                     started_at_ms = ?7,
                     ended_at_ms = ?8
                 WHERE job_id = ?9 AND plan_node_id = ?10 AND attempt_no = ?11",
                params![
                    state.as_str(),
                    to_sql_unsigned(attempt.lease_epoch, "lease_epoch")?,
                    attempt.lease_ref.as_ref().map(LeaseId::as_str),
                    attempt.checkpoint_ref.as_ref().map(ContentHash::as_str),
                    result_refs_json.as_str(),
                    error_json.as_deref(),
                    attempt.started_at_ms,
                    attempt.ended_at_ms,
                    attempt.job_id.as_str(),
                    attempt.plan_node_id.as_str(),
                    i64::from(attempt.attempt_no),
                ],
            )
            .map_err(|error| sqlite_error("update job attempt", error))?;
        if updated != 1 {
            return Err(missing_record(format!(
                "attempt {} of node {} for job {}",
                attempt.attempt_no, attempt.plan_node_id, attempt.job_id
            )));
        }
        Ok(())
    }

    fn insert_lease(&mut self, lease: &Lease) -> CoreResult<()> {
        self.transaction
            .execute(
                "INSERT INTO job_leases (
                    lease_id, job_id, plan_node_id, attempt_no, lease_epoch, expires_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    lease.lease_id.as_str(),
                    lease.job_id.as_str(),
                    lease.plan_node_id.as_str(),
                    i64::from(lease.attempt_no),
                    to_sql_unsigned(lease.lease_epoch, "lease_epoch")?,
                    lease.expires_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert job lease", error))?;
        Ok(())
    }

    fn get_lease(&mut self, lease_id: &LeaseId) -> CoreResult<Option<Lease>> {
        self.transaction
            .query_row(
                "SELECT lease_id, job_id, plan_node_id, attempt_no, lease_epoch, expires_at_ms
                 FROM job_leases
                 WHERE lease_id = ?1",
                params![lease_id.as_str()],
                lease_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read job lease", error))
    }

    fn latest_lease(&mut self, job_id: &JobId, node_id: &NodeId) -> CoreResult<Option<Lease>> {
        self.transaction
            .query_row(
                "SELECT lease_id, job_id, plan_node_id, attempt_no, lease_epoch, expires_at_ms
                 FROM job_leases
                 WHERE job_id = ?1 AND plan_node_id = ?2
                 ORDER BY lease_epoch DESC, attempt_no DESC, expires_at_ms DESC, lease_id DESC
                 LIMIT 1",
                params![job_id.as_str(), node_id.as_str()],
                lease_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read latest job lease", error))
    }

    fn latest_attempt(
        &mut self,
        job_id: &JobId,
        node_id: &NodeId,
    ) -> CoreResult<Option<JobNodeAttempt>> {
        let attempt = self
            .transaction
            .query_row(
                "SELECT job_id, plan_node_id, attempt_no, state, lease_epoch, lease_ref,
                        checkpoint_ref, result_refs_json, error_json, started_at_ms, ended_at_ms
                 FROM job_attempts
                 WHERE job_id = ?1 AND plan_node_id = ?2
                 ORDER BY attempt_no DESC
                 LIMIT 1",
                params![job_id.as_str(), node_id.as_str()],
                attempt_from_row,
            )
            .optional()
            .map_err(|error| sqlite_error("read latest job attempt", error))?;
        if let Some(attempt) = &attempt {
            attempt.validate()?;
        }
        Ok(attempt)
    }
}

impl PolicyRepository for SqliteRepositories<'_, '_> {
    fn insert_grant(&mut self, grant: &ApprovalGrant) -> CoreResult<()> {
        grant.validate()?;
        let grant_json = encode_json(grant, "approval grant")?;
        self.transaction
            .execute(
                "INSERT INTO policy_grants (grant_id, grant_json) VALUES (?1, ?2)",
                params![grant.grant_id.as_str(), grant_json.as_str()],
            )
            .map_err(|error| sqlite_error("insert approval grant", error))?;
        Ok(())
    }

    fn get_grant(&mut self, grant_id: &GrantId) -> CoreResult<Option<ApprovalGrant>> {
        let grant = self
            .transaction
            .query_row(
                "SELECT grant_json FROM policy_grants WHERE grant_id = ?1",
                params![grant_id.as_str()],
                |row| parse_stored_json::<ApprovalGrant>(row.get(0)?, 0),
            )
            .optional()
            .map_err(|error| sqlite_error("read approval grant", error))?;
        if let Some(grant) = &grant {
            if grant.grant_id.as_str() != grant_id.as_str() {
                return Err(corrupt(format!(
                    "grant row {grant_id} contains a grant {}",
                    grant.grant_id
                )));
            }
            grant.validate()?;
        }
        Ok(grant)
    }

    fn list_grants_for_plan(&mut self, plan_id: &PlanId) -> CoreResult<Vec<ApprovalGrant>> {
        let mut statement = self
            .transaction
            .prepare("SELECT grant_id, grant_json FROM policy_grants ORDER BY grant_id")
            .map_err(|error| sqlite_error("prepare plan grants query", error))?;
        let rows = statement
            .query_map([], |row| {
                let stored_id: String = row.get(0)?;
                let grant: ApprovalGrant = parse_stored_json(row.get(1)?, 1)?;
                Ok((stored_id, grant))
            })
            .map_err(|error| sqlite_error("query plan grants", error))?;
        let mut grants = Vec::new();
        for row in rows {
            let (stored_id, grant) = row.map_err(|error| sqlite_error("read plan grant", error))?;
            if grant.grant_id.as_str() != stored_id {
                return Err(corrupt(format!(
                    "grant row {stored_id} contains a grant {}",
                    grant.grant_id
                )));
            }
            grant.validate()?;
            if grant.plan_id.as_ref() == Some(plan_id) {
                grants.push(grant);
            }
        }
        Ok(grants)
    }

    fn update_grant(&mut self, grant: &ApprovalGrant) -> CoreResult<()> {
        grant.validate()?;
        let grant_json = encode_json(grant, "approval grant")?;
        let updated = self
            .transaction
            .execute(
                "UPDATE policy_grants SET grant_json = ?1 WHERE grant_id = ?2",
                params![grant_json.as_str(), grant.grant_id.as_str()],
            )
            .map_err(|error| sqlite_error("update approval grant", error))?;
        if updated != 1 {
            return Err(missing_record(format!("approval grant {}", grant.grant_id)));
        }
        Ok(())
    }

    fn insert_budget_entry(&mut self, entry: &BudgetEntry) -> CoreResult<()> {
        let entry_json = encode_json(entry, "budget entry")?;
        self.transaction
            .execute(
                "INSERT INTO policy_budget_entries (entry_id, entry_json) VALUES (?1, ?2)",
                params![entry.entry_id.as_str(), entry_json.as_str()],
            )
            .map_err(|error| sqlite_error("insert budget entry", error))?;
        Ok(())
    }

    fn get_budget_entry(&mut self, entry_id: &str) -> CoreResult<Option<BudgetEntry>> {
        let entry = self
            .transaction
            .query_row(
                "SELECT entry_json FROM policy_budget_entries WHERE entry_id = ?1",
                params![entry_id],
                |row| parse_stored_json::<BudgetEntry>(row.get(0)?, 0),
            )
            .optional()
            .map_err(|error| sqlite_error("read budget entry", error))?;
        if let Some(entry) = &entry {
            if entry.entry_id != entry_id {
                return Err(corrupt(format!(
                    "budget entry row {entry_id} contains entry {}",
                    entry.entry_id
                )));
            }
        }
        Ok(entry)
    }

    fn update_budget_entry(&mut self, entry: &BudgetEntry) -> CoreResult<()> {
        let entry_json = encode_json(entry, "budget entry")?;
        let updated = self
            .transaction
            .execute(
                "UPDATE policy_budget_entries SET entry_json = ?1 WHERE entry_id = ?2",
                params![entry_json.as_str(), entry.entry_id.as_str()],
            )
            .map_err(|error| sqlite_error("update budget entry", error))?;
        if updated != 1 {
            return Err(missing_record(format!("budget entry {}", entry.entry_id)));
        }
        Ok(())
    }

    fn policy_epoch(&mut self, workspace_id: &WorkspaceId) -> CoreResult<u64> {
        let epoch: Option<i64> = self
            .transaction
            .query_row(
                "SELECT epoch FROM policy_epochs WHERE workspace_id = ?1",
                params![workspace_id.as_str()],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| sqlite_error("read policy epoch", error))?;
        let Some(epoch) = epoch else {
            return Ok(INITIAL_POLICY_EPOCH);
        };
        let epoch =
            parse_u64(epoch, 0).map_err(|error| sqlite_error("parse policy epoch", error))?;
        if epoch == 0 {
            return Err(corrupt("policy epoch must be positive"));
        }
        Ok(epoch)
    }

    fn advance_policy_epoch(
        &mut self,
        workspace_id: &WorkspaceId,
        expected_epoch: u64,
        next_epoch: u64,
    ) -> CoreResult<bool> {
        if expected_epoch == 0 || next_epoch <= expected_epoch {
            return Err(CoreError::validation(
                "policy epoch must advance to a larger positive value",
            ));
        }
        if self.policy_epoch(workspace_id)? != expected_epoch {
            return Ok(false);
        }
        let next_epoch = to_sql_unsigned(next_epoch, "policy epoch")?;
        let expected_epoch = to_sql_unsigned(expected_epoch, "policy epoch")?;
        let updated = self
            .transaction
            .execute(
                "INSERT INTO policy_epochs (workspace_id, epoch)
                 VALUES (?1, ?2)
                 ON CONFLICT(workspace_id) DO UPDATE SET epoch = excluded.epoch
                 WHERE policy_epochs.epoch = ?3",
                params![workspace_id.as_str(), next_epoch, expected_epoch],
            )
            .map_err(|error| sqlite_error("advance policy epoch", error))?;
        Ok(updated == 1)
    }
}

impl DeliveryRepository for SqliteRepositories<'_, '_> {
    fn get_acceptance_report(&mut self, job_id: &JobId) -> CoreResult<Option<AcceptanceReport>> {
        let report = self
            .transaction
            .query_row(
                "SELECT report_json
                 FROM delivery_acceptance_reports
                 WHERE job_id = ?1",
                params![job_id.as_str()],
                |row| parse_stored_json::<AcceptanceReport>(row.get(0)?, 0),
            )
            .optional()
            .map_err(|error| sqlite_error("read acceptance report", error))?;
        if let Some(report) = &report {
            report.validate()?;
        }
        Ok(report)
    }

    fn insert_acceptance_report(&mut self, report: &AcceptanceReport) -> CoreResult<()> {
        report.validate()?;
        let report_json = encode_json(report, "acceptance report")?;
        self.transaction
            .execute(
                "INSERT INTO delivery_acceptance_reports (
                    acceptance_id, job_id, report_json, created_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    report.acceptance_id.as_str(),
                    report.job_id.as_str(),
                    report_json.as_str(),
                    report.created_at_ms,
                    report.updated_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert acceptance report", error))?;
        Ok(())
    }

    fn update_acceptance_report(&mut self, report: &AcceptanceReport) -> CoreResult<()> {
        report.validate()?;
        let report_json = encode_json(report, "acceptance report")?;
        let updated = self
            .transaction
            .execute(
                "UPDATE delivery_acceptance_reports
                 SET report_json = ?1, updated_at_ms = ?2
                 WHERE acceptance_id = ?3 AND job_id = ?4",
                params![
                    report_json.as_str(),
                    report.updated_at_ms,
                    report.acceptance_id.as_str(),
                    report.job_id.as_str(),
                ],
            )
            .map_err(|error| sqlite_error("update acceptance report", error))?;
        if updated != 1 {
            return Err(missing_record(format!(
                "acceptance report {}",
                report.acceptance_id
            )));
        }
        Ok(())
    }

    fn insert_export_receipt(&mut self, receipt: &ExportReceipt) -> CoreResult<()> {
        receipt.validate()?;
        let receipt_json = encode_json(receipt, "export receipt")?;
        self.transaction
            .execute(
                "INSERT INTO delivery_export_receipts (
                    receipt_id, job_id, receipt_json, exported_at_ms
                 ) VALUES (?1, ?2, ?3, ?4)",
                params![
                    receipt.receipt_id.as_str(),
                    receipt.job_id.as_str(),
                    receipt_json.as_str(),
                    receipt.exported_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert export receipt", error))?;
        Ok(())
    }

    fn list_export_receipts(&mut self, job_id: &JobId) -> CoreResult<Vec<ExportReceipt>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT receipt_json
                 FROM delivery_export_receipts
                 WHERE job_id = ?1
                 ORDER BY exported_at_ms, receipt_id",
            )
            .map_err(|error| sqlite_error("prepare export receipts query", error))?;
        let rows = statement
            .query_map(params![job_id.as_str()], |row| {
                parse_stored_json::<ExportReceipt>(row.get(0)?, 0)
            })
            .map_err(|error| sqlite_error("query export receipts", error))?;
        let mut receipts = Vec::new();
        for row in rows {
            let receipt = row.map_err(|error| sqlite_error("read export receipt", error))?;
            receipt.validate()?;
            if receipt.job_id.as_str() != job_id.as_str() {
                return Err(corrupt(format!(
                    "export receipt {} contains a different job",
                    receipt.receipt_id
                )));
            }
            receipts.push(receipt);
        }
        Ok(receipts)
    }

    fn list_acceptance_reports(&mut self) -> CoreResult<Vec<AcceptanceReport>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT report_json
                 FROM delivery_acceptance_reports
                 ORDER BY created_at_ms, acceptance_id",
            )
            .map_err(|error| sqlite_error("prepare acceptance reports query", error))?;
        let rows = statement
            .query_map([], |row| {
                parse_stored_json::<AcceptanceReport>(row.get(0)?, 0)
            })
            .map_err(|error| sqlite_error("query acceptance reports", error))?;
        let mut reports = Vec::new();
        for row in rows {
            let report = row.map_err(|error| sqlite_error("read acceptance report", error))?;
            report.validate()?;
            reports.push(report);
        }
        Ok(reports)
    }

    fn list_all_export_receipts(&mut self) -> CoreResult<Vec<ExportReceipt>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT receipt_json
                 FROM delivery_export_receipts
                 ORDER BY exported_at_ms, receipt_id",
            )
            .map_err(|error| sqlite_error("prepare all export receipts query", error))?;
        let rows = statement
            .query_map([], |row| parse_stored_json::<ExportReceipt>(row.get(0)?, 0))
            .map_err(|error| sqlite_error("query all export receipts", error))?;
        let mut receipts = Vec::new();
        for row in rows {
            let receipt = row.map_err(|error| sqlite_error("read export receipt", error))?;
            receipt.validate()?;
            receipts.push(receipt);
        }
        Ok(receipts)
    }

    fn get_delivery_profile(
        &mut self,
        profile_id: &str,
        version: &str,
    ) -> CoreResult<Option<DeliveryProfile>> {
        let profile = self
            .transaction
            .query_row(
                "SELECT profile_json FROM delivery_profiles
                 WHERE profile_id = ?1 AND version = ?2",
                params![profile_id, version],
                |row| parse_stored_json::<DeliveryProfile>(row.get(0)?, 0),
            )
            .optional()
            .map_err(|error| sqlite_error("read delivery profile", error))?;
        if let Some(profile) = &profile {
            profile.validate()?;
            if profile.profile_id != profile_id || profile.version != version {
                return Err(CoreError::new(
                    ErrorCode::Database,
                    "delivery profile row id/version does not match its payload",
                ));
            }
        }
        Ok(profile)
    }

    fn insert_delivery_profile(
        &mut self,
        profile: &DeliveryProfile,
        now_ms: i64,
    ) -> CoreResult<ContentHash> {
        profile.validate()?;
        if now_ms <= 0 {
            return Err(CoreError::validation(
                "delivery profile creation time must be positive",
            ));
        }
        let hash = profile.content_hash()?;
        if let Some(existing) = self.get_delivery_profile(&profile.profile_id, &profile.version)? {
            if existing == *profile {
                return Ok(hash);
            }
            return Err(CoreError::new(
                ErrorCode::AlreadyExists,
                "delivery profile already exists with different content",
            ));
        }
        let profile_json = encode_json(profile, "delivery profile")?;
        self.transaction
            .execute(
                "INSERT INTO delivery_profiles
                    (profile_id, version, profile_hash, profile_json, created_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    profile.profile_id.as_str(),
                    profile.version.as_str(),
                    hash.as_str(),
                    profile_json,
                    now_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert delivery profile", error))?;
        Ok(hash)
    }

    fn get_delivery_revision(
        &mut self,
        delivery_revision_id: &str,
    ) -> CoreResult<Option<DeliveryRevision>> {
        let revision = self
            .transaction
            .query_row(
                "SELECT revision_json FROM delivery_revisions
                 WHERE delivery_revision_id = ?1",
                params![delivery_revision_id],
                |row| parse_stored_json::<DeliveryRevision>(row.get(0)?, 0),
            )
            .optional()
            .map_err(|error| sqlite_error("read delivery revision", error))?;
        if let Some(revision) = &revision {
            revision.validate()?;
            if revision.delivery_revision_id != delivery_revision_id {
                return Err(CoreError::new(
                    ErrorCode::Database,
                    "delivery revision row id does not match its payload",
                ));
            }
        }
        Ok(revision)
    }

    fn insert_delivery_revision(&mut self, revision: &DeliveryRevision) -> CoreResult<()> {
        revision.validate()?;
        let revision_json = encode_json(revision, "delivery revision")?;
        self.transaction
            .execute(
                "INSERT INTO delivery_revisions
                    (delivery_revision_id, project_id, revision_id, profile_id,
                     profile_version, revision_json, created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    revision.delivery_revision_id.as_str(),
                    revision.project_id.as_str(),
                    revision.revision_id.as_str(),
                    revision.profile_id.as_str(),
                    revision.profile_version.as_str(),
                    revision_json,
                    revision.created_at_ms,
                    revision.updated_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert delivery revision", error))?;
        Ok(())
    }

    fn update_delivery_revision(&mut self, revision: &DeliveryRevision) -> CoreResult<()> {
        revision.validate()?;
        let revision_json = encode_json(revision, "delivery revision")?;
        let updated = self
            .transaction
            .execute(
                "UPDATE delivery_revisions
                 SET revision_json = ?1, updated_at_ms = ?2
                 WHERE delivery_revision_id = ?3",
                params![
                    revision_json,
                    revision.updated_at_ms,
                    revision.delivery_revision_id.as_str(),
                ],
            )
            .map_err(|error| sqlite_error("update delivery revision", error))?;
        if updated == 0 {
            return Err(CoreError::not_found(format!(
                "delivery revision {} does not exist",
                revision.delivery_revision_id
            )));
        }
        Ok(())
    }

    fn list_delivery_revisions(
        &mut self,
        project_id: &ProjectId,
        revision_id: &RevisionId,
    ) -> CoreResult<Vec<DeliveryRevision>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT revision_json FROM delivery_revisions
                 WHERE project_id = ?1 AND revision_id = ?2
                 ORDER BY created_at_ms, delivery_revision_id",
            )
            .map_err(|error| sqlite_error("prepare delivery revision list", error))?;
        let rows = statement
            .query_map(params![project_id.as_str(), revision_id.as_str()], |row| {
                parse_stored_json::<DeliveryRevision>(row.get(0)?, 0)
            })
            .map_err(|error| sqlite_error("query delivery revisions", error))?;
        let mut revisions = Vec::new();
        for row in rows {
            let revision = row.map_err(|error| sqlite_error("read delivery revision", error))?;
            revision.validate()?;
            revisions.push(revision);
        }
        Ok(revisions)
    }
}

impl CapabilityRepository for SqliteRepositories<'_, '_> {
    fn insert_capability_snapshot(
        &mut self,
        snapshot: &CapabilityRegistrySnapshot,
    ) -> CoreResult<()> {
        snapshot.validate()?;
        let snapshot_hash = snapshot.snapshot_hash()?;
        let snapshot_json = encode_json(snapshot, "capability registry snapshot")?;
        self.transaction
            .execute(
                "INSERT OR IGNORE INTO capability_registry_snapshots (
                    snapshot_hash, snapshot_json, captured_at_ms
                 ) VALUES (?1, ?2, ?3)",
                params![
                    snapshot_hash.as_str(),
                    snapshot_json.as_str(),
                    snapshot.captured_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert capability registry snapshot", error))?;
        Ok(())
    }

    fn latest_capability_snapshot(&mut self) -> CoreResult<Option<CapabilityRegistrySnapshot>> {
        let snapshot = self
            .transaction
            .query_row(
                "SELECT snapshot_hash, snapshot_json
                 FROM capability_registry_snapshots
                 ORDER BY captured_at_ms DESC, snapshot_hash DESC
                 LIMIT 1",
                [],
                |row| {
                    let stored_hash: String = row.get(0)?;
                    let snapshot: CapabilityRegistrySnapshot = parse_stored_json(row.get(1)?, 1)?;
                    Ok((stored_hash, snapshot))
                },
            )
            .optional()
            .map_err(|error| sqlite_error("read latest capability registry snapshot", error))?;
        match snapshot {
            Some((stored_hash, snapshot)) => {
                validate_stored_capability_snapshot(&stored_hash, &snapshot)?;
                Ok(Some(snapshot))
            }
            None => Ok(None),
        }
    }

    fn list_capability_snapshots(&mut self) -> CoreResult<Vec<CapabilityRegistrySnapshot>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT snapshot_hash, snapshot_json
                 FROM capability_registry_snapshots
                 ORDER BY captured_at_ms, snapshot_hash",
            )
            .map_err(|error| sqlite_error("prepare capability registry snapshot list", error))?;
        let rows = statement
            .query_map([], |row| {
                let stored_hash: String = row.get(0)?;
                let snapshot: CapabilityRegistrySnapshot = parse_stored_json(row.get(1)?, 1)?;
                Ok((stored_hash, snapshot))
            })
            .map_err(|error| sqlite_error("query capability registry snapshots", error))?;
        let mut snapshots = Vec::new();
        for row in rows {
            let (stored_hash, snapshot) =
                row.map_err(|error| sqlite_error("read capability registry snapshot", error))?;
            validate_stored_capability_snapshot(&stored_hash, &snapshot)?;
            snapshots.push(snapshot);
        }
        Ok(snapshots)
    }
}

fn validate_stored_capability_snapshot(
    stored_hash: &str,
    snapshot: &CapabilityRegistrySnapshot,
) -> CoreResult<()> {
    snapshot.validate()?;
    if snapshot.snapshot_hash()?.as_str() != stored_hash {
        return Err(corrupt(
            "capability registry snapshot hash does not match stored content",
        ));
    }
    Ok(())
}

fn missing_record(what: impl std::fmt::Display) -> CoreError {
    CoreError::not_found(format!("{what} was not found")).with_stage("storage.sqlite")
}

fn project_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Project> {
    let project_id = parse_stored_id::<ProjectId>(row.get(0)?, 0)?;
    let workspace_id = parse_stored_id::<WorkspaceId>(row.get(1)?, 1)?;
    let name: String = row.get(2)?;
    let goal: VideoGoalSpec = parse_stored_json(row.get(3)?, 3)?;
    let head_revision_id = parse_stored_id::<RevisionId>(row.get(4)?, 4)?;
    let head_revision_number = parse_u64(row.get(5)?, 5)?;
    let aggregate_version = parse_u64(row.get(6)?, 6)?;
    let state: ProjectState = parse_stored_token(row.get(7)?, 7)?;
    let metadata_version = parse_u64(row.get(8)?, 8)?;
    let recycled_from_state = match row.get::<_, Option<String>>(9)? {
        Some(token) => Some(parse_stored_token(token, 9)?),
        None => None,
    };
    let created_at_ms: i64 = row.get(10)?;
    let updated_at_ms: i64 = row.get(11)?;
    Ok(Project {
        project_id,
        workspace_id,
        name,
        goal,
        head_revision_id,
        head_revision_number,
        aggregate_version,
        state,
        metadata_version,
        recycled_from_state,
        created_at_ms,
        updated_at_ms,
    })
}

fn project_origin_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ProjectOrigin> {
    Ok(ProjectOrigin {
        project_id: parse_stored_id::<ProjectId>(row.get(0)?, 0)?,
        source_project_id: parse_stored_id::<ProjectId>(row.get(1)?, 1)?,
        source_revision_id: parse_stored_id::<RevisionId>(row.get(2)?, 2)?,
        source_kind: parse_stored_token(row.get(3)?, 3)?,
        source_named_version_id: parse_optional_stored_id::<NamedVersionId>(row.get(4)?, 4)?,
        created_at_ms: row.get(5)?,
    })
}

fn named_version_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<NamedVersion> {
    Ok(NamedVersion {
        version_id: parse_stored_id::<NamedVersionId>(row.get(0)?, 0)?,
        project_id: parse_stored_id::<ProjectId>(row.get(1)?, 1)?,
        revision_id: parse_stored_id::<RevisionId>(row.get(2)?, 2)?,
        label: row.get(3)?,
        created_by: row.get(4)?,
        created_at_ms: row.get(5)?,
    })
}

fn editing_draft_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<EditingDraft> {
    let draft_id = parse_stored_id::<DraftId>(row.get(0)?, 0)?;
    let workspace_id = parse_stored_id::<WorkspaceId>(row.get(1)?, 1)?;
    let project_id = parse_stored_id::<ProjectId>(row.get(2)?, 2)?;
    let actor_id: String = row.get(3)?;
    let kind: DraftKind = parse_stored_token(row.get(4)?, 4)?;
    let target_key: String = row.get(5)?;
    let target: DraftTarget = parse_stored_json(row.get(6)?, 6)?;
    if target.key() != target_key {
        return Err(row_error(
            5,
            CoreError::validation("stored draft target key does not match target JSON"),
        ));
    }
    let base_revision_id = parse_stored_id::<RevisionId>(row.get(7)?, 7)?;
    let draft_seq = parse_u64(row.get(8)?, 8)?;
    let schema_version = parse_u32(row.get(9)?, 9)?;
    let payload: serde_json::Value = parse_stored_json(row.get(10)?, 10)?;
    let asset_refs: Vec<AssetRef> = parse_stored_json(row.get(11)?, 11)?;
    let updated_at_ms: i64 = row.get(12)?;
    let draft = EditingDraft {
        draft_id,
        workspace_id,
        project_id,
        actor_id,
        kind,
        target,
        base_revision_id,
        draft_seq,
        schema_version,
        payload,
        asset_refs,
        updated_at_ms,
    };
    draft.validate().map_err(|error| row_error(0, error))?;
    Ok(draft)
}

fn draft_request_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredDraftRequest> {
    let workspace_id = parse_stored_id::<WorkspaceId>(row.get(0)?, 0)?;
    let project_id = parse_stored_id::<ProjectId>(row.get(1)?, 1)?;
    let actor_id: String = row.get(2)?;
    let request_key: String = row.get(3)?;
    let request_digest = parse_stored_hash(row.get(4)?, 4)?;
    let draft_id = parse_stored_id::<DraftId>(row.get(5)?, 5)?;
    let draft_seq = parse_u64(row.get(6)?, 6)?;
    let schema_version = parse_u32(row.get(7)?, 7)?;
    let saved_at_ms: i64 = row.get(8)?;
    let stale_value: i64 = row.get(9)?;
    let stale = match stale_value {
        0 => false,
        1 => true,
        _ => {
            return Err(row_error(
                9,
                CoreError::validation("stored draft request stale flag must be 0 or 1"),
            ))
        }
    };
    let content_digest = parse_stored_hash(row.get(10)?, 10)?;
    Ok(StoredDraftRequest {
        workspace_id,
        project_id,
        actor_id,
        request_key,
        request_digest,
        draft_id,
        draft_seq,
        schema_version,
        saved_at_ms,
        stale,
        content_digest,
    })
}

fn resume_position_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ProjectResumePosition> {
    let workspace_id = parse_stored_id::<WorkspaceId>(row.get(0)?, 0)?;
    let project_id = parse_stored_id::<ProjectId>(row.get(1)?, 1)?;
    let actor_id: String = row.get(2)?;
    let revision_id = parse_stored_id::<RevisionId>(row.get(3)?, 3)?;
    let view: EditorView = parse_stored_token(row.get(4)?, 4)?;
    let selection: EditorSelection = parse_stored_json(row.get(5)?, 5)?;
    let playhead: RationalTime = parse_stored_json(row.get(6)?, 6)?;
    let schema_version = parse_u32(row.get(7)?, 7)?;
    let updated_at_ms: i64 = row.get(8)?;
    let position = ProjectResumePosition {
        workspace_id,
        project_id,
        actor_id,
        revision_id,
        view,
        selection,
        playhead,
        schema_version,
        updated_at_ms,
    };
    position.validate().map_err(|error| row_error(0, error))?;
    Ok(position)
}

fn proposal_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ProposalRecord> {
    let proposal_id = parse_stored_id::<ProposalId>(row.get(0)?, 0)?;
    let workspace_id = parse_stored_id::<WorkspaceId>(row.get(1)?, 1)?;
    let project_id = parse_stored_id::<ProjectId>(row.get(2)?, 2)?;
    let actor_id: String = row.get(3)?;
    let base_revision_id = parse_stored_id::<RevisionId>(row.get(4)?, 4)?;
    let targets: Vec<DraftTarget> = parse_stored_json(row.get(5)?, 5)?;
    let input_drafts: Vec<ProposalInputDraft> = parse_stored_json(row.get(6)?, 6)?;
    let commands: Vec<CompositionCommand> = parse_stored_json(row.get(7)?, 7)?;
    let command_digest = parse_stored_hash(row.get(8)?, 8)?;
    let changed_objects: Vec<ChangedObject> = parse_stored_json(row.get(9)?, 9)?;
    let affected_scene_ids: Vec<SceneId> = parse_stored_json(row.get(10)?, 10)?;
    let warnings: Vec<String> = parse_stored_json(row.get(11)?, 11)?;
    let missing_requirements: Vec<String> = parse_stored_json(row.get(12)?, 12)?;
    let disposition: ProposalDisposition = parse_stored_token(row.get(13)?, 13)?;
    let adopted_revision_id = parse_optional_stored_id::<RevisionId>(row.get(14)?, 14)?;
    let adopted_unchanged: bool = row.get(15)?;
    let consumed_drafts: Vec<ProposalInputDraft> = parse_stored_json(row.get(16)?, 16)?;
    let adopted_changed_objects: Vec<ChangedObject> = parse_stored_json(row.get(17)?, 17)?;
    let created_at_ms: i64 = row.get(18)?;
    let updated_at_ms: i64 = row.get(19)?;
    let recipe: Option<RecipeProposalProvenance> = match row.get::<_, Option<String>>(20)? {
        Some(text) => Some(parse_stored_json(text, 20)?),
        None => None,
    };
    let proposal = ProposalRecord {
        proposal_id,
        workspace_id,
        project_id,
        actor_id,
        base_revision_id,
        targets,
        input_drafts,
        commands,
        command_digest,
        changed_objects,
        affected_scene_ids,
        warnings,
        missing_requirements,
        disposition,
        adopted_revision_id,
        adopted_unchanged,
        consumed_drafts,
        adopted_changed_objects,
        created_at_ms,
        updated_at_ms,
        recipe,
    };
    proposal.validate().map_err(|error| row_error(0, error))?;
    Ok(proposal)
}

fn proposal_adoption_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredProposalAdoption> {
    Ok(StoredProposalAdoption {
        workspace_id: parse_stored_id::<WorkspaceId>(row.get(0)?, 0)?,
        project_id: parse_stored_id::<ProjectId>(row.get(1)?, 1)?,
        actor_id: row.get(2)?,
        idempotency_key: row.get(3)?,
        request_digest: parse_stored_hash(row.get(4)?, 4)?,
        proposal_id: parse_stored_id::<ProposalId>(row.get(5)?, 5)?,
        created_at_ms: row.get(6)?,
    })
}

fn revision_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Revision> {
    let revision_id = parse_stored_id::<RevisionId>(row.get(0)?, 0)?;
    let project_id = parse_stored_id::<ProjectId>(row.get(1)?, 1)?;
    let revision_number = parse_u64(row.get(2)?, 2)?;
    let parent_revision_id = parse_optional_stored_id::<RevisionId>(row.get(3)?, 3)?;
    let composition: Composition = parse_stored_json(row.get(4)?, 4)?;
    let adopted_artifacts: Vec<ArtifactRef> = parse_stored_json(row.get(5)?, 5)?;
    let command_digest = parse_optional_stored_hash(row.get(6)?, 6)?;
    let idempotency_key: Option<String> = row.get(7)?;
    let created_at_ms: i64 = row.get(8)?;
    let actor: String = row.get(9)?;
    let pack_document_pins_json: String = row.get(10)?;
    let pack_document_pins: Vec<autov_contracts::pack_document::PackDocumentPin> =
        parse_stored_json(pack_document_pins_json, 10)?;
    Ok(Revision {
        revision_id,
        project_id,
        revision_number,
        parent_revision_id,
        composition,
        adopted_artifacts,
        command_digest,
        idempotency_key,
        pack_document_pins,
        created_at_ms,
        actor,
    })
}

fn asset_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Asset> {
    let asset_id = parse_stored_id::<AssetId>(row.get(0)?, 0)?;
    let content_hash = parse_stored_hash(row.get(1)?, 1)?;
    let media_type: String = row.get(2)?;
    let byte_len = parse_u64(row.get(3)?, 3)?;
    let original_name: Option<String> = row.get(4)?;
    let rights: RightsRecord = parse_stored_json(row.get(5)?, 5)?;
    let created_at_ms: i64 = row.get(6)?;
    let kind: AssetKind = parse_stored_token(row.get(7)?, 7)?;
    Ok(Asset {
        asset_id,
        content_hash,
        media_type,
        byte_len,
        original_name,
        rights,
        created_at_ms,
        kind,
    })
}

fn asset_access_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AssetAccess> {
    let asset_id = parse_stored_id::<AssetId>(row.get(0)?, 0)?;
    let scope: AssetAccessScope = parse_stored_token(row.get(1)?, 1)?;
    let owner_project_id = parse_optional_stored_id::<ProjectId>(row.get(2)?, 2)?;
    let updated_at_ms: i64 = row.get(3)?;
    Ok(AssetAccess {
        asset_id,
        scope,
        owner_project_id,
        updated_at_ms,
    })
}

fn asset_reference_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ProjectAssetReference> {
    let reference_id: String = row.get(0)?;
    let workspace_id = parse_stored_id::<WorkspaceId>(row.get(1)?, 1)?;
    let project_id = parse_stored_id::<ProjectId>(row.get(2)?, 2)?;
    let asset_id = parse_stored_id::<AssetId>(row.get(3)?, 3)?;
    let content_hash = parse_stored_hash(row.get(4)?, 4)?;
    let purpose: AssetReferencePurpose = parse_stored_token(row.get(5)?, 5)?;
    let access_scope: AssetAccessScope = parse_stored_token(row.get(6)?, 6)?;
    let owner_project_id = parse_optional_stored_id::<ProjectId>(row.get(7)?, 7)?;
    let attached_by: String = row.get(8)?;
    let created_at_ms: i64 = row.get(9)?;
    Ok(ProjectAssetReference {
        reference_id,
        workspace_id,
        project_id,
        asset_id,
        content_hash,
        purpose,
        access_scope,
        owner_project_id,
        attached_by,
        created_at_ms,
    })
}

fn component_pack_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<RegisteredComponentPack> {
    let pack_id = parse_stored_id::<PackId>(row.get(0)?, 0)?;
    let version: String = row.get(1)?;
    let content_hash = parse_stored_hash(row.get(2)?, 2)?;
    let manifest: ComponentPackManifest = parse_stored_json(row.get(3)?, 3)?;
    let review_ref: String = row.get(4)?;
    let registered_at_ms: i64 = row.get(5)?;
    let lifecycle_state: CapabilityPackLifecycleState = parse_stored_token(row.get(6)?, 6)?;
    let mut lifecycle_updated_at_ms: i64 = row.get(7)?;
    if lifecycle_updated_at_ms == 0 {
        lifecycle_updated_at_ms = registered_at_ms;
    }
    if manifest.pack_id != pack_id || manifest.version != version {
        return Err(row_error(
            3,
            corrupt("stored component pack manifest does not match its registration key"),
        ));
    }
    let pack = RegisteredComponentPack {
        manifest,
        content_hash,
        review_ref,
        registered_at_ms,
        lifecycle_state,
        lifecycle_updated_at_ms,
    };
    pack.validate().map_err(|error| row_error(3, error))?;
    Ok(pack)
}

fn host_skill_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<HostSkillInstallRecord> {
    let skill_id: String = row.get(0)?;
    let version: String = row.get(1)?;
    let content_hash = parse_stored_hash(row.get(2)?, 2)?;
    let license_identifier: String = row.get(3)?;
    let license_notice: Option<String> = row.get(4)?;
    let sbom_hash = parse_stored_hash(row.get(5)?, 5)?;
    let state: CapabilityPackLifecycleState = parse_stored_token(row.get(6)?, 6)?;
    let installed_at_ms: i64 = row.get(7)?;
    let updated_at_ms: i64 = row.get(8)?;
    let record = HostSkillInstallRecord {
        skill_id,
        version,
        content_hash,
        supply_chain: CapabilityPackSupplyChain {
            license_identifier,
            license_notice,
            sbom_hash,
        },
        state,
        installed_at_ms,
        updated_at_ms,
    };
    record.validate().map_err(|error| row_error(3, error))?;
    Ok(record)
}

fn representation_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Representation> {
    let representation_id: String = row.get(0)?;
    let asset_id = parse_stored_id::<AssetId>(row.get(1)?, 1)?;
    let artifact_id = parse_optional_stored_id::<ArtifactId>(row.get(2)?, 2)?;
    let content_hash = parse_stored_hash(row.get(3)?, 3)?;
    let purpose: String = row.get(4)?;
    let representation_kind: RepresentationKind = parse_stored_token(row.get(5)?, 5)?;
    let media_type: String = row.get(6)?;
    let created_at_ms: i64 = row.get(7)?;
    Ok(Representation {
        representation_id,
        asset_id,
        artifact_id,
        content_hash,
        purpose,
        media_type,
        created_at_ms,
        representation_kind,
    })
}

fn asset_usage_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AssetUsage> {
    let usage_id: String = row.get(0)?;
    let asset_id = parse_stored_id::<AssetId>(row.get(1)?, 1)?;
    let content_hash = parse_stored_hash(row.get(2)?, 2)?;
    let representation_id: Option<String> = row.get(3)?;
    let purpose: String = row.get(4)?;
    let project_id = parse_optional_stored_id::<ProjectId>(row.get(5)?, 5)?;
    let revision_id = parse_optional_stored_id::<RevisionId>(row.get(6)?, 6)?;
    let created_at_ms: i64 = row.get(7)?;
    Ok(AssetUsage {
        usage_id,
        asset_id,
        content_hash,
        representation_id,
        purpose,
        project_id,
        revision_id,
        created_at_ms,
    })
}

fn asset_relation_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AssetRelation> {
    let relation_id: String = row.get(0)?;
    let from_asset_id = parse_stored_id::<AssetId>(row.get(1)?, 1)?;
    let from_content_hash = parse_stored_hash(row.get(2)?, 2)?;
    let to_asset_id = parse_stored_id::<AssetId>(row.get(3)?, 3)?;
    let to_content_hash = parse_stored_hash(row.get(4)?, 4)?;
    let relation_kind: AssetRelationKind = parse_stored_token(row.get(5)?, 5)?;
    let project_id = parse_optional_stored_id::<ProjectId>(row.get(6)?, 6)?;
    let revision_id = parse_optional_stored_id::<RevisionId>(row.get(7)?, 7)?;
    let created_at_ms: i64 = row.get(8)?;
    Ok(AssetRelation {
        relation_id,
        from_asset_id,
        from_content_hash,
        to_asset_id,
        to_content_hash,
        relation_kind,
        project_id,
        revision_id,
        created_at_ms,
    })
}

fn import_session_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ImportSession> {
    let import_id = parse_stored_id::<ImportSessionId>(row.get(0)?, 0)?;
    let job_id = parse_stored_id::<JobId>(row.get(1)?, 1)?;
    let plan_id = parse_stored_id::<PlanId>(row.get(2)?, 2)?;
    let source_kind: ImportSourceKind = parse_stored_token(row.get(3)?, 3)?;
    let source_name: String = row.get(4)?;
    let purpose: SourceFetchPurpose = parse_stored_token(row.get(5)?, 5)?;
    let state: ImportSessionState = parse_stored_token(row.get(6)?, 6)?;
    let asset_id = parse_optional_stored_id::<AssetId>(row.get(7)?, 7)?;
    let content_hash = parse_optional_stored_hash(row.get(8)?, 8)?;
    let media_type: Option<String> = row.get(9)?;
    let byte_len = match row.get::<_, Option<i64>>(10)? {
        Some(value) => Some(parse_u64(value, 10)?),
        None => None,
    };
    let error: Option<String> = row.get(11)?;
    let created_at_ms: i64 = row.get(12)?;
    let closed_at_ms: Option<i64> = row.get(13)?;
    Ok(ImportSession {
        import_id,
        job_id,
        plan_id,
        source_kind,
        source_name,
        purpose,
        state,
        asset_id,
        content_hash,
        media_type,
        byte_len,
        error,
        created_at_ms,
        closed_at_ms,
    })
}

fn artifact_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Artifact> {
    let artifact_id = parse_stored_id::<ArtifactId>(row.get(0)?, 0)?;
    let content_hash = parse_stored_hash(row.get(1)?, 1)?;
    let media_type: String = row.get(2)?;
    let byte_len = parse_u64(row.get(3)?, 3)?;
    let kind: ArtifactKind = parse_stored_token(row.get(4)?, 4)?;
    let created_at_ms: i64 = row.get(5)?;
    Ok(Artifact {
        artifact_id,
        content_hash,
        media_type,
        byte_len,
        kind,
        created_at_ms,
    })
}

fn knowledge_tokens(entry: &KnowledgeEntry) -> CoreResult<(String, String, String)> {
    let kind = encode_token(&entry.kind, "knowledge kind")?;
    let scope = encode_token(&entry.scope, "knowledge scope")?;
    let status = encode_token(&entry.status, "knowledge status")?;
    Ok((kind, scope, status))
}

fn knowledge_entry_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<KnowledgeEntry> {
    let knowledge_id = parse_stored_id::<KnowledgeEntryId>(row.get(0)?, 0)?;
    let kind: KnowledgeKind = parse_stored_token(row.get(1)?, 1)?;
    let scope: KnowledgeScope = parse_stored_token(row.get(2)?, 2)?;
    let project_id = parse_optional_stored_id::<ProjectId>(row.get(3)?, 3)?;
    let source_ref: String = row.get(4)?;
    let source_hash = parse_stored_hash(row.get(5)?, 5)?;
    let locator: String = row.get(6)?;
    let version = parse_u32(row.get(7)?, 7)?;
    let status: KnowledgeStatus = parse_stored_token(row.get(8)?, 8)?;
    let applicability: KnowledgeApplicability = parse_stored_json(row.get(9)?, 9)?;
    let rights_ref: String = row.get(10)?;
    let review_ref: Option<String> = row.get(11)?;
    let title: String = row.get(12)?;
    let body: String = row.get(13)?;
    let tags: Vec<String> = parse_stored_json(row.get(14)?, 14)?;
    let keywords: Vec<String> = parse_stored_json(row.get(15)?, 15)?;
    let created_at_ms: i64 = row.get(16)?;
    let updated_at_ms: i64 = row.get(17)?;
    let trust_tier: KnowledgeTrustTier = parse_stored_token(row.get(18)?, 18)?;
    Ok(KnowledgeEntry {
        knowledge_id,
        kind,
        scope,
        project_id,
        source_ref,
        source_hash,
        locator,
        version,
        status,
        trust_tier,
        applicability,
        rights_ref,
        review_ref,
        title,
        body,
        tags,
        keywords,
        created_at_ms,
        updated_at_ms,
    })
}

fn retention_root_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ContentRetentionRoot> {
    let target_kind: String = row.get(0)?;
    let target_id: String = row.get(1)?;
    let target = match target_kind.as_str() {
        "asset" => RetentionTarget::Asset {
            asset_id: parse_stored_id::<AssetId>(target_id, 1)?,
        },
        "artifact" => RetentionTarget::Artifact {
            artifact_id: parse_stored_id::<ArtifactId>(target_id, 1)?,
        },
        _ => {
            return Err(row_error(
                0,
                CoreError::new(
                    ErrorCode::Database,
                    format!("invalid retention target kind {target_kind:?}"),
                )
                .with_stage("storage.sqlite"),
            ))
        }
    };
    let kind: RetentionRootKind = parse_stored_token(row.get(2)?, 2)?;
    let reason: String = row.get(3)?;
    let created_by: String = row.get(4)?;
    let created_at_ms: i64 = row.get(5)?;
    Ok(ContentRetentionRoot {
        target,
        kind,
        reason,
        created_by,
        created_at_ms,
    })
}

fn job_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Job> {
    let job_id = parse_stored_id::<JobId>(row.get(0)?, 0)?;
    let plan_id = parse_stored_id::<PlanId>(row.get(1)?, 1)?;
    let plan_hash = parse_stored_hash(row.get(2)?, 2)?;
    let kind: JobKind = parse_stored_token(row.get(3)?, 3)?;
    let state: JobState = parse_stored_token(row.get(4)?, 4)?;
    let progress: JobProgress = parse_stored_json(row.get(5)?, 5)?;
    let cancel_requested: bool = row.get(6)?;
    let aggregate_version = parse_u64(row.get(7)?, 7)?;
    let created_at_ms: i64 = row.get(8)?;
    let updated_at_ms: i64 = row.get(9)?;
    let terminal_reason: Option<String> = row.get(10)?;
    Ok(Job {
        job_id,
        plan_id,
        plan_hash,
        kind,
        state,
        progress,
        cancel_requested,
        aggregate_version,
        created_at_ms,
        updated_at_ms,
        terminal_reason,
    })
}

fn attempt_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<JobNodeAttempt> {
    let job_id = parse_stored_id::<JobId>(row.get(0)?, 0)?;
    let plan_node_id = parse_stored_id::<NodeId>(row.get(1)?, 1)?;
    let attempt_no = parse_u32(row.get(2)?, 2)?;
    let state: AttemptState = parse_stored_token(row.get(3)?, 3)?;
    let lease_epoch = parse_u64(row.get(4)?, 4)?;
    let lease_ref = parse_optional_stored_id::<LeaseId>(row.get(5)?, 5)?;
    let checkpoint_ref = parse_optional_stored_hash(row.get(6)?, 6)?;
    let result_refs: Vec<ArtifactRef> = parse_stored_json(row.get(7)?, 7)?;
    let error_json: Option<String> = row.get(8)?;
    let error = match error_json {
        Some(text) => Some(parse_stored_json::<CoreError>(text, 8)?),
        None => None,
    };
    let started_at_ms: Option<i64> = row.get(9)?;
    let ended_at_ms: Option<i64> = row.get(10)?;
    Ok(JobNodeAttempt {
        job_id,
        plan_node_id,
        attempt_no,
        state,
        lease_epoch,
        lease_ref,
        checkpoint_ref,
        result_refs,
        error,
        started_at_ms,
        ended_at_ms,
    })
}

fn remote_operation_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<RemoteOperation> {
    let operation_id: String = row.get(0)?;
    let job_id = parse_stored_id::<JobId>(row.get(1)?, 1)?;
    let plan_node_id = parse_stored_id::<NodeId>(row.get(2)?, 2)?;
    let attempt_no = parse_u32(row.get(3)?, 3)?;
    let lease_epoch = parse_u64(row.get(4)?, 4)?;
    let provider: String = row.get(5)?;
    let request_fingerprint = parse_stored_hash(row.get(6)?, 6)?;
    let provider_task_id: Option<String> = row.get(7)?;
    let state: autov_contracts::job::RemoteOperationState = parse_stored_token(row.get(8)?, 8)?;
    let budget_entry_id: String = row.get(9)?;
    let created_at_ms: i64 = row.get(10)?;
    let updated_at_ms: i64 = row.get(11)?;
    let resolved_at_ms: Option<i64> = row.get(12)?;
    let error_json: Option<String> = row.get(13)?;
    let error = match error_json {
        Some(text) => Some(parse_stored_json::<CoreError>(text, 13)?),
        None => None,
    };
    Ok(RemoteOperation {
        operation_id,
        job_id,
        plan_node_id,
        attempt_no,
        lease_epoch,
        provider,
        request_fingerprint,
        provider_task_id,
        state,
        budget_entry_id,
        created_at_ms,
        updated_at_ms,
        resolved_at_ms,
        error,
    })
}

fn lease_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Lease> {
    let lease_id = parse_stored_id::<LeaseId>(row.get(0)?, 0)?;
    let job_id = parse_stored_id::<JobId>(row.get(1)?, 1)?;
    let plan_node_id = parse_stored_id::<NodeId>(row.get(2)?, 2)?;
    let attempt_no = parse_u32(row.get(3)?, 3)?;
    let lease_epoch = parse_u64(row.get(4)?, 4)?;
    let expires_at_ms: i64 = row.get(5)?;
    Ok(Lease {
        lease_id,
        job_id,
        plan_node_id,
        attempt_no,
        lease_epoch,
        expires_at_ms,
    })
}

impl OutboxRepository for SqliteRepositories<'_, '_> {
    fn insert_event(&mut self, event: &EventEnvelope) -> CoreResult<()> {
        event.validate()?;
        let event_json = encode_json(event, "event envelope")?;
        self.transaction
            .execute(
                "INSERT INTO event_outbox
                    (event_id, event_type, occurred_at_ms, event_json, dispatched_at_ms)
                 VALUES (?1, ?2, ?3, ?4, NULL)",
                params![
                    event.event_id.as_str(),
                    event.event_type.as_str(),
                    event.occurred_at_ms,
                    event_json.as_str()
                ],
            )
            .map_err(|error| sqlite_error("insert outbox event", error))?;
        Ok(())
    }

    fn get_event(&mut self, event_id: &str) -> CoreResult<Option<EventEnvelope>> {
        let event = self
            .transaction
            .query_row(
                "SELECT event_json FROM event_outbox WHERE event_id = ?1",
                params![event_id],
                |row| parse_stored_json::<EventEnvelope>(row.get(0)?, 0),
            )
            .optional()
            .map_err(|error| sqlite_error("read outbox event", error))?;
        if let Some(event) = &event {
            event.validate()?;
            if event.event_id != event_id {
                return Err(corrupt(format!(
                    "outbox row {event_id} contains event {}",
                    event.event_id
                )));
            }
        }
        Ok(event)
    }

    fn list_pending_events(&mut self, limit: usize) -> CoreResult<Vec<EventEnvelope>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let limit = i64::try_from(limit).map_err(|_| {
            CoreError::validation("outbox pending limit exceeds the SQLite row limit")
        })?;
        let mut statement = self
            .transaction
            .prepare(
                "SELECT event_json FROM event_outbox
                 WHERE dispatched_at_ms IS NULL
                 ORDER BY occurred_at_ms, event_id
                 LIMIT ?1",
            )
            .map_err(|error| sqlite_error("prepare pending outbox query", error))?;
        let rows = statement
            .query_map(params![limit], |row| {
                parse_stored_json::<EventEnvelope>(row.get(0)?, 0)
            })
            .map_err(|error| sqlite_error("query pending outbox events", error))?;
        let mut events = Vec::new();
        for row in rows {
            let event = row.map_err(|error| sqlite_error("read pending outbox event", error))?;
            event.validate()?;
            events.push(event);
        }
        Ok(events)
    }

    fn mark_event_dispatched(&mut self, event_id: &str, dispatched_at_ms: i64) -> CoreResult<bool> {
        let updated = self
            .transaction
            .execute(
                "UPDATE event_outbox
                 SET dispatched_at_ms = ?1
                 WHERE event_id = ?2 AND dispatched_at_ms IS NULL",
                params![dispatched_at_ms, event_id],
            )
            .map_err(|error| sqlite_error("mark outbox event dispatched", error))?;
        Ok(updated == 1)
    }

    fn was_event_consumed(&mut self, event_id: &str, consumer: &str) -> CoreResult<bool> {
        let consumed: i64 = self
            .transaction
            .query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM event_deliveries
                    WHERE event_id = ?1 AND consumer = ?2
                 )",
                params![event_id, consumer],
                |row| row.get(0),
            )
            .map_err(|error| sqlite_error("read event delivery", error))?;
        Ok(consumed != 0)
    }

    fn record_event_consumed(
        &mut self,
        event_id: &str,
        consumer: &str,
        consumed_at_ms: i64,
    ) -> CoreResult<bool> {
        let inserted = self
            .transaction
            .execute(
                "INSERT OR IGNORE INTO event_deliveries (event_id, consumer, consumed_at_ms)
                 VALUES (?1, ?2, ?3)",
                params![event_id, consumer, consumed_at_ms],
            )
            .map_err(|error| sqlite_error("record event delivery", error))?;
        Ok(inserted == 1)
    }

    fn latest_event_cursor(&mut self) -> CoreResult<Option<EventCursor>> {
        let cursor = self
            .transaction
            .query_row(
                "SELECT occurred_at_ms, event_id
                 FROM event_outbox
                 ORDER BY occurred_at_ms DESC, event_id DESC
                 LIMIT 1",
                [],
                |row| {
                    Ok(EventCursor {
                        occurred_at_ms: row.get(0)?,
                        event_id: row.get(1)?,
                    })
                },
            )
            .optional()
            .map_err(|error| sqlite_error("read latest event cursor", error))?;
        if let Some(cursor) = &cursor {
            cursor.validate()?;
        }
        Ok(cursor)
    }

    fn list_events_after(
        &mut self,
        cursor: &EventCursor,
        limit: usize,
    ) -> CoreResult<Vec<EventEnvelope>> {
        cursor.validate()?;
        if limit == 0 {
            return Ok(Vec::new());
        }
        let limit = i64::try_from(limit)
            .map_err(|_| CoreError::validation("event page limit exceeds the SQLite row limit"))?;
        let mut statement = self
            .transaction
            .prepare(
                "SELECT event_json
                 FROM event_outbox
                 WHERE occurred_at_ms > ?1
                    OR (occurred_at_ms = ?1 AND event_id > ?2)
                 ORDER BY occurred_at_ms, event_id
                 LIMIT ?3",
            )
            .map_err(|error| sqlite_error("prepare event cursor query", error))?;
        let rows = statement
            .query_map(
                params![cursor.occurred_at_ms, cursor.event_id, limit],
                |row| parse_stored_json::<EventEnvelope>(row.get(0)?, 0),
            )
            .map_err(|error| sqlite_error("query events after cursor", error))?;
        let mut events = Vec::new();
        for row in rows {
            let event = row.map_err(|error| sqlite_error("read event after cursor", error))?;
            event.validate()?;
            events.push(event);
        }
        Ok(events)
    }
}

impl SegmentCacheRepository for SqliteRepositories<'_, '_> {
    fn get_segment_cache(
        &mut self,
        cache_key: &str,
    ) -> CoreResult<Option<StoredSegmentCacheEntry>> {
        let row = self
            .transaction
            .query_row(
                "SELECT cache_key, dependency_json, job_id, artifact_id, content_hash, plan_node_id, created_at_ms
                 FROM segment_cache WHERE cache_key = ?1",
                params![cache_key],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, i64>(6)?,
                    ))
                },
            )
            .optional()
            .map_err(|error| sqlite_error("read segment cache", error))?;
        let Some((
            cache_key,
            dependency_json,
            job_id,
            artifact_id,
            content_hash,
            plan_node_id,
            created_at_ms,
        )) = row
        else {
            return Ok(None);
        };
        Ok(Some(StoredSegmentCacheEntry {
            cache_key,
            dependency_json,
            job_id: JobId::new(job_id)?,
            artifact_id: ArtifactId::new(artifact_id)?,
            content_hash: ContentHash::new(content_hash)?,
            plan_node_id: NodeId::new(plan_node_id)?,
            created_at_ms,
        }))
    }

    fn insert_segment_cache(&mut self, entry: &StoredSegmentCacheEntry) -> CoreResult<()> {
        self.transaction
            .execute(
                "INSERT OR REPLACE INTO segment_cache (
                    cache_key, dependency_json, job_id, artifact_id, content_hash, plan_node_id, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    entry.cache_key.as_str(),
                    entry.dependency_json.as_str(),
                    entry.job_id.as_str(),
                    entry.artifact_id.as_str(),
                    entry.content_hash.as_str(),
                    entry.plan_node_id.as_str(),
                    entry.created_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert segment cache", error))?;
        Ok(())
    }

    fn delete_segment_cache(&mut self, cache_key: &str) -> CoreResult<bool> {
        let deleted = self
            .transaction
            .execute(
                "DELETE FROM segment_cache WHERE cache_key = ?1",
                params![cache_key],
            )
            .map_err(|error| sqlite_error("delete segment cache", error))?;
        Ok(deleted > 0)
    }
}

impl ExecutionRecordRepository for SqliteRepositories<'_, '_> {
    fn insert_execution_record(
        &mut self,
        record: &ExecutionRecord,
        recorded_at_ms: i64,
    ) -> CoreResult<()> {
        let input_output_hashes =
            encode_json(&record.input_output_hashes, "execution input/output hashes")?;
        let diagnostic_refs = encode_json(&record.diagnostic_refs, "execution diagnostic refs")?;
        let observed_dependencies = encode_json(
            &record.observed_dependencies,
            "execution observed dependencies",
        )?;
        let actual_duration_ms = record
            .actual_duration_ms
            .map(|value| to_sql_unsigned(value, "execution actual duration"))
            .transpose()?;
        self.transaction
            .execute(
                "INSERT OR IGNORE INTO job_execution_records (
                    job_id, plan_hash, node_id, attempt_no, lease_epoch, actual_provider,
                    actual_route, actual_cache_hit, input_output_hashes_json, actual_duration_ms,
                    resource_use, billed_or_unknown_cost, cost_unknown, diagnostic_refs_json,
                    observed_dependencies_json, cache_undeclared, recorded_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
                params![
                    record.job_id.as_str(),
                    record.plan_hash.as_str(),
                    record.node_id.as_str(),
                    i64::from(record.attempt_no),
                    to_sql_unsigned(record.lease_epoch, "execution lease epoch")?,
                    record.actual_provider.as_str(),
                    record.actual_route.as_str(),
                    if record.actual_cache_hit {
                        1_i64
                    } else {
                        0_i64
                    },
                    input_output_hashes.as_str(),
                    actual_duration_ms,
                    record.resource_use.as_deref(),
                    record.billed_or_unknown_cost,
                    if record.cost_unknown { 1_i64 } else { 0_i64 },
                    diagnostic_refs.as_str(),
                    observed_dependencies.as_str(),
                    if record.cache_undeclared { 1_i64 } else { 0_i64 },
                    recorded_at_ms,
                ],
            )
            .map_err(|error| sqlite_error("insert execution record", error))?;
        Ok(())
    }

    fn list_execution_records(&mut self, job_id: &JobId) -> CoreResult<Vec<ExecutionRecord>> {
        let mut statement = self
            .transaction
            .prepare(
                "SELECT job_id, plan_hash, node_id, attempt_no, lease_epoch, actual_provider,
                        actual_route, actual_cache_hit, input_output_hashes_json,
                        actual_duration_ms, resource_use, billed_or_unknown_cost, cost_unknown,
                        diagnostic_refs_json, observed_dependencies_json, cache_undeclared
                 FROM job_execution_records
                 WHERE job_id = ?1
                 ORDER BY node_id, attempt_no, lease_epoch, actual_cache_hit",
            )
            .map_err(|error| sqlite_error("prepare execution record list", error))?;
        let rows = statement
            .query_map(params![job_id.as_str()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, String>(8)?,
                    row.get::<_, Option<i64>>(9)?,
                    row.get::<_, Option<String>>(10)?,
                    row.get::<_, i64>(11)?,
                    row.get::<_, i64>(12)?,
                    row.get::<_, String>(13)?,
                    row.get::<_, String>(14)?,
                    row.get::<_, i64>(15)?,
                ))
            })
            .map_err(|error| sqlite_error("query execution records", error))?;
        let mut records = Vec::new();
        for row in rows {
            let (
                job_id,
                plan_hash,
                node_id,
                attempt_no,
                lease_epoch,
                actual_provider,
                actual_route,
                actual_cache_hit,
                input_output_hashes_json,
                actual_duration_ms,
                resource_use,
                billed_or_unknown_cost,
                cost_unknown,
                diagnostic_refs_json,
                observed_dependencies_json,
                cache_undeclared,
            ) = row.map_err(|error| sqlite_error("read execution record", error))?;
            let input_output_hashes: Vec<ContentHash> =
                parse_stored_json(input_output_hashes_json, 8)
                    .map_err(|error| sqlite_error("parse execution input/output hashes", error))?;
            let diagnostic_refs: Vec<ContentHash> = parse_stored_json(diagnostic_refs_json, 13)
                .map_err(|error| sqlite_error("parse execution diagnostic refs", error))?;
            let observed_dependencies: Vec<autov_contracts::plan::DependencyRef> =
                parse_stored_json(observed_dependencies_json, 14).map_err(|error| {
                    sqlite_error("parse execution observed dependencies", error)
                })?;
            let actual_duration_ms = actual_duration_ms
                .map(|value| {
                    parse_u64(value, 9)
                        .map_err(|error| sqlite_error("parse execution actual duration", error))
                })
                .transpose()?;
            records.push(ExecutionRecord {
                job_id: JobId::new(job_id)?,
                plan_hash: ContentHash::new(plan_hash)?,
                node_id: NodeId::new(node_id)?,
                attempt_no: parse_u32(attempt_no, 3)
                    .map_err(|error| sqlite_error("parse execution attempt", error))?,
                lease_epoch: parse_u64(lease_epoch, 4)
                    .map_err(|error| sqlite_error("parse execution lease epoch", error))?,
                actual_provider,
                actual_route,
                actual_cache_hit: actual_cache_hit != 0,
                input_output_hashes,
                actual_duration_ms,
                resource_use,
                billed_or_unknown_cost,
                cost_unknown: cost_unknown != 0,
                diagnostic_refs,
                observed_dependencies,
                cache_undeclared: cache_undeclared != 0,
            });
        }
        Ok(records)
    }
}

fn pack_document_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<RegisteredPackDocument> {
    let kind = match row.get::<_, String>(0)?.as_str() {
        "template" => PackDocumentKind::Template,
        "brand" => PackDocumentKind::Brand,
        "scenario_kit" => PackDocumentKind::ScenarioKit,
        "recipe" => PackDocumentKind::Recipe,
        _ => return Err(rusqlite::Error::InvalidQuery),
    };
    let pack_id =
        PackId::new(row.get::<_, String>(1)?).map_err(|_| rusqlite::Error::InvalidQuery)?;
    Ok(RegisteredPackDocument {
        kind,
        pack_id,
        version: row.get(2)?,
        content_hash: ContentHash::new(row.get::<_, String>(3)?)
            .map_err(|_| rusqlite::Error::InvalidQuery)?,
        manifest_json: row.get(4)?,
        review_ref: row.get(5)?,
        registered_at_ms: row.get(6)?,
    })
}

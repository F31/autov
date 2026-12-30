use crate::agent_run::AgentRunRecord;
use crate::analysis::{AnalysisArtifactKind, AnalysisArtifactRecord};
use crate::analysis_chunks::{AnalysisChunkPlan, ChunkCheckpoint};
use crate::capability::{
    CapabilityRegistrySnapshot, LocalImportRequest, LocalImportResult, MediaComposeRequest,
    MediaComposeResult, MediaProbeRequest, MediaProbeResult, RenderSpec, RenderedFrames,
    SourceFetchRequest, SourceFetchResult,
};
use crate::component_pack::RegisteredComponentPack;
use crate::content::{
    Artifact, ArtifactRef, Asset, AssetRelation, AssetUsage, ContentHash, ContentRetentionRoot,
    ImportReport, ImportSession, KnowledgeEntry, Representation, RetentionRootKind,
    RetentionTarget, StoredBlob,
};
use crate::content_library::{
    AssetAccess, AssetReferencePurpose, ProjectAssetReference, StoredAssetReferenceRequest,
};
use crate::delivery::{AcceptanceReport, ExportReceipt};
use crate::delivery_profile::{DeliveryProfile, DeliveryRevision};
use crate::document_content::{DocumentContentKind, DocumentContentReport};
use crate::draft::{DraftKind, EditingDraft, StoredDraftRequest};
use crate::editor::ProjectResumePosition;
use crate::error::CoreResult;
use crate::events::{EventCursor, EventEnvelope};
use crate::ids::{
    ArtifactId, AssetId, DraftId, GrantId, ImportSessionId, JobId, KnowledgeEntryId, LeaseId,
    NamedVersionId, NodeId, PackId, PlanId, ProjectId, ProposalId, RevisionId, WorkspaceId,
};
use crate::job::{ExecutionRecord, Job, JobNodeAttempt, Lease, RemoteOperation};
use crate::media_concat::{MediaConcatRequest, MediaConcatResult};
use crate::media_cut::{MediaCutRequest, MediaCutResult};
use crate::media_decode::{MediaDecodeRequest, MediaDecodeResult};
use crate::media_ops::{MediaOpRequest, MediaOpResult};
use crate::media_overlay::{MediaOverlayRequest, MediaOverlayResult};
use crate::media_subtitle::{MediaSubtitleRequest, MediaSubtitleResult};
use crate::media_transition::{MediaTransitionRequest, MediaTransitionResult};
use crate::pack_document::{PackDocumentKind, RegisteredPackDocument};
use crate::pack_lifecycle::HostSkillInstallRecord;
use crate::plan::{PlanEnvelope, PlanEstimate, ResourceLimits, RouteDecision};
use crate::policy::{ApprovalGrant, BudgetEntry};
use crate::project::{NamedVersion, Project, ProjectOrigin, ProjectState, Revision, VideoGoalSpec};
use crate::proposal::{ProposalDisposition, ProposalRecord, StoredProposalAdoption};
use crate::settings::WorkspaceSettings;
use crate::speech::{SpeechSynthesizeRequest, SpeechSynthesizeResult};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// A bounded cooperative cancellation token passed to providers.
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

/// Identity of the currently executing node attempt, used to attribute
/// provider progress and Worker heartbeat to the owning lease.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AttemptContext {
    pub job_id: JobId,
    pub node_id: NodeId,
    pub attempt_no: u32,
    pub lease_epoch: u64,
    pub lease_id: LeaseId,
}

/// One idempotent command batch result stored by the project component.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StoredIdempotency {
    pub project_id: ProjectId,
    pub actor: String,
    pub idempotency_key: String,
    pub request_digest: ContentHash,
    pub revision_id: RevisionId,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StoredSegmentCacheEntry {
    pub cache_key: String,
    pub dependency_json: String,
    pub job_id: JobId,
    pub artifact_id: ArtifactId,
    pub content_hash: ContentHash,
    pub plan_node_id: NodeId,
    pub created_at_ms: i64,
}

/// Typed storage ports. Implementations share one real Unit of Work
/// transaction; no port exposes SQL, a connection or commit.
pub trait Repositories {
    fn projects(&mut self) -> &mut dyn ProjectRepository;
    fn revisions(&mut self) -> &mut dyn RevisionRepository;
    fn idempotency(&mut self) -> &mut dyn IdempotencyRepository;
    fn content(&mut self) -> &mut dyn ContentRepository;
    fn plans(&mut self) -> &mut dyn PlanRepository;
    fn jobs(&mut self) -> &mut dyn JobRepository;
    fn policy(&mut self) -> &mut dyn PolicyRepository;
    fn outbox(&mut self) -> &mut dyn OutboxRepository;
    fn delivery(&mut self) -> &mut dyn DeliveryRepository;
    fn capabilities(&mut self) -> &mut dyn CapabilityRepository;
    fn render_cache(&mut self) -> &mut dyn SegmentCacheRepository;
    fn execution_records(&mut self) -> &mut dyn ExecutionRecordRepository;
    fn settings(&mut self) -> &mut dyn SettingsRepository;
    fn analysis(&mut self) -> &mut dyn AnalysisRepository;
    fn agent_activity(&mut self) -> &mut dyn AgentRunRepository;
}

pub trait AgentRunRepository {
    fn get_agent_run(&mut self, run_id: &str) -> CoreResult<Option<AgentRunRecord>>;
    fn insert_agent_run(&mut self, run: &AgentRunRecord) -> CoreResult<()>;
    fn update_agent_run(&mut self, run: &AgentRunRecord) -> CoreResult<()>;
    fn list_agent_runs_for_project(
        &mut self,
        project_id: &ProjectId,
    ) -> CoreResult<Vec<AgentRunRecord>>;
}

pub trait UnitOfWork {
    /// Runs `operation` inside one real transaction. A non-Ok result rolls
    /// everything back; the ports cannot commit or start a second transaction.
    fn transaction(
        &mut self,
        operation: &mut dyn FnMut(&mut dyn Repositories) -> CoreResult<()>,
    ) -> CoreResult<()>;
}

pub trait SettingsRepository {
    fn get_workspace_settings(&mut self) -> CoreResult<Option<WorkspaceSettings>>;
    fn upsert_workspace_settings(
        &mut self,
        settings: &WorkspaceSettings,
        updated_at_ms: i64,
    ) -> CoreResult<()>;
}

pub trait AnalysisRepository {
    fn get_analysis_artifact(
        &mut self,
        analysis_version: &str,
        kind: AnalysisArtifactKind,
    ) -> CoreResult<Option<AnalysisArtifactRecord>>;
    fn list_analysis_artifacts(&mut self) -> CoreResult<Vec<AnalysisArtifactRecord>>;
    fn insert_analysis_artifact(&mut self, record: &AnalysisArtifactRecord) -> CoreResult<()>;
    fn update_analysis_artifact(&mut self, record: &AnalysisArtifactRecord) -> CoreResult<()>;
    fn get_analysis_chunk_plan(
        &mut self,
        analysis_version: &str,
    ) -> CoreResult<Option<AnalysisChunkPlan>>;
    fn save_analysis_chunk_plan(&mut self, plan: &AnalysisChunkPlan, now_ms: i64)
        -> CoreResult<()>;
    fn list_chunk_checkpoints(
        &mut self,
        analysis_version: &str,
    ) -> CoreResult<Vec<ChunkCheckpoint>>;
    fn upsert_chunk_checkpoint(
        &mut self,
        checkpoint: &ChunkCheckpoint,
        saved_at_ms: i64,
    ) -> CoreResult<()>;
}

pub trait ProjectRepository {
    fn get_project(&mut self, project_id: &ProjectId) -> CoreResult<Option<Project>>;
    fn list_projects(&mut self, workspace_id: &WorkspaceId) -> CoreResult<Vec<Project>>;
    fn insert_project(&mut self, project: &Project) -> CoreResult<()>;
    #[allow(clippy::too_many_arguments)]
    fn update_head_cas(
        &mut self,
        project_id: &ProjectId,
        expected_head: &RevisionId,
        expected_version: u64,
        new_head: &RevisionId,
        new_revision_number: u64,
        updated_at_ms: i64,
    ) -> CoreResult<bool>;
    #[allow(clippy::too_many_arguments)]
    fn update_metadata_cas(
        &mut self,
        project_id: &ProjectId,
        expected_metadata_version: u64,
        name: &str,
        state: ProjectState,
        recycled_from_state: Option<ProjectState>,
        updated_at_ms: i64,
    ) -> CoreResult<bool>;
    fn update_goal_cas(
        &mut self,
        project_id: &ProjectId,
        expected_metadata_version: u64,
        goal: &VideoGoalSpec,
        updated_at_ms: i64,
    ) -> CoreResult<bool>;
    fn insert_origin(&mut self, origin: &ProjectOrigin) -> CoreResult<()>;
    fn get_origin(&mut self, project_id: &ProjectId) -> CoreResult<Option<ProjectOrigin>>;
    fn insert_named_version(&mut self, version: &NamedVersion) -> CoreResult<()>;
    fn get_named_version(
        &mut self,
        version_id: &NamedVersionId,
    ) -> CoreResult<Option<NamedVersion>>;
    fn list_named_versions(&mut self, project_id: &ProjectId) -> CoreResult<Vec<NamedVersion>>;
    fn get_editing_draft(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        actor_id: &str,
        kind: DraftKind,
        target_key: &str,
    ) -> CoreResult<Option<EditingDraft>>;
    fn insert_editing_draft(&mut self, draft: &EditingDraft) -> CoreResult<()>;
    fn update_editing_draft(&mut self, draft: &EditingDraft, expected_seq: u64)
        -> CoreResult<bool>;
    fn list_editing_drafts(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        actor_id: &str,
    ) -> CoreResult<Vec<EditingDraft>>;
    fn list_editing_drafts_for_actor(
        &mut self,
        workspace_id: &WorkspaceId,
        actor_id: &str,
    ) -> CoreResult<Vec<EditingDraft>>;
    fn list_all_editing_drafts(&mut self) -> CoreResult<Vec<EditingDraft>>;
    fn get_editing_draft_by_id(&mut self, draft_id: &DraftId) -> CoreResult<Option<EditingDraft>>;
    fn delete_editing_draft(&mut self, draft_id: &DraftId, expected_seq: u64) -> CoreResult<bool>;
    fn get_draft_request(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        actor_id: &str,
        request_key: &str,
    ) -> CoreResult<Option<StoredDraftRequest>>;
    fn insert_draft_request(&mut self, request: &StoredDraftRequest) -> CoreResult<()>;
    fn insert_proposal(&mut self, proposal: &ProposalRecord) -> CoreResult<()>;
    fn get_proposal(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        actor_id: &str,
        proposal_id: &ProposalId,
    ) -> CoreResult<Option<ProposalRecord>>;
    fn list_proposals(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        actor_id: &str,
        disposition: Option<ProposalDisposition>,
    ) -> CoreResult<Vec<ProposalRecord>>;
    fn list_all_proposals(
        &mut self,
        disposition: Option<ProposalDisposition>,
    ) -> CoreResult<Vec<ProposalRecord>>;
    fn update_proposal(
        &mut self,
        proposal: &ProposalRecord,
        expected_disposition: ProposalDisposition,
    ) -> CoreResult<bool>;
    fn get_proposal_adoption(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        actor_id: &str,
        idempotency_key: &str,
    ) -> CoreResult<Option<StoredProposalAdoption>>;
    fn insert_proposal_adoption(&mut self, adoption: &StoredProposalAdoption) -> CoreResult<()>;
    fn get_resume_position(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        actor_id: &str,
    ) -> CoreResult<Option<ProjectResumePosition>>;
    fn list_resume_positions_for_actor(
        &mut self,
        workspace_id: &WorkspaceId,
        actor_id: &str,
    ) -> CoreResult<Vec<ProjectResumePosition>>;
    fn upsert_resume_position(&mut self, position: &ProjectResumePosition) -> CoreResult<()>;
}

pub trait RevisionRepository {
    fn get_revision(&mut self, revision_id: &RevisionId) -> CoreResult<Option<Revision>>;
    fn insert_revision(&mut self, revision: &Revision) -> CoreResult<()>;
    fn list_revisions(&mut self) -> CoreResult<Vec<Revision>>;
    fn list_project_revisions(&mut self, project_id: &ProjectId) -> CoreResult<Vec<Revision>>;
}

pub trait IdempotencyRepository {
    fn get(
        &mut self,
        project_id: &ProjectId,
        actor: &str,
        idempotency_key: &str,
    ) -> CoreResult<Option<StoredIdempotency>>;
    fn insert(&mut self, record: &StoredIdempotency) -> CoreResult<()>;
}

pub trait ContentRepository {
    fn get_asset(&mut self, asset_id: &AssetId) -> CoreResult<Option<Asset>>;
    fn list_assets(&mut self) -> CoreResult<Vec<Asset>>;
    fn insert_asset(&mut self, asset: &Asset) -> CoreResult<()>;
    fn update_asset(&mut self, asset: &Asset) -> CoreResult<bool>;
    fn get_asset_access(&mut self, asset_id: &AssetId) -> CoreResult<Option<AssetAccess>>;
    fn upsert_asset_access(&mut self, access: &AssetAccess) -> CoreResult<()>;
    fn get_asset_reference(
        &mut self,
        reference_id: &str,
    ) -> CoreResult<Option<ProjectAssetReference>>;
    fn get_asset_reference_by_key(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        asset_id: &AssetId,
        content_hash: &ContentHash,
        purpose: AssetReferencePurpose,
    ) -> CoreResult<Option<ProjectAssetReference>>;
    fn list_asset_references(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
    ) -> CoreResult<Vec<ProjectAssetReference>>;
    fn list_all_asset_references(&mut self) -> CoreResult<Vec<ProjectAssetReference>>;
    fn insert_asset_reference(&mut self, reference: &ProjectAssetReference) -> CoreResult<()>;
    fn delete_asset_reference(&mut self, reference_id: &str) -> CoreResult<bool>;
    fn get_asset_reference_request(
        &mut self,
        workspace_id: &WorkspaceId,
        project_id: &ProjectId,
        actor_id: &str,
        request_key: &str,
    ) -> CoreResult<Option<StoredAssetReferenceRequest>>;
    fn insert_asset_reference_request(
        &mut self,
        request: &StoredAssetReferenceRequest,
    ) -> CoreResult<()>;
    fn get_component_pack(
        &mut self,
        pack_id: &PackId,
        version: &str,
    ) -> CoreResult<Option<RegisteredComponentPack>>;
    fn list_component_packs(&mut self) -> CoreResult<Vec<RegisteredComponentPack>>;
    fn insert_component_pack(&mut self, pack: &RegisteredComponentPack) -> CoreResult<()>;
    fn update_component_pack_lifecycle(&mut self, pack: &RegisteredComponentPack)
        -> CoreResult<()>;
    fn get_host_skill(
        &mut self,
        skill_id: &str,
        version: &str,
    ) -> CoreResult<Option<HostSkillInstallRecord>>;
    fn list_host_skills(&mut self) -> CoreResult<Vec<HostSkillInstallRecord>>;
    fn insert_host_skill(&mut self, skill: &HostSkillInstallRecord) -> CoreResult<()>;
    fn update_host_skill_lifecycle(&mut self, skill: &HostSkillInstallRecord) -> CoreResult<()>;
    fn get_pack_document(
        &mut self,
        kind: PackDocumentKind,
        pack_id: &PackId,
        version: &str,
    ) -> CoreResult<Option<RegisteredPackDocument>>;
    fn list_pack_documents(
        &mut self,
        kind: PackDocumentKind,
    ) -> CoreResult<Vec<RegisteredPackDocument>>;
    fn insert_pack_document(&mut self, document: &RegisteredPackDocument) -> CoreResult<()>;
    fn get_representation(&mut self, representation_id: &str)
        -> CoreResult<Option<Representation>>;
    fn list_representations(&mut self, asset_id: &AssetId) -> CoreResult<Vec<Representation>>;
    fn insert_representation(&mut self, representation: &Representation) -> CoreResult<()>;
    fn list_asset_usages(&mut self, asset_id: &AssetId) -> CoreResult<Vec<AssetUsage>>;
    fn insert_asset_usage(&mut self, usage: &AssetUsage) -> CoreResult<()>;
    fn list_asset_relations(&mut self, asset_id: &AssetId) -> CoreResult<Vec<AssetRelation>>;
    fn insert_asset_relation(&mut self, relation: &AssetRelation) -> CoreResult<()>;
    fn get_import_session(
        &mut self,
        import_id: &ImportSessionId,
    ) -> CoreResult<Option<ImportSession>>;
    fn get_latest_import_session_for_job(
        &mut self,
        job_id: &JobId,
    ) -> CoreResult<Option<ImportSession>>;
    fn insert_import_session(&mut self, session: &ImportSession) -> CoreResult<()>;
    fn update_import_session(&mut self, session: &ImportSession) -> CoreResult<()>;
    fn get_import_report(&mut self, job_id: &JobId) -> CoreResult<Option<ImportReport>>;
    fn get_import_report_by_import_id(
        &mut self,
        import_id: &ImportSessionId,
    ) -> CoreResult<Option<ImportReport>>;
    fn insert_import_report(&mut self, report: &ImportReport) -> CoreResult<()>;
    fn get_artifact(&mut self, artifact_id: &ArtifactId) -> CoreResult<Option<Artifact>>;
    fn insert_artifact(&mut self, artifact: &Artifact) -> CoreResult<()>;
    fn get_knowledge_entry(
        &mut self,
        knowledge_id: &KnowledgeEntryId,
    ) -> CoreResult<Option<KnowledgeEntry>>;
    fn search_knowledge_entries(
        &mut self,
        project_id: Option<&ProjectId>,
        query: Option<&str>,
        reference: Option<&str>,
    ) -> CoreResult<Vec<KnowledgeEntry>>;
    fn list_all_knowledge_entries(&mut self) -> CoreResult<Vec<KnowledgeEntry>>;
    fn insert_knowledge_entry(&mut self, entry: &KnowledgeEntry) -> CoreResult<()>;
    fn update_knowledge_entry(&mut self, entry: &KnowledgeEntry) -> CoreResult<()>;
    fn list_artifacts(&mut self) -> CoreResult<Vec<Artifact>>;
    fn list_all_representations(&mut self) -> CoreResult<Vec<Representation>>;
    fn delete_representation(&mut self, representation_id: &str) -> CoreResult<bool>;
    fn delete_artifact(&mut self, artifact_id: &ArtifactId) -> CoreResult<bool>;
    fn get_retention_root(
        &mut self,
        target: &RetentionTarget,
        kind: RetentionRootKind,
    ) -> CoreResult<Option<ContentRetentionRoot>>;
    fn list_retention_roots(&mut self) -> CoreResult<Vec<ContentRetentionRoot>>;
    fn insert_retention_root(&mut self, root: &ContentRetentionRoot) -> CoreResult<()>;
    fn delete_retention_root(
        &mut self,
        target: &RetentionTarget,
        kind: RetentionRootKind,
    ) -> CoreResult<bool>;
}

pub trait PlanRepository {
    fn get_plan(&mut self, plan_id: &PlanId) -> CoreResult<Option<PlanEnvelope>>;
    fn insert_plan(&mut self, plan: &PlanEnvelope) -> CoreResult<()>;
    fn list_plans(&mut self) -> CoreResult<Vec<PlanEnvelope>>;
    fn insert_plan_estimate(&mut self, estimate: &PlanEstimate) -> CoreResult<()>;
    fn list_plan_estimates(&mut self, plan_id: &PlanId) -> CoreResult<Vec<PlanEstimate>>;
    fn insert_route_decision(&mut self, decision: &RouteDecision) -> CoreResult<()>;
    fn list_route_decisions(&mut self, plan_id: &PlanId) -> CoreResult<Vec<RouteDecision>>;
}

pub trait JobRepository {
    fn insert_job(&mut self, job: &Job) -> CoreResult<()>;
    fn get_job(&mut self, job_id: &JobId) -> CoreResult<Option<Job>>;
    fn update_job_cas(&mut self, job: &Job, expected_version: u64) -> CoreResult<bool>;
    fn insert_attempt(&mut self, attempt: &JobNodeAttempt) -> CoreResult<()>;
    fn get_attempt(
        &mut self,
        job_id: &JobId,
        node_id: &NodeId,
        attempt_no: u32,
    ) -> CoreResult<Option<JobNodeAttempt>>;
    fn update_attempt(&mut self, attempt: &JobNodeAttempt) -> CoreResult<()>;
    fn insert_lease(&mut self, lease: &Lease) -> CoreResult<()>;
    fn get_lease(&mut self, lease_id: &LeaseId) -> CoreResult<Option<Lease>>;
    fn latest_lease(&mut self, job_id: &JobId, node_id: &NodeId) -> CoreResult<Option<Lease>>;
    fn latest_attempt(
        &mut self,
        job_id: &JobId,
        node_id: &NodeId,
    ) -> CoreResult<Option<JobNodeAttempt>>;
    fn list_expired_active_leases(&mut self, now_ms: i64) -> CoreResult<Vec<Lease>>;
    fn list_active_leases(&mut self) -> CoreResult<Vec<Lease>>;
    fn renew_lease(&mut self, lease: &Lease, new_expires_at_ms: i64) -> CoreResult<bool>;
    fn list_queued_jobs(&mut self) -> CoreResult<Vec<Job>>;
    fn list_jobs(&mut self) -> CoreResult<Vec<Job>>;
    fn list_attempts_for_job(&mut self, job_id: &JobId) -> CoreResult<Vec<JobNodeAttempt>>;
    fn insert_remote_operation(&mut self, operation: &RemoteOperation) -> CoreResult<()>;
    fn get_remote_operation(&mut self, operation_id: &str) -> CoreResult<Option<RemoteOperation>>;
    fn update_remote_operation(&mut self, operation: &RemoteOperation) -> CoreResult<()>;
    fn list_remote_operations_for_job(
        &mut self,
        job_id: &JobId,
    ) -> CoreResult<Vec<RemoteOperation>>;
    fn list_unknown_remote_operations(&mut self, limit: usize) -> CoreResult<Vec<RemoteOperation>>;
}

pub trait PolicyRepository {
    fn insert_grant(&mut self, grant: &ApprovalGrant) -> CoreResult<()>;
    fn get_grant(&mut self, grant_id: &GrantId) -> CoreResult<Option<ApprovalGrant>>;
    fn update_grant(&mut self, grant: &ApprovalGrant) -> CoreResult<()>;
    fn insert_budget_entry(&mut self, entry: &BudgetEntry) -> CoreResult<()>;
    fn get_budget_entry(&mut self, entry_id: &str) -> CoreResult<Option<BudgetEntry>>;
    fn update_budget_entry(&mut self, entry: &BudgetEntry) -> CoreResult<()>;
    fn policy_epoch(&mut self, workspace_id: &WorkspaceId) -> CoreResult<u64>;
    fn advance_policy_epoch(
        &mut self,
        workspace_id: &WorkspaceId,
        expected_epoch: u64,
        next_epoch: u64,
    ) -> CoreResult<bool>;
    fn list_grants_for_plan(&mut self, plan_id: &PlanId) -> CoreResult<Vec<ApprovalGrant>>;
}

pub trait DeliveryRepository {
    fn get_acceptance_report(&mut self, job_id: &JobId) -> CoreResult<Option<AcceptanceReport>>;
    fn insert_acceptance_report(&mut self, report: &AcceptanceReport) -> CoreResult<()>;
    fn update_acceptance_report(&mut self, report: &AcceptanceReport) -> CoreResult<()>;
    fn insert_export_receipt(&mut self, receipt: &ExportReceipt) -> CoreResult<()>;
    fn list_export_receipts(&mut self, job_id: &JobId) -> CoreResult<Vec<ExportReceipt>>;
    fn list_acceptance_reports(&mut self) -> CoreResult<Vec<AcceptanceReport>>;
    fn list_all_export_receipts(&mut self) -> CoreResult<Vec<ExportReceipt>>;
    fn get_delivery_profile(
        &mut self,
        profile_id: &str,
        version: &str,
    ) -> CoreResult<Option<DeliveryProfile>>;
    fn insert_delivery_profile(
        &mut self,
        profile: &DeliveryProfile,
        now_ms: i64,
    ) -> CoreResult<ContentHash>;
    fn get_delivery_revision(
        &mut self,
        delivery_revision_id: &str,
    ) -> CoreResult<Option<DeliveryRevision>>;
    fn insert_delivery_revision(&mut self, revision: &DeliveryRevision) -> CoreResult<()>;
    fn update_delivery_revision(&mut self, revision: &DeliveryRevision) -> CoreResult<()>;
    fn list_delivery_revisions(
        &mut self,
        project_id: &ProjectId,
        revision_id: &RevisionId,
    ) -> CoreResult<Vec<DeliveryRevision>>;
}

pub trait CapabilityRepository {
    fn insert_capability_snapshot(
        &mut self,
        snapshot: &CapabilityRegistrySnapshot,
    ) -> CoreResult<()>;
    fn latest_capability_snapshot(&mut self) -> CoreResult<Option<CapabilityRegistrySnapshot>>;
    fn list_capability_snapshots(&mut self) -> CoreResult<Vec<CapabilityRegistrySnapshot>>;
}

pub trait SegmentCacheRepository {
    fn get_segment_cache(&mut self, cache_key: &str)
        -> CoreResult<Option<StoredSegmentCacheEntry>>;
    fn insert_segment_cache(&mut self, entry: &StoredSegmentCacheEntry) -> CoreResult<()>;
    fn delete_segment_cache(&mut self, cache_key: &str) -> CoreResult<bool>;
}

pub trait ExecutionRecordRepository {
    fn insert_execution_record(
        &mut self,
        record: &ExecutionRecord,
        recorded_at_ms: i64,
    ) -> CoreResult<()>;
    fn list_execution_records(&mut self, job_id: &JobId) -> CoreResult<Vec<ExecutionRecord>>;
}

/// Transactional event outbox. `insert_event` shares the caller's UoW
/// transaction; delivery happens after commit and is at-least-once.
pub trait OutboxRepository {
    fn insert_event(&mut self, event: &EventEnvelope) -> CoreResult<()>;
    fn get_event(&mut self, event_id: &str) -> CoreResult<Option<EventEnvelope>>;
    fn list_pending_events(&mut self, limit: usize) -> CoreResult<Vec<EventEnvelope>>;
    fn mark_event_dispatched(&mut self, event_id: &str, dispatched_at_ms: i64) -> CoreResult<bool>;
    fn was_event_consumed(&mut self, event_id: &str, consumer: &str) -> CoreResult<bool>;
    fn record_event_consumed(
        &mut self,
        event_id: &str,
        consumer: &str,
        consumed_at_ms: i64,
    ) -> CoreResult<bool>;
    fn latest_event_cursor(&mut self) -> CoreResult<Option<EventCursor>>;
    fn list_events_after(
        &mut self,
        cursor: &EventCursor,
        limit: usize,
    ) -> CoreResult<Vec<EventEnvelope>>;
}

/// A content-addressed managed blob store. `put_file` stages/copies a file,
/// verifies its hash and atomically moves it into the managed store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedBlob {
    pub content_hash: ContentHash,
    pub byte_len: u64,
    pub path: PathBuf,
}

pub trait BlobStore {
    fn staging_dir(&self) -> &Path;
    fn put_file(&mut self, source: &Path) -> CoreResult<CommittedBlob>;
    fn path_for(&self, content_hash: &ContentHash) -> CoreResult<PathBuf>;
    /// Reads a committed blob up to `max_bytes` and verifies its content
    /// address before returning the bytes. Missing or corrupt blobs fail
    /// closed instead of returning partial data.
    fn read(&self, content_hash: &ContentHash, max_bytes: u64) -> CoreResult<Vec<u8>>;
    fn validate(&self, content_hash: &ContentHash) -> CoreResult<bool>;
    fn list_blobs(&self) -> CoreResult<Vec<StoredBlob>>;
    fn delete_blob(&mut self, content_hash: &ContentHash) -> CoreResult<bool>;
}

/// Provider/worker ports. Implementations must not depend on UI or storage
/// credentials; the host passes controlled staging inputs and commits outputs.
pub trait Scene2DRenderer: Send + Sync {
    fn render_frames(
        &self,
        spec: &RenderSpec,
        output_dir: &Path,
        cancel: &CancelToken,
    ) -> CoreResult<RenderedFrames>;

    fn render_frames_with_limits(
        &self,
        spec: &RenderSpec,
        output_dir: &Path,
        cancel: &CancelToken,
        limits: &ResourceLimits,
        context: &AttemptContext,
    ) -> CoreResult<RenderedFrames> {
        let _ = limits;
        let _ = context;
        self.render_frames(spec, output_dir, cancel)
    }
}

pub trait MediaProbeProvider: Send + Sync {
    fn probe(
        &self,
        request: &MediaProbeRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaProbeResult>;

    fn probe_with_limits(
        &self,
        request: &MediaProbeRequest,
        cancel: &CancelToken,
        limits: &ResourceLimits,
        context: &AttemptContext,
    ) -> CoreResult<MediaProbeResult> {
        let _ = limits;
        let _ = context;
        self.probe(request, cancel)
    }
}

pub trait MediaComposeProvider: Send + Sync {
    fn compose_frames(
        &self,
        request: &MediaComposeRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaComposeResult>;

    fn compose_frames_with_limits(
        &self,
        request: &MediaComposeRequest,
        cancel: &CancelToken,
        limits: &ResourceLimits,
        context: &AttemptContext,
    ) -> CoreResult<MediaComposeResult> {
        let _ = limits;
        let _ = context;
        self.compose_frames(request, cancel)
    }
}

pub trait MediaCutProvider: Send + Sync {
    fn cut_video(
        &self,
        request: &MediaCutRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaCutResult>;
}

pub trait MediaConcatProvider: Send + Sync {
    fn concat_videos(
        &self,
        request: &MediaConcatRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaConcatResult>;
}

pub trait MediaTransitionProvider: Send + Sync {
    fn transition_videos(
        &self,
        request: &MediaTransitionRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaTransitionResult>;
}

pub trait MediaSubtitleProvider: Send + Sync {
    fn render_subtitles(
        &self,
        request: &MediaSubtitleRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaSubtitleResult>;
}

pub trait MediaOverlayProvider: Send + Sync {
    fn overlay_image(
        &self,
        request: &MediaOverlayRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaOverlayResult>;
}

pub trait MediaDecodeProvider: Send + Sync {
    fn decode_frames(
        &self,
        request: &MediaDecodeRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaDecodeResult>;
}

pub trait MediaOpsProvider: Send + Sync {
    fn execute(&self, request: &MediaOpRequest, cancel: &CancelToken) -> CoreResult<MediaOpResult>;
}

pub trait SourceFetchProvider: Send + Sync {
    fn fetch(
        &self,
        request: &SourceFetchRequest,
        cancel: &CancelToken,
    ) -> CoreResult<SourceFetchResult>;
}

pub trait LocalImportProvider: Send + Sync {
    fn import_local(
        &self,
        request: &LocalImportRequest,
        cancel: &CancelToken,
    ) -> CoreResult<LocalImportResult>;
}

/// A content-only document adapter. Implementations must not render pages,
/// execute document macros, or access external relationships.
pub trait DocumentContentAdapter: Send + Sync {
    fn kind(&self) -> DocumentContentKind;
    fn parser(&self) -> &'static str;
    fn extract(&self, bytes: &[u8]) -> CoreResult<DocumentContentReport>;
}

/// Optional Speech S interface, excluded from the Base provider container and
/// Base gates.
pub trait SpeechSynthesisProvider: Send + Sync {
    fn synthesize(
        &self,
        request: &SpeechSynthesizeRequest,
        cancel: &CancelToken,
    ) -> CoreResult<SpeechSynthesizeResult>;
}

/// Container for the statically wired providers used by the M0 slice.
pub struct Providers {
    pub renderer: Arc<dyn Scene2DRenderer>,
    pub media_probe: Arc<dyn MediaProbeProvider>,
    pub media_compose: Arc<dyn MediaComposeProvider>,
    pub source_fetch: Option<Arc<dyn SourceFetchProvider>>,
    pub local_import: Option<Arc<dyn LocalImportProvider>>,
    pub media_ops: Option<Arc<dyn MediaOpsProvider>>,
}

pub fn artifact_ref(artifact_id: ArtifactId, content_hash: ContentHash) -> ArtifactRef {
    ArtifactRef::new(artifact_id, content_hash)
}

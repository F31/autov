use crate::capability::{CapabilityRegistrySnapshot, FontResource, SourceFetchPurpose};
use crate::checks::{
    CheckIssueRevalidation, CheckSnapshot, ListChecksRequest, RecheckRequest,
    RevalidateCheckIssueRequest,
};
use crate::component_detach::ComponentDetachPreview;
use crate::component_pack::RegisteredComponentPack;
use crate::content::{
    Artifact, ArtifactKind, Asset, AssetRelation, AssetUsage, ContentGcExecution, ContentGcPreview,
    ContentHash, ContentRetentionRoot, DatasetImportSpec, ImportReport, ImportSession,
    KnowledgeEntry, Representation, RetentionRootKind, RetentionTarget,
};
use crate::content_library::{
    AssetAccess, AssetLibraryEntry, AttachAssetRequest, AttachAssetResult, DetachAssetRequest,
    DetachAssetResult, ListProjectAssetsRequest, ProjectAssetEntry, RevokeAssetAccessRequest,
    SearchAssetLibraryRequest, SetAssetAccessScopeRequest,
};
use crate::delivery::{AcceptanceReport, ExportReceipt, ReviewDecision};
use crate::draft::{DraftSaveReceipt, EditingDraft, SaveDraftRequest};
use crate::editor::{ProjectResumePosition, SaveResumePositionRequest};
use crate::error::CoreError;
use crate::events::{EventCursor, EventPage};
use crate::export_binding::{
    ConfirmExportRequest, ExportBinding, PrepareExportRequest, PreparedExport,
};
use crate::ids::{
    ArtifactId, AssetId, ComponentInstanceId, GrantId, JobId, KnowledgeEntryId, PackId, PlanId,
    ProjectId, RevisionId, WorkspaceId,
};
use crate::job::{CancelOutcome, Job};
use crate::observation::{CapabilityDisclosure, CapabilityDisclosureRequest};
use crate::pack_document::{
    PackDocumentKind, RegisteredPackDocument, UpgradePackRequest, UpgradePackResult,
};
use crate::plan::{PlanEnvelope, PlanEstimate, RouteDecision};
use crate::policy::{ApprovalGrant, ApprovalSnapshot, AuthorizationAction};
use crate::project::{
    AdoptPreparedArtifactsRequest, AdoptPreparedArtifactsResult, ApplyCommandsRequest,
    CommandResult, CreateProjectRequest, ForkProjectRequest, NameRevisionRequest, NamedVersion,
    PreviewCommandsRequest, PreviewCommandsResult, Project, ProjectCopyResult, ProjectCreateResult,
    ProjectOrigin, RenameProjectRequest, RestoreNamedVersionRequest, Revision,
    SetProjectStateRequest, UndoLastCommandRequest, UpdateProjectGoalRequest,
};
use crate::project_backup::{
    ProjectBackup, ProjectBackupRequest, RestoreProjectBackupRequest, RestoreProjectBackupResult,
};
use crate::project_cards::{ListProjectsRequest, ProjectCard, ResumeProjectRequest};
use crate::proposal::{
    AdoptProposalRequest, AdoptProposalResult, DismissProposalRequest, PreviewChangeRequest,
    PreviewChangeResult, ProposalRecord,
};
use crate::time::Fps;
use crate::timeline::{ResolveTimelineRequest, ResolvedTimelineView};
use serde::{Deserialize, Serialize};

pub const HOST_PROTOCOL_VERSION: u32 = 24;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostHandshakeRequest {
    pub workspace_id: WorkspaceId,
    pub protocol_version: u32,
    #[serde(default)]
    pub expected_instance_epoch: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HostHandshakeResponse {
    pub accepted: bool,
    #[serde(default)]
    pub workspace_id: Option<WorkspaceId>,
    pub protocol_version: u32,
    pub instance_epoch: u64,
    pub host_version: String,
    #[serde(default)]
    pub error: Option<CoreError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostInfo {
    pub workspace_id: WorkspaceId,
    pub protocol_version: u32,
    pub instance_epoch: u64,
    pub host_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateProbePlanRequest {
    pub source_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateMediaOpPlanRequest {
    pub request: crate::media_ops::MediaOpRequest,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateProductionPlanRequest {
    pub project_id: ProjectId,
    #[serde(default)]
    pub revision_id: Option<RevisionId>,
    pub fps: Fps,
    pub fonts: Vec<FontResource>,
    #[serde(default)]
    pub video_codec: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewFrameRequest {
    pub project_id: ProjectId,
    pub revision_id: RevisionId,
    pub frame_index: u64,
    pub fps: Fps,
    pub fonts: Vec<FontResource>,
    pub actor_id: String,
    pub request_key: String,
}

impl PreviewFrameRequest {
    pub fn validate(&self) -> crate::error::CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(crate::error::CoreError::validation(
                "preview frame actor must not be empty",
            ));
        }
        crate::project::validate_idempotency_key(&self.request_key)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateImportPlanRequest {
    pub url: String,
    pub purpose: SourceFetchPurpose,
    pub access_right_confirmed: bool,
    pub use_right_confirmed: bool,
    pub declarant: String,
    pub max_bytes: u64,
    pub acquired_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateLocalImportPlanRequest {
    pub source_path: String,
    pub purpose: SourceFetchPurpose,
    pub access_right_confirmed: bool,
    pub use_right_confirmed: bool,
    pub declarant: String,
    pub max_bytes: u64,
    pub acquired_at_ms: i64,
    #[serde(default)]
    pub dataset: Option<DatasetImportSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterKnowledgePackRequest {
    pub source_path: String,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    pub access_right_confirmed: bool,
    pub use_right_confirmed: bool,
    pub declarant: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterComponentPackRequest {
    pub source_path: String,
    pub review_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetComponentPackLifecycleRequest {
    pub pack_id: crate::ids::PackId,
    pub version: String,
    pub state: crate::pack_lifecycle::CapabilityPackLifecycleState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallHostSkillRequest {
    pub skill: crate::pack_lifecycle::HostSkillInstallRecord,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetHostSkillLifecycleRequest {
    pub skill_id: String,
    pub version: String,
    pub state: crate::pack_lifecycle::CapabilityPackLifecycleState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterPackDocumentRequest {
    pub kind: PackDocumentKind,
    pub source_path: String,
    pub review_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GetPackDocumentRequest {
    pub kind: PackDocumentKind,
    pub pack_id: PackId,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListPackDocumentsRequest {
    pub kind: PackDocumentKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchKnowledgeRequest {
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevokeKnowledgeEntryRequest {
    pub knowledge_id: KnowledgeEntryId,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddContentRetentionRootRequest {
    pub target: RetentionTarget,
    pub kind: RetentionRootKind,
    pub reason: String,
    pub actor: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveContentRetentionRootRequest {
    pub target: RetentionTarget,
    pub kind: RetentionRootKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewComponentDetachRequest {
    pub revision_id: RevisionId,
    pub instance_id: ComponentInstanceId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecuteContentGcRequest {
    pub preview_hash: ContentHash,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadEventsRequest {
    #[serde(default)]
    pub cursor: Option<EventCursor>,
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateAcceptanceReportRequest {
    pub job_id: JobId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordAcceptanceReviewRequest {
    pub job_id: JobId,
    pub decision: ReviewDecision,
    pub actor: String,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportArtifactRequest {
    pub job_id: JobId,
    pub artifact_id: ArtifactId,
    pub target_path: String,
    pub overwrite: bool,
    pub actor: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartJobRequest {
    pub plan_id: PlanId,
    pub actor: String,
    pub idempotency_key: String,
    #[serde(default)]
    pub grant_ids: Vec<GrantId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IssueApprovalGrantRequest {
    pub grant_id: GrantId,
    pub plan_id: PlanId,
    pub actor: String,
    pub action: AuthorizationAction,
    pub remaining_uses: u32,
    #[serde(default)]
    pub expires_at_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobStarted {
    pub job: Job,
    pub created: bool,
}

/// Receipt for a requested preview frame. The job runs the single-frame
/// Preview plan and its derived PNG artifact stays outside delivery roots.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewFrameStarted {
    pub plan_id: PlanId,
    pub frame_index: u64,
    pub job: Job,
    pub created: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactView {
    pub artifact: Artifact,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobResult {
    pub job: Job,
    pub artifacts: Vec<ArtifactView>,
    #[serde(default)]
    pub import_report: Option<ImportReport>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetDetail {
    pub asset: Asset,
    #[serde(default)]
    pub representations: Vec<Representation>,
    #[serde(default)]
    pub usages: Vec<AssetUsage>,
    #[serde(default)]
    pub relations: Vec<AssetRelation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactViewRequest {
    pub artifact_id: ArtifactId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactShared {
    pub artifact_id: ArtifactId,
    pub content_hash: String,
    pub media_type: String,
    pub byte_len: u64,
    pub kind: ArtifactKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
pub enum HostRequest {
    Info,
    ProjectCreate(Box<CreateProjectRequest>),
    ProjectGet {
        project_id: ProjectId,
    },
    ProjectList {
        workspace_id: WorkspaceId,
    },
    ListProjects(ListProjectsRequest),
    ResumeProject(ResumeProjectRequest),
    RevisionGet {
        revision_id: RevisionId,
    },
    ResolveTimeline(ResolveTimelineRequest),
    SaveDraft(SaveDraftRequest),
    ListEditingDrafts {
        workspace_id: WorkspaceId,
        project_id: ProjectId,
        actor_id: String,
    },
    SaveResumePosition(SaveResumePositionRequest),
    GetResumePosition {
        workspace_id: WorkspaceId,
        project_id: ProjectId,
        actor_id: String,
    },
    PreviewChange(PreviewChangeRequest),
    AdoptProposal(AdoptProposalRequest),
    DismissProposal(DismissProposalRequest),
    RenameProject(RenameProjectRequest),
    UpdateProjectGoal(UpdateProjectGoalRequest),
    NameRevision(NameRevisionRequest),
    ForkProject(ForkProjectRequest),
    RestoreNamedVersion(RestoreNamedVersionRequest),
    SetProjectState(SetProjectStateRequest),
    ListNamedVersions {
        project_id: ProjectId,
    },
    GetProjectOrigin {
        project_id: ProjectId,
    },
    CreateProjectBackup(ProjectBackupRequest),
    RestoreProjectBackup(Box<RestoreProjectBackupRequest>),
    SearchAssetLibrary(SearchAssetLibraryRequest),
    AttachAsset(AttachAssetRequest),
    DetachAsset(DetachAssetRequest),
    ListProjectAssets(ListProjectAssetsRequest),
    SetAssetAccessScope(SetAssetAccessScopeRequest),
    RevokeAssetAccess(RevokeAssetAccessRequest),
    ListChecks(ListChecksRequest),
    Recheck(RecheckRequest),
    RevalidateCheckIssue(RevalidateCheckIssueRequest),
    PrepareExport(PrepareExportRequest),
    ConfirmExport(ConfirmExportRequest),
    ApplyCommands(ApplyCommandsRequest),
    PreviewCommands(PreviewCommandsRequest),
    UndoLastCommand(UndoLastCommandRequest),
    PreviewComponentDetach(PreviewComponentDetachRequest),
    AdoptPreparedArtifacts(AdoptPreparedArtifactsRequest),
    CreateProbePlan(CreateProbePlanRequest),
    CreateMediaOpPlan(CreateMediaOpPlanRequest),
    CreateProductionPlan(CreateProductionPlanRequest),
    PreviewFrame(PreviewFrameRequest),
    CreateImportPlan(CreateImportPlanRequest),
    CreateLocalImportPlan(CreateLocalImportPlanRequest),
    GetPlan {
        plan_id: PlanId,
    },
    IssueApprovalGrant(IssueApprovalGrantRequest),
    RevokeApprovalGrant {
        grant_id: GrantId,
    },
    StartJob(StartJobRequest),
    ListProjectJobs {
        workspace_id: WorkspaceId,
        project_id: ProjectId,
    },
    StartPreparation(StartJobRequest),
    StartProduction(StartJobRequest),
    GetJob {
        job_id: JobId,
    },
    CancelJob {
        job_id: JobId,
    },
    GetJobResult {
        job_id: JobId,
    },
    GetImportReport {
        job_id: JobId,
    },
    GetImportSession {
        job_id: JobId,
    },
    GetArtifact(ArtifactViewRequest),
    GetAsset {
        asset_id: AssetId,
    },
    ListAssets,
    RegisterComponentPack(RegisterComponentPackRequest),
    SetComponentPackLifecycle(SetComponentPackLifecycleRequest),
    InstallHostSkill(InstallHostSkillRequest),
    GetHostSkill {
        skill_id: String,
        version: String,
    },
    ListHostSkills,
    SetHostSkillLifecycle(SetHostSkillLifecycleRequest),
    GetWorkspaceSettings,
    UpdateWorkspaceSettings(crate::settings::WorkspaceSettings),
    SaveUserPreference(crate::settings::SaveUserPreferenceRequest),
    ListUserPreferences(crate::settings::ListUserPreferencesRequest),
    DeleteUserPreference(crate::settings::DeleteUserPreferenceRequest),
    GetAnalysisArtifact {
        analysis_version: String,
        kind: crate::analysis::AnalysisArtifactKind,
    },
    ListAnalysisArtifacts,
    StoreAnalysisArtifact(crate::analysis::AnalysisArtifactRecord),
    AdoptClipCandidate(crate::analysis::AdoptClipCandidateRequest),
    RegisterAuthorSubtitle(crate::analysis::RegisterAuthorSubtitleRequest),
    GenerateClipCandidates(crate::analysis::GenerateClipCandidatesRequest),
    PlanAnalysisChunks(crate::analysis_chunks::PlanAnalysisChunksRequest),
    GetAnalysisChunkPlan {
        analysis_version: String,
    },
    SaveAnalysisChunkCheckpoint(crate::analysis_chunks::ChunkCheckpoint),
    ResumeAnalysisPlan {
        analysis_version: String,
    },
    BuildReframePlans(crate::analysis_reframe::BuildReframePlansRequest),
    EvaluateQualityChecks(crate::quality_checks::EvaluateQualityChecksRequest),
    BuildContextBundle(crate::context_builder::BuildContextBundleRequest),
    BuildProjectContextBundle(crate::context_builder::BuildContextBundleRequest),
    CreateAgentRun(Box<crate::agent_run::AgentRunRecord>),
    GetAgentRun {
        run_id: String,
    },
    UpdateAgentRun(Box<crate::agent_run::AgentRunRecord>),
    RecordAgentRunStep(crate::agent_run::AgentRunStepRequest),
    InvokeAgentTool {
        run_id: String,
        call: crate::mcp::McpToolCall,
    },
    ListProjectAgentRuns {
        project_id: ProjectId,
    },
    ResumeAgentRun {
        run_id: String,
    },
    CancelAgentRun {
        run_id: String,
    },
    ResolveSemanticTarget(crate::semantic::ResolveSemanticTargetRequest),
    ResolveComponentSemanticTarget(crate::semantic::ResolveComponentSemanticTargetRequest),
    CompareComponentSemanticVersions(crate::semantic::CompareComponentSemanticVersionsRequest),
    CompileRevisionPrerequisites(crate::prerequisite::RevisionPrerequisiteRequest),
    CreateRevisionPrerequisitePlan(crate::prerequisite::RevisionPrerequisitePlanRequest),
    GetJobObservation(crate::observation::JobObservationRequest),
    GetAcceptanceObservation(crate::observation::AcceptanceObservationRequest),
    GetImportObservation(crate::observation::ImportObservationRequest),
    GetExecutionObservation(crate::observation::ExecutionObservationRequest),
    GetPreviewObservation(crate::observation::PreviewObservationRequest),
    GetIssueObservation(crate::observation::IssueObservationRequest),
    GetArtifactObservation(crate::observation::ArtifactObservationRequest),
    GetObservationDetail(crate::observation::ObservationDetailRequest),
    GetExperienceStatistics(crate::experience::ExperienceStatisticsRequest),
    InterruptAgentRun {
        run_id: String,
    },
    SaveDeliveryProfile(crate::delivery_profile::DeliveryProfile),
    GetDeliveryProfile {
        profile_id: String,
        version: String,
    },
    CreateDeliveryRevision(crate::delivery_profile::CreateDeliveryRevisionRequest),
    GetDeliveryRevision {
        delivery_revision_id: String,
    },
    UpdateDeliveryRevision(crate::delivery_profile::DeliveryRevision),
    ListDeliveryRevisions {
        project_id: ProjectId,
        revision_id: RevisionId,
    },
    GetComponentPack {
        pack_id: PackId,
        version: String,
    },
    ListComponentPacks,
    RegisterPackDocument(RegisterPackDocumentRequest),
    GetPackDocument(GetPackDocumentRequest),
    ListPackDocuments(ListPackDocumentsRequest),
    FindRecipeCandidates(crate::recipe::RecipeCandidateQuery),
    SelectRecipe(crate::recipe::RecipeSelectionRequest),
    PlanRecipe(crate::recipe::RecipePlanRequest),
    RecipePreparation(crate::recipe::RecipePreparationRequest),
    ResolveRecipeSlots(crate::recipe::RecipeSlotResolutionRequest),
    PreviewRecipeProposal(crate::recipe::RecipeProposalRequest),
    UpgradePack(UpgradePackRequest),
    RegisterKnowledgePack(RegisterKnowledgePackRequest),
    SearchKnowledge(SearchKnowledgeRequest),
    GetKnowledgeEntry {
        knowledge_id: KnowledgeEntryId,
        #[serde(default)]
        project_id: Option<ProjectId>,
    },
    RevokeKnowledgeEntry(RevokeKnowledgeEntryRequest),
    RebuildKnowledgeIndex,
    AddContentRetentionRoot(AddContentRetentionRootRequest),
    RemoveContentRetentionRoot(RemoveContentRetentionRootRequest),
    ListContentRetentionRoots,
    PreviewContentGc,
    ExecuteContentGc(ExecuteContentGcRequest),
    ReadEvents(ReadEventsRequest),
    GetPolicyEpoch,
    AdvancePolicyEpoch {
        expected_epoch: u64,
    },
    CreateAcceptanceReport(CreateAcceptanceReportRequest),
    GetAcceptanceReport {
        job_id: JobId,
    },
    ListProjectAcceptanceReports {
        workspace_id: WorkspaceId,
        project_id: ProjectId,
    },
    RecordAcceptanceReview(RecordAcceptanceReviewRequest),
    ExportArtifact(ExportArtifactRequest),
    ListExportReceipts {
        job_id: JobId,
    },
    RefreshPlanEstimate {
        plan_id: PlanId,
    },
    ListPlanEstimates {
        plan_id: PlanId,
    },
    DiagnosePlanRoute {
        plan_id: PlanId,
    },
    ListRouteDecisions {
        plan_id: PlanId,
    },
    GetApprovalSnapshot {
        plan_id: PlanId,
    },
    GetCapabilityRegistry,
    GetCapabilityDisclosure(CapabilityDisclosureRequest),
    ProbeCapabilities,
    ProbeVideoEncoders,
    ListCapabilitySnapshots,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Adjacent tagging keeps the payload type separate from the response tag.
// Internally tagged newtype variants cannot represent sequences, optional
// values or enum payloads in serde, which would make HostResponse::Projects,
// Project(None), Job(None) and Artifact(None) impossible to transport.
#[serde(tag = "response", content = "content", rename_all = "snake_case")]
pub enum HostResponse {
    Info(HostInfo),
    ProjectCreated(ProjectCreateResult),
    Project(Option<Project>),
    Projects(Vec<Project>),
    ProjectCards(Vec<ProjectCard>),
    ProjectCard(Option<ProjectCard>),
    DraftSaved(DraftSaveReceipt),
    EditingDraft(Option<EditingDraft>),
    EditingDrafts(Vec<EditingDraft>),
    ResumePosition(Option<ProjectResumePosition>),
    ProposalPreview(PreviewChangeResult),
    ProposalAdopted(AdoptProposalResult),
    ProposalDismissed(ProposalRecord),
    NamedVersion(NamedVersion),
    NamedVersions(Vec<NamedVersion>),
    ProjectCopied(ProjectCopyResult),
    ProjectOrigin(Option<ProjectOrigin>),
    ProjectBackup(ProjectBackup),
    ProjectBackupRestored(RestoreProjectBackupResult),
    AssetLibrary(Vec<AssetLibraryEntry>),
    AssetAttached(AttachAssetResult),
    AssetDetached(DetachAssetResult),
    ProjectAssets(Vec<ProjectAssetEntry>),
    AssetAccess(AssetAccess),
    AssetRevoked(Asset),
    Checks(CheckSnapshot),
    CheckIssueRevalidated(CheckIssueRevalidation),
    ExportPrepared(PreparedExport),
    ExportBound(ExportBinding),
    Revision(Option<Revision>),
    ResolvedTimeline(ResolvedTimelineView),
    CommandsApplied(CommandResult),
    CommandsPreviewed(PreviewCommandsResult),
    CommandsUndone(CommandResult),
    ComponentDetachPreview(ComponentDetachPreview),
    ArtifactsAdopted(AdoptPreparedArtifactsResult),
    Plan(PlanEnvelope),
    Grant(ApprovalGrant),
    JobStarted(JobStarted),
    PreviewFrameStarted(PreviewFrameStarted),
    Job(Option<Job>),
    Jobs(Vec<Job>),
    Cancel(CancelOutcome),
    JobResult(JobResult),
    ImportReport(Option<ImportReport>),
    ImportSession(Option<ImportSession>),
    Artifact(Option<ArtifactView>),
    Asset(Option<AssetDetail>),
    Assets(Vec<Asset>),
    ComponentPack(Option<RegisteredComponentPack>),
    ComponentPacks(Vec<RegisteredComponentPack>),
    HostSkill(Option<crate::pack_lifecycle::HostSkillInstallRecord>),
    HostSkills(Vec<crate::pack_lifecycle::HostSkillInstallRecord>),
    WorkspaceSettings(crate::settings::WorkspaceSettings),
    UserPreference(crate::settings::UserPreference),
    UserPreferences(Vec<crate::settings::UserPreference>),
    UserPreferenceDeleted(bool),
    AnalysisArtifact(Option<crate::analysis::AnalysisArtifactRecord>),
    AnalysisArtifacts(Vec<crate::analysis::AnalysisArtifactRecord>),
    ClipCandidateGeneration(crate::analysis::ClipCandidateGenerationOutcome),
    AnalysisChunkPlan(Option<crate::analysis_chunks::AnalysisChunkPlan>),
    AnalysisResume(Option<crate::analysis_chunks::AnalysisResumeReport>),
    ReframePlans(crate::analysis_reframe::ReframePlanSet),
    QualityChecks(crate::quality_checks::QualityCheckReport),
    ContextBundle(crate::context_builder::ContextBundle),
    AgentRun(Option<crate::agent_run::AgentRunRecord>),
    AgentRuns(Vec<crate::agent_run::AgentRunRecord>),
    AgentRunInterrupted(crate::agent_run::AgentRunInterruptOutcome),
    AgentRunStep(crate::agent_run::AgentRunRecord),
    AgentToolCall(crate::agent_run::AgentToolCallOutcome),
    SemanticTarget(crate::semantic::SemanticTargetResolution),
    ComponentSemanticVersionDiff(crate::semantic::ComponentSemanticVersionDiff),
    RevisionPrerequisites(crate::prerequisite::RevisionPrerequisites),
    JobObservation(crate::observation::CompactObservation),
    AcceptanceObservation(crate::observation::CompactObservation),
    ImportObservation(crate::observation::CompactObservation),
    ExecutionObservation(crate::observation::CompactObservation),
    PreviewObservation(crate::observation::CompactObservation),
    IssueObservation(crate::observation::CompactObservation),
    ArtifactObservation(crate::observation::CompactObservation),
    ObservationDetail(crate::observation::ObservationDetail),
    ExperienceStatistics(crate::experience::ExperienceStatistics),
    DeliveryProfile(Option<crate::delivery_profile::DeliveryProfile>),
    DeliveryRevision(Option<crate::delivery_profile::DeliveryRevision>),
    DeliveryRevisions(Vec<crate::delivery_profile::DeliveryRevision>),
    PackDocument(Option<RegisteredPackDocument>),
    PackDocuments(Vec<RegisteredPackDocument>),
    RecipeCandidates(Vec<crate::recipe::RecipeCandidate>),
    RecipeSelection(crate::recipe::RecipeSelection),
    RecipePlan(crate::recipe::RecipePlanOutcome),
    RecipePreparationRequirements(crate::recipe::RecipePreparationRequirements),
    RecipeSlotResolution(crate::recipe::RecipeSlotResolution),
    RecipeProposalPreview(crate::recipe::RecipeProposalPreview),
    PackUpgraded(UpgradePackResult),
    KnowledgeEntries(Vec<KnowledgeEntry>),
    KnowledgeEntry(Option<KnowledgeEntry>),
    KnowledgeIndex(u64),
    ContentRetentionRoots(Vec<ContentRetentionRoot>),
    ContentGcPreview(ContentGcPreview),
    ContentGcExecuted(ContentGcExecution),
    EventPage(EventPage),
    PolicyEpoch(u64),
    AcceptanceReport(Option<AcceptanceReport>),
    AcceptanceReports(Vec<AcceptanceReport>),
    ExportReceipt(ExportReceipt),
    ExportReceipts(Vec<ExportReceipt>),
    PlanEstimate(PlanEstimate),
    PlanEstimates(Vec<PlanEstimate>),
    RouteDecision(RouteDecision),
    RouteDecisions(Vec<RouteDecision>),
    ApprovalSnapshot(ApprovalSnapshot),
    CapabilityRegistry(CapabilityRegistrySnapshot),
    CapabilityDisclosure(CapabilityDisclosure),
    CapabilitySnapshots(Vec<CapabilityRegistrySnapshot>),
    VideoEncoderCapabilities(crate::media_encoder::VideoEncoderCapabilityReport),
    Error(CoreError),
}

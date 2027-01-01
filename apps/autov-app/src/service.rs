use crate::clock::SystemClock;
use crate::export;
use crate::files::file_source;
use crate::worker_heartbeat::WorkerHeartbeatRegistry;
use autov_contracts::api::{
    ArtifactView, ArtifactViewRequest, AssetDetail, ExportArtifactRequest, HostInfo, HostRequest,
    HostResponse, IssueApprovalGrantRequest, JobResult, JobStarted, PreviewFrameStarted,
    RegisterComponentPackRequest, HOST_PROTOCOL_VERSION,
};
use autov_contracts::capability::{
    CapabilityRegistrySnapshot, FileSource, LocalImportRequest, MediaProbeRequest,
    SourceFetchRequest,
};
use autov_contracts::component_pack::{ComponentPackManifest, MAX_COMPONENT_PACK_MANIFEST_BYTES};
use autov_contracts::content::{AssetRef, ContentHash, KnowledgePack};
use autov_contracts::delivery::ExportReceipt;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::events::JOB_QUEUED_EVENT;
use autov_contracts::ids::{GrantId, JobId, WorkspaceId};
use autov_contracts::job::{CancelOutcome, JobState};
use autov_contracts::policy::{ApprovalGrant, ApprovalOrigin, GrantIssueRequest};
use autov_contracts::ports::{AttemptContext, BlobStore, CancelToken, Providers};
use autov_contracts::worker::WORKER_HEARTBEAT_STALE_MS;
use autov_core::clock::Clock;
use autov_core::plan::required_authorization_actions;
use autov_core::plan_support::{
    all_capability_snapshot, available_capability_snapshot, available_provider_builds,
    LOCAL_IMPORT_STAGING_LABEL, SOURCE_FETCH_STAGING_LABEL,
};
use autov_core::project;
use autov_core::timeline;
use autov_core::transaction::within_transaction;
use autov_core::{
    backup, capability_disclosure, capability_registry, checks, component_detach, component_packs,
    content_library, delivery, draft, editor, events, export_binding, job, knowledge,
    pack_documents, plan, plan_observation, policy, project_cards, proposal, recipe_planner,
    retention,
};
use autov_infra::{FileBlobStore, SqliteUnitOfWork};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const HOST_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const JOB_QUEUED_CONSUMER: &str = "job.queued.dispatcher";
const MAX_KNOWLEDGE_PACK_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone)]
pub struct HostService {
    workspace_root: PathBuf,
    workspace_id: WorkspaceId,
    instance_epoch: u64,
    providers: Arc<Providers>,
    job_cancellations: Arc<Mutex<HashMap<JobId, CancelToken>>>,
    worker_heartbeats: Arc<WorkerHeartbeatRegistry>,
    trusted_approver: Option<PathBuf>,
}

fn probe_narration_sample_rate(
    providers: &Providers,
    blobs: &dyn BlobStore,
    asset: &AssetRef,
) -> CoreResult<u32> {
    let path = blobs.path_for(&asset.content_hash)?;
    let byte_len = std::fs::metadata(&path)
        .map_err(|error| {
            CoreError::new(
                ErrorCode::MissingInput,
                format!(
                    "production narration audio blob {:?} is not readable: {error}",
                    path
                ),
            )
        })?
        .len();
    let probe = providers
        .media_probe
        .probe(
            &MediaProbeRequest {
                source: FileSource {
                    path: path.to_string_lossy().into_owned(),
                    content_hash: asset.content_hash.clone(),
                    byte_len,
                },
            },
            &CancelToken::new(),
        )
        .map_err(|error| error.with_stage("host.production.audio.probe"))?;
    if !probe.has_audio {
        return Err(CoreError::validation(
            "imported narration asset does not contain an audio stream",
        ));
    }
    let sample_rate = probe.sample_rate.ok_or_else(|| {
        CoreError::validation("imported narration asset does not report an audio sample rate")
    })?;
    if sample_rate == 0 {
        return Err(CoreError::validation(
            "imported narration asset reports an invalid zero sample rate",
        ));
    }
    Ok(sample_rate)
}

fn record_cache_execution_audit(
    uow: &mut SqliteUnitOfWork,
    job: &autov_contracts::job::Job,
    plan: &autov_contracts::plan::PlanEnvelope,
    manifest: &autov_contracts::plan::DependencyManifest,
    content_hash: &ContentHash,
    cache_hit: bool,
) -> CoreResult<()> {
    let attempt = within_transaction(uow, |repositories| {
        repositories
            .jobs()
            .latest_attempt(&job.job_id, &manifest.plan_node_id)
    })?;
    let Some(attempt) = attempt else {
        return Ok(());
    };
    if attempt.state != autov_contracts::job::AttemptState::Succeeded {
        return Ok(());
    }
    let provider = plan
        .contract
        .node_bindings
        .get(&manifest.plan_node_id)
        .map(|binding| binding.provider_id.clone())
        .unwrap_or_else(|| "preview".to_owned());
    let record = autov_contracts::job::ExecutionRecord {
        job_id: job.job_id.clone(),
        plan_hash: job.plan_hash.clone(),
        node_id: manifest.plan_node_id.clone(),
        attempt_no: attempt.attempt_no,
        lease_epoch: attempt.lease_epoch,
        actual_provider: provider,
        actual_route: if cache_hit { "cache" } else { "local" }.to_owned(),
        actual_cache_hit: cache_hit,
        input_output_hashes: manifest
            .refs
            .iter()
            .map(|reference| reference.content_hash.clone())
            .chain(std::iter::once(content_hash.clone()))
            .collect(),
        actual_duration_ms: if cache_hit { Some(0) } else { None },
        resource_use: None,
        billed_or_unknown_cost: 0,
        cost_unknown: false,
        diagnostic_refs: Vec::new(),
        observed_dependencies: Vec::new(),
        cache_undeclared: false,
    };
    within_transaction(uow, |repositories| {
        repositories
            .execution_records()
            .insert_execution_record(&record, SystemClock.now_ms())
    })
}

impl HostService {
    pub fn new(
        workspace_root: PathBuf,
        workspace_id: WorkspaceId,
        instance_epoch: u64,
        providers: Arc<Providers>,
    ) -> Self {
        Self {
            workspace_root,
            workspace_id,
            instance_epoch,
            providers,
            job_cancellations: Arc::new(Mutex::new(HashMap::new())),
            worker_heartbeats: Arc::new(WorkerHeartbeatRegistry::new()),
            trusted_approver: None,
        }
    }

    pub fn new_with_worker_heartbeats(
        workspace_root: PathBuf,
        workspace_id: WorkspaceId,
        instance_epoch: u64,
        providers: Arc<Providers>,
        worker_heartbeats: Arc<WorkerHeartbeatRegistry>,
    ) -> Self {
        Self {
            workspace_root,
            workspace_id,
            instance_epoch,
            providers,
            job_cancellations: Arc::new(Mutex::new(HashMap::new())),
            worker_heartbeats,
            trusted_approver: None,
        }
    }

    pub fn with_trusted_approver(mut self, trusted_approver: Option<PathBuf>) -> Self {
        self.trusted_approver = trusted_approver;
        self
    }

    pub fn workspace_id(&self) -> &WorkspaceId {
        &self.workspace_id
    }

    pub fn instance_epoch(&self) -> u64 {
        self.instance_epoch
    }

    pub fn host_info(&self) -> HostInfo {
        HostInfo {
            workspace_id: self.workspace_id.clone(),
            protocol_version: HOST_PROTOCOL_VERSION,
            instance_epoch: self.instance_epoch,
            host_version: HOST_VERSION.to_owned(),
        }
    }

    /// Startup recovery: fence/recover expired leases, requeue jobs that can
    /// restart from the same immutable plan, finalize cancelled jobs, and
    /// spawn every durable queued job. Called once before the IPC server starts.
    pub fn recover_on_start(&self) -> CoreResult<job::LeaseRecoveryReport> {
        let mut uow = self.open_uow()?;
        let report = job::recover_expired_leases(&mut uow, SystemClock.now_ms())?;
        let queued_jobs = autov_core::transaction::within_transaction(&mut uow, |repositories| {
            repositories.jobs().list_queued_jobs()
        })?;
        drop(uow);
        let mut job_ids: BTreeSet<JobId> = report.requeued_job_ids.iter().cloned().collect();
        for job in queued_jobs {
            job_ids.insert(job.job_id);
        }
        for job_id in job_ids {
            self.spawn_job(job_id)?;
        }
        self.dispatch_pending_events(64)?;
        Ok(report)
    }

    /// Delivers pending outbox events. The job.queued consumer is idempotent:
    /// a job already running or terminal is not spawned again, and a consumed
    /// `(event_id, consumer)` pair is skipped on duplicate delivery.
    pub fn dispatch_pending_events(&self, limit: usize) -> CoreResult<usize> {
        if limit == 0 {
            return Ok(0);
        }
        let mut uow = self.open_uow()?;
        let events = within_transaction(&mut uow, |repositories| {
            repositories.outbox().list_pending_events(limit)
        })?;
        let mut processed = 0;
        for event in events {
            if event.event_type != JOB_QUEUED_EVENT {
                continue;
            }
            let consumed = within_transaction(&mut uow, |repositories| {
                repositories
                    .outbox()
                    .was_event_consumed(&event.event_id, JOB_QUEUED_CONSUMER)
            })?;
            if consumed {
                within_transaction(&mut uow, |repositories| {
                    repositories
                        .outbox()
                        .mark_event_dispatched(&event.event_id, SystemClock.now_ms())
                        .map(|_| ())
                })?;
                processed += 1;
                continue;
            }
            let job_id = JobId::new(event.aggregate_id.as_str())?;
            let job = job::get_job(&mut uow, &job_id)?;
            let Some(job) = job else {
                return Err(CoreError::not_found(format!(
                    "outbox event {} references missing job {job_id}",
                    event.event_id
                )));
            };
            if job.state == JobState::Queued {
                self.spawn_job(job_id.clone())?;
            }
            within_transaction(&mut uow, |repositories| {
                let now_ms = SystemClock.now_ms();
                repositories.outbox().record_event_consumed(
                    &event.event_id,
                    JOB_QUEUED_CONSUMER,
                    now_ms,
                )?;
                repositories
                    .outbox()
                    .mark_event_dispatched(&event.event_id, now_ms)?;
                Ok(())
            })?;
            processed += 1;
        }
        Ok(processed)
    }

    /// Renews the latest active lease of every job currently owned by this
    /// host. Completed/terminal attempts are not renewed, a newer lease epoch
    /// fences stale renewals in SQL, and an attempt whose Worker heartbeat has
    /// gone stale is skipped until its Worker reports again.
    pub fn heartbeat_active_leases(&self) -> CoreResult<usize> {
        let active_jobs: BTreeSet<JobId> = {
            let cancellations = self.job_cancellations.lock().map_err(|_| {
                CoreError::new(
                    ErrorCode::Internal,
                    "job cancellation registry lock is poisoned",
                )
            })?;
            cancellations.keys().cloned().collect()
        };
        if active_jobs.is_empty() {
            return Ok(0);
        }
        let mut uow = self.open_uow()?;
        let leases = within_transaction(&mut uow, |repositories| {
            repositories.jobs().list_active_leases()
        })?;
        let minimum_expiry = SystemClock
            .now_ms()
            .checked_add(job::ATTEMPT_LEASE_DURATION_MS)
            .ok_or_else(|| CoreError::validation("lease expiry overflow"))?;
        let mut renewed = 0;
        let now = Instant::now();
        for lease in leases {
            if !active_jobs.contains(&lease.job_id) {
                continue;
            }
            let context = AttemptContext {
                job_id: lease.job_id.clone(),
                node_id: lease.plan_node_id.clone(),
                attempt_no: lease.attempt_no,
                lease_epoch: lease.lease_epoch,
                lease_id: lease.lease_id.clone(),
            };
            if let Some(last) = self.worker_heartbeats.last_heartbeat(&context) {
                if now.saturating_duration_since(last)
                    > Duration::from_millis(WORKER_HEARTBEAT_STALE_MS)
                {
                    continue;
                }
            }
            let new_expiry = lease.expires_at_ms.max(minimum_expiry);
            let updated = within_transaction(&mut uow, |repositories| {
                repositories.jobs().renew_lease(&lease, new_expiry)
            })?;
            if updated {
                renewed += 1;
            }
        }
        Ok(renewed)
    }

    pub fn handle(&self, request: HostRequest) -> HostResponse {
        self.handle_for_client(request, None)
    }

    /// Handles a request with transport-reported client metadata. Approval
    /// mutations are accepted only from the configured trusted approver
    /// executable; all other callers receive `AuthorizationRequired`.
    pub fn handle_for_client(
        &self,
        request: HostRequest,
        client_image_path: Option<&Path>,
    ) -> HostResponse {
        if autov_contracts::tool_gateway::request_requires_trusted_approver(&request)
            && !self.is_trusted_approver(client_image_path)
        {
            return HostResponse::Error(
                CoreError::authorization_required(
                    "this change requires the trusted local approval/import channel",
                )
                .with_stage("host.approval"),
            );
        }
        match self.dispatch(request) {
            Ok(response) => response,
            Err(error) => HostResponse::Error(error),
        }
    }

    fn is_trusted_approver(&self, client_image_path: Option<&Path>) -> bool {
        let (Some(client), Some(trusted)) = (client_image_path, self.trusted_approver.as_deref())
        else {
            return false;
        };
        let normalize = |path: &Path| {
            std::fs::canonicalize(path)
                .unwrap_or_else(|_| path.to_path_buf())
                .to_string_lossy()
                .to_ascii_lowercase()
        };
        normalize(client) == normalize(trusted)
    }

    fn dispatch(&self, request: HostRequest) -> CoreResult<HostResponse> {
        match request {
            HostRequest::Info => Ok(HostResponse::Info(self.host_info())),
            HostRequest::ProjectCreate(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "project creation targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ProjectCreated(project::create_project(
                    &mut uow,
                    request.as_ref(),
                    SystemClock.now_ms(),
                )?))
            }
            HostRequest::ProjectGet { project_id } => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::Project(project::get_project(
                    &mut uow,
                    &project_id,
                )?))
            }
            HostRequest::ProjectList { workspace_id } => {
                if workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "project list targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::Projects(project::list_projects(
                    &mut uow,
                    &workspace_id,
                )?))
            }
            HostRequest::ListProjects(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "project card list targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ProjectCards(
                    project_cards::list_project_cards(&mut uow, &request)?,
                ))
            }
            HostRequest::ResumeProject(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "project resume targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ProjectCard(project_cards::resume_project(
                    &mut uow, &request,
                )?))
            }
            HostRequest::RevisionGet { revision_id } => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::Revision(project::get_revision(
                    &mut uow,
                    &revision_id,
                )?))
            }
            HostRequest::ResolveTimeline(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ResolvedTimeline(timeline::resolve_timeline(
                    &mut uow, &request,
                )?))
            }
            HostRequest::SaveDraft(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "draft save targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::DraftSaved(draft::save_draft(
                    &mut uow,
                    &request,
                    SystemClock.now_ms(),
                )?))
            }
            HostRequest::ListEditingDrafts {
                workspace_id,
                project_id,
                actor_id,
            } => {
                if workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "draft list targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::EditingDrafts(draft::list_editing_drafts(
                    &mut uow,
                    &workspace_id,
                    &project_id,
                    &actor_id,
                )?))
            }
            HostRequest::SaveResumePosition(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "resume position targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ResumePosition(Some(
                    editor::save_resume_position(&mut uow, &request, SystemClock.now_ms())?,
                )))
            }
            HostRequest::GetResumePosition {
                workspace_id,
                project_id,
                actor_id,
            } => {
                if workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "resume position read targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ResumePosition(editor::get_resume_position(
                    &mut uow,
                    &workspace_id,
                    &project_id,
                    &actor_id,
                )?))
            }
            HostRequest::PreviewChange(request) => {
                let blobs = self.blob_store()?;
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ProposalPreview(
                    proposal::preview_change_with_blobs(
                        &mut uow,
                        &blobs,
                        &request,
                        SystemClock.now_ms(),
                    )?,
                ))
            }
            HostRequest::AdoptProposal(request) => {
                let blobs = self.blob_store()?;
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ProposalAdopted(
                    proposal::adopt_proposal_with_blobs(
                        &mut uow,
                        &blobs,
                        &request,
                        SystemClock.now_ms(),
                    )?,
                ))
            }
            HostRequest::DismissProposal(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ProposalDismissed(proposal::dismiss_proposal(
                    &mut uow,
                    &request,
                    SystemClock.now_ms(),
                )?))
            }
            HostRequest::RenameProject(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::Project(Some(project::rename_project(
                    &mut uow,
                    &request,
                    SystemClock.now_ms(),
                )?)))
            }
            HostRequest::UpdateProjectGoal(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::Project(Some(project::update_project_goal(
                    &mut uow,
                    &request,
                    SystemClock.now_ms(),
                )?)))
            }
            HostRequest::NameRevision(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::NamedVersion(project::name_revision(
                    &mut uow,
                    &request,
                    SystemClock.now_ms(),
                )?))
            }
            HostRequest::ForkProject(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ProjectCopied(project::fork_project(
                    &mut uow,
                    &request,
                    SystemClock.now_ms(),
                )?))
            }
            HostRequest::RestoreNamedVersion(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ProjectCopied(project::restore_named_version(
                    &mut uow,
                    &request,
                    SystemClock.now_ms(),
                )?))
            }
            HostRequest::SetProjectState(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::Project(Some(project::set_project_state(
                    &mut uow,
                    &request,
                    SystemClock.now_ms(),
                )?)))
            }
            HostRequest::ListNamedVersions { project_id } => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::NamedVersions(project::list_named_versions(
                    &mut uow,
                    &project_id,
                )?))
            }
            HostRequest::GetProjectOrigin { project_id } => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ProjectOrigin(project::get_project_origin(
                    &mut uow,
                    &project_id,
                )?))
            }
            HostRequest::CreateProjectBackup(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "project backup targets a different workspace",
                    ));
                }
                let blobs = self.blob_store()?;
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ProjectBackup(backup::create_project_backup(
                    &mut uow,
                    &blobs,
                    &request,
                    SystemClock.now_ms(),
                )?))
            }
            HostRequest::RestoreProjectBackup(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "project backup restore targets a different workspace",
                    ));
                }
                let blobs = self.blob_store()?;
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ProjectBackupRestored(
                    backup::restore_project_backup(
                        &mut uow,
                        &blobs,
                        request.as_ref(),
                        SystemClock.now_ms(),
                    )?,
                ))
            }
            HostRequest::SearchAssetLibrary(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "asset library search targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AssetLibrary(
                    content_library::search_asset_library(&mut uow, &request)?,
                ))
            }
            HostRequest::AttachAsset(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "asset attach targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AssetAttached(content_library::attach_asset(
                    &mut uow,
                    &request,
                    SystemClock.now_ms(),
                )?))
            }
            HostRequest::DetachAsset(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "asset detach targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AssetDetached(content_library::detach_asset(
                    &mut uow, &request,
                )?))
            }
            HostRequest::ListProjectAssets(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "project asset list targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ProjectAssets(
                    content_library::list_project_assets(&mut uow, &request)?,
                ))
            }
            HostRequest::SetAssetAccessScope(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "asset access update targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AssetAccess(
                    content_library::set_asset_access_scope(
                        &mut uow,
                        &request,
                        SystemClock.now_ms(),
                    )?,
                ))
            }
            HostRequest::RevokeAssetAccess(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "asset revocation targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AssetRevoked(
                    content_library::revoke_asset_access(&mut uow, &request)?,
                ))
            }
            HostRequest::ListChecks(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "check list targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::Checks(checks::list_checks(
                    &mut uow,
                    &request,
                    SystemClock.now_ms(),
                )?))
            }
            HostRequest::Recheck(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "recheck targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::Checks(checks::recheck(
                    &mut uow,
                    &request,
                    SystemClock.now_ms(),
                )?))
            }
            HostRequest::RevalidateCheckIssue(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "check detail targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::CheckIssueRevalidated(
                    checks::revalidate_check_issue(&mut uow, &request, SystemClock.now_ms())?,
                ))
            }
            HostRequest::PrepareExport(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "export preparation targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ExportPrepared(
                    export_binding::prepare_export(&mut uow, &request, SystemClock.now_ms())?,
                ))
            }
            HostRequest::ConfirmExport(request) => {
                if request.workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "export confirmation targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ExportBound(export_binding::confirm_export(
                    &mut uow,
                    &request,
                    SystemClock.now_ms(),
                )?))
            }
            HostRequest::ApplyCommands(request) => {
                let blobs = self.blob_store()?;
                let mut uow = self.open_uow()?;
                Ok(HostResponse::CommandsApplied(
                    project::apply_commands_with_blobs(
                        &mut uow,
                        &blobs,
                        &request,
                        SystemClock.now_ms(),
                    )?,
                ))
            }
            HostRequest::PreviewCommands(request) => {
                let blobs = self.blob_store()?;
                let mut uow = self.open_uow()?;
                Ok(HostResponse::CommandsPreviewed(
                    project::preview_commands_with_blobs(&mut uow, &blobs, &request)?,
                ))
            }
            HostRequest::UndoLastCommand(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::CommandsUndone(project::undo_last_command(
                    &mut uow,
                    &request,
                    SystemClock.now_ms(),
                )?))
            }
            HostRequest::PreviewComponentDetach(request) => {
                let mut uow = self.open_uow()?;
                let blobs = self.blob_store()?;
                let preview = component_detach::preview_component_detach_for_revision(
                    &mut uow,
                    &blobs,
                    &request.revision_id,
                    &request.instance_id,
                )?;
                Ok(HostResponse::ComponentDetachPreview(preview))
            }
            HostRequest::AdoptPreparedArtifacts(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ArtifactsAdopted(
                    project::adopt_prepared_artifacts(&mut uow, &request, SystemClock.now_ms())?,
                ))
            }
            HostRequest::CreateProbePlan(request) => {
                let source = file_source(&request.source_path)?;
                let mut uow = self.open_uow()?;
                Ok(HostResponse::Plan(plan::create_probe_plan(
                    &mut uow,
                    &self.workspace_id,
                    source,
                )?))
            }
            HostRequest::CreateMediaOpPlan(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::Plan(plan::create_media_op_plan(
                    &mut uow,
                    &self.workspace_id,
                    &request.request,
                )?))
            }
            HostRequest::CreateProductionPlan(request) => {
                let blobs = self.blob_store()?;
                let mut uow = self.open_uow()?;
                // Resolve the target revision once so the narration probe and
                // the compiled plan always describe the same frozen content.
                let project =
                    project::get_project(&mut uow, &request.project_id)?.ok_or_else(|| {
                        CoreError::not_found(format!("project {} not found", request.project_id))
                    })?;
                let revision_id = request
                    .revision_id
                    .clone()
                    .unwrap_or_else(|| project.head_revision_id.clone());
                let revision = project::get_revision(&mut uow, &revision_id)?.ok_or_else(|| {
                    CoreError::not_found(format!("revision {revision_id} not found"))
                })?;
                let audio_sample_rate = match autov_core::compiler::production_narration_asset(
                    &revision.composition,
                )? {
                    Some(asset) => Some(probe_narration_sample_rate(
                        &self.providers,
                        &blobs,
                        &asset,
                    )?),
                    None => None,
                };
                let input = autov_core::compiler::ProductionCompileInput {
                    fps: request.fps,
                    fonts: request.fonts,
                    video_codec: request.video_codec,
                    audio_sample_rate,
                };
                Ok(HostResponse::Plan(plan::create_production_plan(
                    &mut uow,
                    &blobs,
                    &request.project_id,
                    Some(&revision_id),
                    &input,
                )?))
            }
            HostRequest::PreviewFrame(request) => {
                request.validate()?;
                let blobs = self.blob_store()?;
                let mut uow = self.open_uow()?;
                let input = autov_core::compiler::ProductionCompileInput {
                    fps: request.fps,
                    fonts: request.fonts,
                    video_codec: None,
                    audio_sample_rate: None,
                };
                let preview_video = {
                    let project =
                        project::get_project(&mut uow, &request.project_id)?.ok_or_else(|| {
                            CoreError::not_found(format!(
                                "project {} not found",
                                request.project_id
                            ))
                        })?;
                    let revision = project::get_revision(&mut uow, &request.revision_id)?
                        .ok_or_else(|| {
                            CoreError::not_found(format!(
                                "revision {} not found",
                                request.revision_id
                            ))
                        })?;
                    if revision.project_id != project.project_id {
                        return Err(CoreError::validation(
                            "preview revision belongs to a different project",
                        ));
                    }
                    autov_core::compiler::preview_video_source_frame(
                        &revision.composition,
                        &input,
                        request.frame_index,
                    )?
                    .map(|(content_hash, _)| {
                        (
                            content_hash,
                            revision.composition.canvas.width,
                            revision.composition.canvas.height,
                        )
                    })
                };
                let plan = if let Some((content_hash, width, height)) = preview_video {
                    if !blobs.validate(&content_hash)? {
                        return Err(CoreError::new(
                            ErrorCode::MissingInput,
                            "preview video source blob is missing or failed content-address validation",
                        )
                        .with_stage("host.preview.video"));
                    }
                    let path = blobs.path_for(&content_hash)?;
                    let byte_len = std::fs::metadata(&path)
                        .map_err(|error| {
                            CoreError::new(
                                ErrorCode::MissingInput,
                                format!(
                                    "preview video source blob {:?} is not readable: {error}",
                                    path
                                ),
                            )
                        })?
                        .len();
                    let probe = self.providers.media_probe.probe(
                        &MediaProbeRequest {
                            source: FileSource {
                                path: path.to_string_lossy().into_owned(),
                                content_hash: content_hash.clone(),
                                byte_len,
                            },
                        },
                        &CancelToken::new(),
                    )?;
                    if !probe.has_video
                        || probe.width != Some(width)
                        || probe.height != Some(height)
                        || probe.frame_rate != Some(request.fps)
                    {
                        return Err(CoreError::validation(format!(
                            "preview video source must match the composed canvas and frame rate: {probe:?}"
                        ))
                        .with_stage("host.preview.video"));
                    }
                    plan::create_preview_video_frame_plan(
                        &mut uow,
                        &request.project_id,
                        &request.revision_id,
                        &input,
                        &FileSource {
                            path: "preview-video-source".to_owned(),
                            content_hash,
                            byte_len,
                        },
                        request.frame_index,
                    )?
                } else {
                    plan::create_preview_frame_plan(
                        &mut uow,
                        &blobs,
                        &request.project_id,
                        &request.revision_id,
                        &input,
                        request.frame_index,
                    )?
                };
                if let Some(manifest) = autov_core::render_cache::manifest_from_plan(&plan)? {
                    let cache_key = manifest.cache_key()?;
                    let cached = within_transaction(&mut uow, |repositories| {
                        repositories.render_cache().get_segment_cache(&cache_key)
                    })?;
                    if let Some(entry) = cached {
                        if let Some(job) = job::get_job(&mut uow, &entry.job_id)? {
                            if job.state == JobState::Succeeded {
                                record_cache_execution_audit(
                                    &mut uow,
                                    &job,
                                    &plan,
                                    &manifest,
                                    &entry.content_hash,
                                    true,
                                )?;
                                return Ok(HostResponse::PreviewFrameStarted(
                                    PreviewFrameStarted {
                                        plan_id: job.plan_id.clone(),
                                        frame_index: request.frame_index,
                                        job,
                                        created: false,
                                    },
                                ));
                            }
                        }
                    }
                }
                let started = plan::start_job(
                    &mut uow,
                    &plan.plan_id,
                    &request.actor_id,
                    &request.request_key,
                    &[],
                    SystemClock.now_ms(),
                )?;
                drop(uow);
                self.dispatch_pending_events(16)?;
                Ok(HostResponse::PreviewFrameStarted(PreviewFrameStarted {
                    plan_id: plan.plan_id,
                    frame_index: request.frame_index,
                    job: started.job,
                    created: started.created,
                }))
            }
            HostRequest::CreateImportPlan(request) => {
                if self.providers.source_fetch.is_none() {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedCapability,
                        "source.fetch provider is not configured",
                    )
                    .with_stage("host.import"));
                }
                let source_request = SourceFetchRequest {
                    url: request.url,
                    destination_dir: SOURCE_FETCH_STAGING_LABEL.to_owned(),
                    max_bytes: request.max_bytes,
                    authorization_ref: format!(
                        "local-ui-rights-confirmation:{}",
                        request.acquired_at_ms
                    ),
                    purpose: request.purpose,
                    access_right_confirmed: request.access_right_confirmed,
                    use_right_confirmed: request.use_right_confirmed,
                    declarant: request.declarant,
                    acquired_at_ms: Some(request.acquired_at_ms),
                };
                let mut uow = self.open_uow()?;
                Ok(HostResponse::Plan(plan::create_import_plan(
                    &mut uow,
                    &self.workspace_id,
                    &source_request,
                )?))
            }
            HostRequest::CreateLocalImportPlan(request) => {
                if self.providers.local_import.is_none() {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedCapability,
                        "local import provider is not configured",
                    )
                    .with_stage("host.import"));
                }
                let canonical = std::fs::canonicalize(&request.source_path).map_err(|error| {
                    CoreError::new(
                        ErrorCode::MissingInput,
                        format!(
                            "could not resolve local import source {:?}: {error}",
                            request.source_path
                        ),
                    )
                    .with_stage("host.import")
                })?;
                let metadata = std::fs::metadata(&canonical).map_err(|error| {
                    CoreError::new(
                        ErrorCode::MissingInput,
                        format!(
                            "could not inspect local import source {:?}: {error}",
                            canonical
                        ),
                    )
                    .with_stage("host.import")
                })?;
                if !metadata.is_file() {
                    return Err(CoreError::new(
                        ErrorCode::InvalidInput,
                        "local import source must be a regular file",
                    )
                    .with_stage("host.import"));
                }
                if metadata.len() > request.max_bytes {
                    return Err(
                        CoreError::validation("local import source exceeds max_bytes")
                            .with_stage("host.import"),
                    );
                }
                let source_path = canonical.to_string_lossy().into_owned();
                let source = file_source(&source_path)?;
                let local_request = LocalImportRequest {
                    source,
                    destination_dir: LOCAL_IMPORT_STAGING_LABEL.to_owned(),
                    max_bytes: request.max_bytes,
                    purpose: request.purpose,
                    access_right_confirmed: request.access_right_confirmed,
                    use_right_confirmed: request.use_right_confirmed,
                    declarant: request.declarant,
                    acquired_at_ms: Some(request.acquired_at_ms),
                    dataset: request.dataset,
                };
                let mut uow = self.open_uow()?;
                Ok(HostResponse::Plan(plan::create_local_import_plan(
                    &mut uow,
                    &self.workspace_id,
                    &local_request,
                )?))
            }
            HostRequest::GetPlan { plan_id } => {
                let mut uow = self.open_uow()?;
                let plan = within_transaction(&mut uow, |repositories| {
                    repositories.plans().get_plan(&plan_id)
                })?
                .ok_or_else(|| CoreError::not_found(format!("plan {plan_id} not found")))?;
                if plan.contract.scope.workspace_id() != &self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "plan belongs to a different workspace",
                    ));
                }
                Ok(HostResponse::Plan(plan))
            }
            HostRequest::IssueApprovalGrant(request) => {
                Ok(HostResponse::Grant(self.issue_approval_grant(request)?))
            }
            HostRequest::RevokeApprovalGrant { grant_id } => {
                Ok(HostResponse::Grant(self.revoke_approval_grant(&grant_id)?))
            }
            HostRequest::StartJob(request) => {
                let mut uow = self.open_uow()?;
                let started = plan::start_job(
                    &mut uow,
                    &request.plan_id,
                    &request.actor,
                    &request.idempotency_key,
                    &request.grant_ids,
                    SystemClock.now_ms(),
                )?;
                drop(uow);
                self.dispatch_pending_events(16)?;
                Ok(HostResponse::JobStarted(JobStarted {
                    job: started.job,
                    created: started.created,
                }))
            }
            HostRequest::StartPreparation(request) => {
                let mut uow = self.open_uow()?;
                let started = plan::start_preparation(
                    &mut uow,
                    &request.plan_id,
                    &request.actor,
                    &request.idempotency_key,
                    &request.grant_ids,
                    SystemClock.now_ms(),
                )?;
                drop(uow);
                self.dispatch_pending_events(16)?;
                Ok(HostResponse::JobStarted(JobStarted {
                    job: started.job,
                    created: started.created,
                }))
            }
            HostRequest::StartProduction(request) => {
                let mut uow = self.open_uow()?;
                if let Some(plan_envelope) = plan::get_plan(&mut uow, &request.plan_id)? {
                    if plan_envelope.contract.purpose
                        == autov_contracts::plan::PlanPurpose::Production
                    {
                        if let Some(manifest) =
                            autov_core::render_cache::manifest_from_production_plan(&plan_envelope)?
                        {
                            let cache_key = manifest.cache_key()?;
                            let cached = within_transaction(&mut uow, |repositories| {
                                repositories.render_cache().get_segment_cache(&cache_key)
                            })?;
                            if let Some(entry) = cached {
                                if let Some(job) = job::get_job(&mut uow, &entry.job_id)? {
                                    if job.state == JobState::Succeeded {
                                        record_cache_execution_audit(
                                            &mut uow,
                                            &job,
                                            &plan_envelope,
                                            &manifest,
                                            &entry.content_hash,
                                            true,
                                        )?;
                                        return Ok(HostResponse::JobStarted(JobStarted {
                                            job,
                                            created: false,
                                        }));
                                    }
                                }
                            }
                        }
                    }
                }
                let started = plan::start_production(
                    &mut uow,
                    &request.plan_id,
                    &request.actor,
                    &request.idempotency_key,
                    &request.grant_ids,
                    SystemClock.now_ms(),
                )?;
                drop(uow);
                self.dispatch_pending_events(16)?;
                Ok(HostResponse::JobStarted(JobStarted {
                    job: started.job,
                    created: started.created,
                }))
            }
            HostRequest::GetJob { job_id } => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::Job(job::get_job(&mut uow, &job_id)?))
            }
            HostRequest::CancelJob { job_id } => {
                let mut uow = self.open_uow()?;
                let outcome = job::cancel_job(&mut uow, &job_id, SystemClock.now_ms())?;
                if outcome == CancelOutcome::Requested {
                    if let Ok(cancellations) = self.job_cancellations.lock() {
                        if let Some(token) = cancellations.get(&job_id) {
                            token.cancel();
                        }
                    }
                }
                Ok(HostResponse::Cancel(outcome))
            }
            HostRequest::GetJobResult { job_id } => {
                let result = self.job_result(&job_id)?;
                Ok(HostResponse::JobResult(result))
            }
            HostRequest::GetImportReport { job_id } => {
                let mut uow = self.open_uow()?;
                let report = within_transaction(&mut uow, |repositories| {
                    repositories.content().get_import_report(&job_id)
                })?;
                Ok(HostResponse::ImportReport(report))
            }
            HostRequest::GetImportSession { job_id } => {
                let mut uow = self.open_uow()?;
                let session = within_transaction(&mut uow, |repositories| {
                    repositories
                        .content()
                        .get_latest_import_session_for_job(&job_id)
                })?;
                Ok(HostResponse::ImportSession(session))
            }
            HostRequest::GetArtifact(request) => {
                let result = self.artifact_view(&request)?;
                Ok(HostResponse::Artifact(result))
            }
            HostRequest::GetAsset { asset_id } => {
                let mut uow = self.open_uow()?;
                let detail = within_transaction(&mut uow, |repositories| {
                    let Some(asset) = repositories.content().get_asset(&asset_id)? else {
                        return Ok(None);
                    };
                    let representations = repositories.content().list_representations(&asset_id)?;
                    let usages = repositories.content().list_asset_usages(&asset_id)?;
                    let relations = repositories.content().list_asset_relations(&asset_id)?;
                    Ok(Some(AssetDetail {
                        asset,
                        representations,
                        usages,
                        relations,
                    }))
                })?;
                Ok(HostResponse::Asset(detail))
            }
            HostRequest::ListAssets => {
                let mut uow = self.open_uow()?;
                let assets = within_transaction(&mut uow, |repositories| {
                    repositories.content().list_assets()
                })?;
                Ok(HostResponse::Assets(assets))
            }
            HostRequest::RegisterComponentPack(request) => self.register_component_pack(&request),
            HostRequest::SetComponentPackLifecycle(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ComponentPack(Some(
                    component_packs::transition_component_pack_lifecycle(
                        &mut uow,
                        &request.pack_id,
                        &request.version,
                        request.state,
                        SystemClock.now_ms(),
                    )?,
                )))
            }
            HostRequest::InstallHostSkill(request) => {
                let mut uow = self.open_uow()?;
                let installed =
                    autov_core::host_skills::install_host_skill(&mut uow, request.skill)?;
                Ok(HostResponse::HostSkill(Some(installed)))
            }
            HostRequest::GetHostSkill { skill_id, version } => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::HostSkill(
                    autov_core::host_skills::get_host_skill(&mut uow, &skill_id, &version)?,
                ))
            }
            HostRequest::ListHostSkills => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::HostSkills(
                    autov_core::host_skills::list_host_skills(&mut uow)?,
                ))
            }
            HostRequest::SetHostSkillLifecycle(request) => {
                let mut uow = self.open_uow()?;
                let updated = autov_core::host_skills::transition_host_skill_lifecycle(
                    &mut uow,
                    &request.skill_id,
                    &request.version,
                    request.state,
                    SystemClock.now_ms(),
                )?;
                Ok(HostResponse::HostSkill(Some(updated)))
            }
            HostRequest::GetWorkspaceSettings => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::WorkspaceSettings(
                    autov_core::settings::get_workspace_settings(&mut uow)?,
                ))
            }
            HostRequest::UpdateWorkspaceSettings(settings) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::WorkspaceSettings(
                    autov_core::settings::update_workspace_settings(
                        &mut uow,
                        &settings,
                        SystemClock.now_ms(),
                    )?,
                ))
            }
            HostRequest::SaveUserPreference(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::UserPreference(
                    autov_core::settings::save_user_preference(
                        &mut uow,
                        &request,
                        SystemClock.now_ms(),
                    )?,
                ))
            }
            HostRequest::ListUserPreferences(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::UserPreferences(
                    autov_core::settings::list_user_preferences(
                        &mut uow,
                        request.actor_id.as_deref(),
                    )?,
                ))
            }
            HostRequest::DeleteUserPreference(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::UserPreferenceDeleted(
                    autov_core::settings::delete_user_preference(
                        &mut uow,
                        &request.preference_id,
                        SystemClock.now_ms(),
                    )?,
                ))
            }
            HostRequest::GetAnalysisArtifact {
                analysis_version,
                kind,
            } => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AnalysisArtifact(
                    autov_core::analysis::get_analysis_artifact(&mut uow, &analysis_version, kind)?,
                ))
            }
            HostRequest::ListAnalysisArtifacts => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AnalysisArtifacts(
                    autov_core::analysis::list_analysis_artifacts(&mut uow)?,
                ))
            }
            HostRequest::StoreAnalysisArtifact(record) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AnalysisArtifact(Some(
                    autov_core::analysis::store_analysis_artifact(&mut uow, &record)?,
                )))
            }
            HostRequest::AdoptClipCandidate(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::CommandsApplied(
                    autov_core::analysis::adopt_clip_candidate(
                        &mut uow,
                        &request,
                        SystemClock.now_ms(),
                    )?,
                ))
            }
            HostRequest::RegisterAuthorSubtitle(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AnalysisArtifact(Some(
                    autov_core::analysis::register_author_subtitle_artifact(
                        &mut uow,
                        &request,
                        SystemClock.now_ms(),
                    )?,
                )))
            }
            HostRequest::GenerateClipCandidates(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ClipCandidateGeneration(
                    autov_core::analysis::generate_author_clip_candidates(
                        &mut uow,
                        &request,
                        SystemClock.now_ms(),
                    )?,
                ))
            }
            HostRequest::PlanAnalysisChunks(request) => {
                let mut uow = self.open_uow()?;
                let plan = autov_contracts::analysis_chunks::plan_analysis_chunks(
                    request.source,
                    &request.analysis_version,
                    request.total_range,
                    request.chunk_ms,
                    request.overlap_ms,
                    &request.candidate_prefix,
                )?;
                let saved = autov_core::analysis::save_analysis_chunk_plan(
                    &mut uow,
                    &plan,
                    SystemClock.now_ms(),
                )?;
                Ok(HostResponse::AnalysisChunkPlan(Some(saved)))
            }
            HostRequest::GetAnalysisChunkPlan { analysis_version } => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AnalysisChunkPlan(
                    autov_core::analysis::get_analysis_chunk_plan(&mut uow, &analysis_version)?,
                ))
            }
            HostRequest::SaveAnalysisChunkCheckpoint(checkpoint) => {
                let mut uow = self.open_uow()?;
                let now_ms = SystemClock.now_ms();
                autov_core::analysis::save_chunk_checkpoint(&mut uow, &checkpoint, now_ms)?;
                let report = autov_core::analysis::resume_persisted_analysis_plan(
                    &mut uow,
                    &checkpoint.analysis_version,
                )?;
                Ok(HostResponse::AnalysisResume(report))
            }
            HostRequest::ResumeAnalysisPlan { analysis_version } => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AnalysisResume(
                    autov_core::analysis::resume_persisted_analysis_plan(
                        &mut uow,
                        &analysis_version,
                    )?,
                ))
            }
            HostRequest::BuildReframePlans(request) => Ok(HostResponse::ReframePlans(
                autov_contracts::analysis_reframe::build_reframe_plan_set(&request)?,
            )),
            HostRequest::EvaluateQualityChecks(request) => Ok(HostResponse::QualityChecks(
                checks::evaluate_quality_check_report(&request)?,
            )),
            HostRequest::BuildContextBundle(request) => {
                Ok(HostResponse::ContextBundle(request.build()?))
            }
            HostRequest::BuildProjectContextBundle(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ContextBundle(
                    autov_core::context_builder::build_context_bundle_from_revision(
                        &mut uow, &request,
                    )?,
                ))
            }
            HostRequest::CreateAgentRun(run) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AgentRun(Some(
                    autov_core::agent_run::create_agent_run(&mut uow, &run)?,
                )))
            }
            HostRequest::GetAgentRun { run_id } => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AgentRun(
                    autov_core::agent_run::get_agent_run(&mut uow, &run_id)?,
                ))
            }
            HostRequest::UpdateAgentRun(run) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AgentRun(Some(
                    autov_core::agent_run::update_agent_run(&mut uow, &run)?,
                )))
            }
            HostRequest::RecordAgentRunStep(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AgentRunStep(
                    autov_core::agent_run::record_agent_run_step(
                        &mut uow,
                        &request,
                        SystemClock.now_ms(),
                    )?,
                ))
            }
            HostRequest::InvokeAgentTool { run_id, call } => {
                let tool_name = call.name.clone();
                let request = {
                    let mut uow = self.open_uow()?;
                    match autov_core::tool_gateway::reload_and_authorize_agent_tool_call(
                        &mut uow, &run_id, &call,
                    ) {
                        Ok(request) => request,
                        Err(error) if error.code == ErrorCode::AuthorizationRequired => {
                            let now = SystemClock.now_ms();
                            let mut run = autov_core::agent_run::get_agent_run(&mut uow, &run_id)?
                                .ok_or_else(|| {
                                    CoreError::not_found(format!(
                                        "agent run {run_id} was not found"
                                    ))
                                })?;
                            if run.status == autov_contracts::agent_run::AgentRunStatus::Running {
                                run.stop_for_pending(
                                    autov_contracts::agent_run::AgentRunStopReason::PermissionDenied,
                                    vec![
                                        autov_contracts::agent_run::AgentRunPendingItem::AuthorizationRequired {
                                            tool_name: tool_name.clone(),
                                        },
                                    ],
                                    now,
                                )?;
                                let run = autov_core::agent_run::update_agent_run(&mut uow, &run)?;
                                return Ok(HostResponse::AgentToolCall(
                                    autov_contracts::agent_run::AgentToolCallOutcome {
                                        response: Box::new(HostResponse::Error(error)),
                                        run,
                                    },
                                ));
                            }
                            return Err(error);
                        }
                        Err(error) => return Err(error),
                    }
                };
                let started = SystemClock.now_ms();
                let outcome = self.dispatch(request);
                let finished = SystemClock.now_ms();
                let succeeded = matches!(
                    &outcome,
                    Ok(response) if !matches!(response, HostResponse::Error(_))
                );
                let error_code = match &outcome {
                    Err(error) => Some(error.code.as_str().to_owned()),
                    Ok(HostResponse::Error(error)) => Some(error.code.as_str().to_owned()),
                    _ => None,
                };
                let (proposal_id, revision_id) = match &outcome {
                    Ok(HostResponse::ProposalPreview(result)) => {
                        (Some(result.proposal_id.clone()), None)
                    }
                    Ok(HostResponse::ProposalAdopted(result)) => (
                        Some(result.proposal.proposal_id.clone()),
                        result
                            .revision
                            .as_ref()
                            .map(|revision| revision.revision_id.clone()),
                    ),
                    Ok(HostResponse::RecipeProposalPreview(result)) => {
                        (Some(result.proposal.proposal_id.clone()), None)
                    }
                    Ok(HostResponse::RecipePlan(outcome)) => (
                        outcome
                            .proposal
                            .as_ref()
                            .map(|preview| preview.proposal.proposal_id.clone()),
                        None,
                    ),
                    Ok(HostResponse::CommandsApplied(result))
                    | Ok(HostResponse::CommandsUndone(result)) => {
                        (None, Some(result.revision_id.clone()))
                    }
                    _ => (None, None),
                };
                let elapsed_delta_ms =
                    u64::try_from(finished.saturating_sub(started).max(0)).unwrap_or(0);
                let authorization_required =
                    error_code.as_deref() == Some(ErrorCode::AuthorizationRequired.as_str());
                let mut run = {
                    let mut uow = self.open_uow()?;
                    autov_core::agent_run::record_agent_run_step(
                        &mut uow,
                        &autov_contracts::agent_run::AgentRunStepRequest {
                            run_id,
                            succeeded,
                            elapsed_delta_ms,
                            cost_delta_units: 0,
                        },
                        finished,
                    )?
                };
                if authorization_required
                    && run.status == autov_contracts::agent_run::AgentRunStatus::Running
                {
                    run.stop_for_pending(
                        autov_contracts::agent_run::AgentRunStopReason::PermissionDenied,
                        vec![
                            autov_contracts::agent_run::AgentRunPendingItem::AuthorizationRequired {
                                tool_name: tool_name.clone(),
                            },
                        ],
                        finished,
                    )?;
                }
                if run.status == autov_contracts::agent_run::AgentRunStatus::Stopped {
                    let mut pending = Vec::new();
                    if authorization_required {
                        pending.push(
                            autov_contracts::agent_run::AgentRunPendingItem::AuthorizationRequired {
                                tool_name: tool_name.clone(),
                            },
                        );
                    }
                    if let Some(proposal_id) = &proposal_id {
                        pending.push(
                            autov_contracts::agent_run::AgentRunPendingItem::ProposalAdoption {
                                proposal_id: proposal_id.clone(),
                            },
                        );
                    }
                    if !pending.is_empty() {
                        run.attach_pending_items(pending, finished)?;
                    }
                }
                run.tool_calls
                    .push(autov_contracts::agent_run::AgentRunToolCallAudit {
                        tool_name,
                        succeeded,
                        elapsed_ms: elapsed_delta_ms,
                        cost_units: 0,
                        error_code,
                        proposal_id,
                        revision_id,
                    });
                let run = {
                    let mut uow = self.open_uow()?;
                    autov_core::agent_run::update_agent_run(&mut uow, &run)?
                };
                let response = match outcome {
                    Ok(response) => response,
                    Err(error) if authorization_required => HostResponse::Error(error),
                    Err(error) => return Err(error),
                };
                Ok(HostResponse::AgentToolCall(
                    autov_contracts::agent_run::AgentToolCallOutcome {
                        response: Box::new(response),
                        run,
                    },
                ))
            }
            HostRequest::ListProjectAgentRuns { project_id } => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AgentRuns(
                    autov_core::agent_run::list_agent_runs_for_project(&mut uow, &project_id)?,
                ))
            }
            HostRequest::ResumeAgentRun { run_id } => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AgentRun(Some(
                    autov_core::agent_run::resume_agent_run_after_reload(
                        &mut uow,
                        &run_id,
                        SystemClock.now_ms(),
                    )?,
                )))
            }
            HostRequest::CancelAgentRun { run_id } => {
                let mut uow = self.open_uow()?;
                let mut run =
                    autov_core::agent_run::get_agent_run(&mut uow, &run_id)?.ok_or_else(|| {
                        CoreError::not_found(format!("agent run {run_id} was not found"))
                    })?;
                run.cancel(SystemClock.now_ms())?;
                Ok(HostResponse::AgentRun(Some(
                    autov_core::agent_run::update_agent_run(&mut uow, &run)?,
                )))
            }
            HostRequest::InterruptAgentRun { run_id } => {
                let mut uow = self.open_uow()?;
                let mut run =
                    autov_core::agent_run::get_agent_run(&mut uow, &run_id)?.ok_or_else(|| {
                        CoreError::not_found(format!("agent run {run_id} was not found"))
                    })?;
                let recovery = run.interrupt(SystemClock.now_ms())?;
                let run = autov_core::agent_run::update_agent_run(&mut uow, &run)?;
                Ok(HostResponse::AgentRunInterrupted(
                    autov_contracts::agent_run::AgentRunInterruptOutcome { run, recovery },
                ))
            }
            HostRequest::ResolveSemanticTarget(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::SemanticTarget(
                    autov_core::semantic_targets::resolve_semantic_target_in_revision(
                        &mut uow, &request,
                    )?,
                ))
            }
            HostRequest::ResolveComponentSemanticTarget(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::SemanticTarget(
                    autov_core::semantic_targets::resolve_component_semantic_target_in_revision(
                        &mut uow, &request,
                    )?,
                ))
            }
            HostRequest::CompareComponentSemanticVersions(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ComponentSemanticVersionDiff(
                    autov_core::semantic_targets::compare_component_semantic_versions(
                        &mut uow, &request,
                    )?,
                ))
            }
            HostRequest::CompileRevisionPrerequisites(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::RevisionPrerequisites(
                    autov_core::prerequisite_compiler::compile_revision_prerequisites(
                        &mut uow, &request,
                    )?,
                ))
            }
            HostRequest::CreateRevisionPrerequisitePlan(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::Plan(
                    autov_core::prerequisite_compiler::create_revision_prerequisite_plan(
                        &mut uow, &request,
                    )?,
                ))
            }
            HostRequest::GetJobObservation(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::JobObservation(
                    autov_core::observation::job_compact_observation(&mut uow, &request)?,
                ))
            }
            HostRequest::GetAcceptanceObservation(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AcceptanceObservation(
                    autov_core::observation::acceptance_compact_observation(&mut uow, &request)?,
                ))
            }
            HostRequest::GetImportObservation(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ImportObservation(
                    autov_core::observation::import_compact_observation(&mut uow, &request)?,
                ))
            }
            HostRequest::GetExecutionObservation(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ExecutionObservation(
                    autov_core::observation::execution_compact_observation(&mut uow, &request)?,
                ))
            }
            HostRequest::GetPreviewObservation(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::PreviewObservation(
                    autov_core::observation::preview_compact_observation(&mut uow, &request)?,
                ))
            }
            HostRequest::GetIssueObservation(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::IssueObservation(
                    autov_core::observation::issue_compact_observation(
                        &mut uow,
                        &request,
                        SystemClock.now_ms(),
                    )?,
                ))
            }
            HostRequest::GetArtifactObservation(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ArtifactObservation(
                    autov_core::observation::artifact_compact_observation(&mut uow, &request)?,
                ))
            }
            HostRequest::GetObservationDetail(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ObservationDetail(
                    autov_core::observation::observation_detail(
                        &mut uow,
                        &request,
                        SystemClock.now_ms(),
                    )?,
                ))
            }
            HostRequest::GetExperienceStatistics(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ExperienceStatistics(
                    autov_core::experience::derive_experience_statistics(&mut uow, &request)?,
                ))
            }
            HostRequest::SaveDeliveryProfile(profile) => {
                let mut uow = self.open_uow()?;
                autov_core::delivery_profile::save_delivery_profile(
                    &mut uow,
                    &profile,
                    SystemClock.now_ms(),
                )?;
                Ok(HostResponse::DeliveryProfile(Some(profile)))
            }
            HostRequest::GetDeliveryProfile {
                profile_id,
                version,
            } => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::DeliveryProfile(
                    autov_core::delivery_profile::get_delivery_profile(
                        &mut uow,
                        &profile_id,
                        &version,
                    )?,
                ))
            }
            HostRequest::CreateDeliveryRevision(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::DeliveryRevision(Some(
                    autov_core::delivery_profile::create_delivery_revision(
                        &mut uow,
                        request.delivery_revision_id,
                        request.project_id,
                        request.revision_id,
                        &request.profile_id,
                        &request.profile_version,
                        &request.variant,
                        SystemClock.now_ms(),
                    )?,
                )))
            }
            HostRequest::GetDeliveryRevision {
                delivery_revision_id,
            } => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::DeliveryRevision(
                    autov_core::delivery_profile::get_delivery_revision(
                        &mut uow,
                        &delivery_revision_id,
                    )?,
                ))
            }
            HostRequest::UpdateDeliveryRevision(revision) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::DeliveryRevision(Some(
                    autov_core::delivery_profile::update_delivery_revision(&mut uow, &revision)?,
                )))
            }
            HostRequest::ListDeliveryRevisions {
                project_id,
                revision_id,
            } => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::DeliveryRevisions(
                    autov_core::delivery_profile::list_delivery_revisions(
                        &mut uow,
                        &project_id,
                        &revision_id,
                    )?,
                ))
            }
            HostRequest::GetComponentPack { pack_id, version } => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ComponentPack(
                    component_packs::get_component_pack(&mut uow, &pack_id, &version)?,
                ))
            }
            HostRequest::ListComponentPacks => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::ComponentPacks(
                    component_packs::list_component_packs(&mut uow)?,
                ))
            }
            HostRequest::RegisterPackDocument(request) => self.register_pack_document(&request),
            HostRequest::GetPackDocument(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::PackDocument(
                    pack_documents::get_pack_document(
                        &mut uow,
                        request.kind,
                        &request.pack_id,
                        &request.version,
                    )?,
                ))
            }
            HostRequest::ListPackDocuments(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::PackDocuments(
                    pack_documents::list_pack_documents(&mut uow, request.kind)?,
                ))
            }
            HostRequest::FindRecipeCandidates(query) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::RecipeCandidates(
                    recipe_planner::find_recipe_candidates(&mut uow, &query)?,
                ))
            }
            HostRequest::SelectRecipe(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::RecipeSelection(
                    recipe_planner::select_recipe(&mut uow, &request)?,
                ))
            }
            HostRequest::PlanRecipe(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::RecipePlan(recipe_planner::plan_recipe(
                    &mut uow,
                    &request,
                    SystemClock.now_ms(),
                )?))
            }
            HostRequest::RecipePreparation(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::RecipePreparationRequirements(
                    recipe_planner::recipe_preparation_requirements(&mut uow, &request)?,
                ))
            }
            HostRequest::ResolveRecipeSlots(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::RecipeSlotResolution(
                    recipe_planner::resolve_recipe_slots(&mut uow, &request)?,
                ))
            }
            HostRequest::PreviewRecipeProposal(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::RecipeProposalPreview(
                    recipe_planner::preview_recipe_proposal(
                        &mut uow,
                        &request,
                        SystemClock.now_ms(),
                    )?,
                ))
            }
            HostRequest::UpgradePack(request) => {
                let mut uow = self.open_uow()?;
                Ok(HostResponse::PackUpgraded(
                    pack_documents::upgrade_pack_document(
                        &mut uow,
                        &request,
                        SystemClock.now_ms(),
                    )?,
                ))
            }
            HostRequest::RegisterKnowledgePack(request) => {
                if !request.access_right_confirmed || !request.use_right_confirmed {
                    return Err(CoreError::authorization_required(
                        "knowledge registration requires confirmed access and use rights",
                    )
                    .with_stage("host.knowledge"));
                }
                if request.declarant.trim().is_empty() {
                    return Err(CoreError::validation(
                        "knowledge registration requires a declarant",
                    )
                    .with_stage("host.knowledge"));
                }
                let canonical = std::fs::canonicalize(&request.source_path).map_err(|error| {
                    CoreError::new(
                        ErrorCode::Io,
                        format!(
                            "could not resolve knowledge pack {:?}: {error}",
                            request.source_path
                        ),
                    )
                    .with_stage("host.knowledge")
                })?;
                let metadata = std::fs::metadata(&canonical).map_err(|error| {
                    CoreError::new(
                        ErrorCode::Io,
                        format!("could not inspect knowledge pack {:?}: {error}", canonical),
                    )
                    .with_stage("host.knowledge")
                })?;
                if !metadata.is_file() {
                    return Err(CoreError::new(
                        ErrorCode::InvalidInput,
                        "knowledge pack must be a regular file",
                    )
                    .with_stage("host.knowledge"));
                }
                if metadata.len() > MAX_KNOWLEDGE_PACK_BYTES {
                    return Err(CoreError::new(
                        ErrorCode::InvalidInput,
                        "knowledge pack exceeds the local registration limit",
                    )
                    .with_stage("host.knowledge"));
                }
                let bytes = std::fs::read(&canonical).map_err(|error| {
                    CoreError::new(
                        ErrorCode::Io,
                        format!("could not read knowledge pack {:?}: {error}", canonical),
                    )
                    .with_stage("host.knowledge")
                })?;
                let pack: KnowledgePack = serde_json::from_slice(&bytes).map_err(|error| {
                    CoreError::validation(format!(
                        "knowledge pack JSON could not be parsed: {error}"
                    ))
                    .with_stage("host.knowledge")
                })?;
                pack.validate()?;
                let source_hash = ContentHash::from_bytes(&bytes);
                let mut uow = self.open_uow()?;
                let entries = knowledge::register_knowledge_pack(
                    &mut uow,
                    &self.workspace_id,
                    request.project_id.as_ref(),
                    &pack,
                    &source_hash,
                    SystemClock.now_ms(),
                )?;
                Ok(HostResponse::KnowledgeEntries(entries))
            }
            HostRequest::SearchKnowledge(request) => {
                let mut uow = self.open_uow()?;
                let entries = knowledge::search_knowledge(
                    &mut uow,
                    request.project_id.as_ref(),
                    &request.query,
                    request.reference.as_deref(),
                )?;
                Ok(HostResponse::KnowledgeEntries(entries))
            }
            HostRequest::GetKnowledgeEntry {
                knowledge_id,
                project_id,
            } => {
                let mut uow = self.open_uow()?;
                let entry =
                    knowledge::get_knowledge_entry(&mut uow, &knowledge_id, project_id.as_ref())?;
                Ok(HostResponse::KnowledgeEntry(entry))
            }
            HostRequest::RevokeKnowledgeEntry(request) => {
                let mut uow = self.open_uow()?;
                let entry = knowledge::revoke_knowledge_entry(
                    &mut uow,
                    &request.knowledge_id,
                    request.project_id.as_ref(),
                    SystemClock.now_ms(),
                )?;
                Ok(HostResponse::KnowledgeEntry(Some(entry)))
            }
            HostRequest::RebuildKnowledgeIndex => {
                let mut uow = self.open_uow()?;
                let rebuilt = knowledge::rebuild_knowledge_index(&mut uow)?;
                Ok(HostResponse::KnowledgeIndex(rebuilt))
            }
            HostRequest::AddContentRetentionRoot(request) => {
                let mut uow = self.open_uow()?;
                let roots = retention::add_retention_root(
                    &mut uow,
                    &request.target,
                    request.kind,
                    &request.reason,
                    &request.actor,
                    SystemClock.now_ms(),
                )?;
                Ok(HostResponse::ContentRetentionRoots(roots))
            }
            HostRequest::RemoveContentRetentionRoot(request) => {
                let mut uow = self.open_uow()?;
                let roots =
                    retention::remove_retention_root(&mut uow, &request.target, request.kind)?;
                Ok(HostResponse::ContentRetentionRoots(roots))
            }
            HostRequest::ListContentRetentionRoots => {
                let mut uow = self.open_uow()?;
                let roots = retention::list_retention_roots(&mut uow)?;
                Ok(HostResponse::ContentRetentionRoots(roots))
            }
            HostRequest::PreviewContentGc => {
                let mut uow = self.open_uow()?;
                let blobs = FileBlobStore::open(self.workspace_root.join(".autov"))?;
                let preview =
                    retention::preview_content_gc(&mut uow, &blobs, SystemClock.now_ms())?;
                Ok(HostResponse::ContentGcPreview(preview))
            }
            HostRequest::ExecuteContentGc(request) => {
                let mut uow = self.open_uow()?;
                let mut blobs = FileBlobStore::open(self.workspace_root.join(".autov"))?;
                let execution = retention::execute_content_gc(
                    &mut uow,
                    &mut blobs,
                    &request.preview_hash,
                    SystemClock.now_ms(),
                )?;
                Ok(HostResponse::ContentGcExecuted(execution))
            }
            HostRequest::ReadEvents(request) => {
                let mut uow = self.open_uow()?;
                let page = events::read_events(&mut uow, request.cursor.as_ref(), request.limit)?;
                Ok(HostResponse::EventPage(page))
            }
            HostRequest::GetPolicyEpoch => {
                let mut uow = self.open_uow()?;
                let epoch = policy::current_policy_epoch(&mut uow, &self.workspace_id)?;
                Ok(HostResponse::PolicyEpoch(epoch))
            }
            HostRequest::AdvancePolicyEpoch { expected_epoch } => {
                let mut uow = self.open_uow()?;
                let epoch =
                    policy::advance_policy_epoch(&mut uow, &self.workspace_id, expected_epoch)?;
                Ok(HostResponse::PolicyEpoch(epoch))
            }
            HostRequest::CreateAcceptanceReport(request) => {
                let mut uow = self.open_uow()?;
                let report = delivery::create_acceptance_report(
                    &mut uow,
                    &request.job_id,
                    SystemClock.now_ms(),
                )?;
                Ok(HostResponse::AcceptanceReport(Some(report)))
            }
            HostRequest::GetAcceptanceReport { job_id } => {
                let mut uow = self.open_uow()?;
                let report = delivery::get_acceptance_report(&mut uow, &job_id)?;
                Ok(HostResponse::AcceptanceReport(report))
            }
            HostRequest::ListProjectJobs {
                workspace_id,
                project_id,
            } => {
                if workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "job list targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::Jobs(job::list_project_jobs(
                    &mut uow,
                    &workspace_id,
                    &project_id,
                )?))
            }
            HostRequest::ListProjectAcceptanceReports {
                workspace_id,
                project_id,
            } => {
                if workspace_id != self.workspace_id {
                    return Err(CoreError::new(
                        ErrorCode::WorkspaceMismatch,
                        "delivery list targets a different workspace",
                    ));
                }
                let mut uow = self.open_uow()?;
                Ok(HostResponse::AcceptanceReports(
                    delivery::list_project_acceptance_reports(
                        &mut uow,
                        &workspace_id,
                        &project_id,
                    )?,
                ))
            }
            HostRequest::RecordAcceptanceReview(request) => {
                let mut uow = self.open_uow()?;
                let report = delivery::record_acceptance_review(
                    &mut uow,
                    &request.job_id,
                    request.decision,
                    &request.actor,
                    request.note.as_deref(),
                    SystemClock.now_ms(),
                )?;
                Ok(HostResponse::AcceptanceReport(Some(report)))
            }
            HostRequest::ExportArtifact(request) => {
                let receipt = self.export_artifact(request)?;
                Ok(HostResponse::ExportReceipt(receipt))
            }
            HostRequest::ListExportReceipts { job_id } => {
                let mut uow = self.open_uow()?;
                let receipts = delivery::list_export_receipts(&mut uow, &job_id)?;
                Ok(HostResponse::ExportReceipts(receipts))
            }
            HostRequest::RefreshPlanEstimate { plan_id } => {
                let mut uow = self.open_uow()?;
                let estimate = plan_observation::refresh_plan_estimate(
                    &mut uow,
                    &plan_id,
                    SystemClock.now_ms(),
                )?;
                Ok(HostResponse::PlanEstimate(estimate))
            }
            HostRequest::ListPlanEstimates { plan_id } => {
                let mut uow = self.open_uow()?;
                let estimates = plan_observation::list_plan_estimates(&mut uow, &plan_id)?;
                Ok(HostResponse::PlanEstimates(estimates))
            }
            HostRequest::DiagnosePlanRoute { plan_id } => {
                let available = available_capability_snapshot(
                    self.providers.source_fetch.is_some(),
                    self.providers.local_import.is_some(),
                )?;
                let mut uow = self.open_uow()?;
                let decision = plan_observation::diagnose_plan_route(
                    &mut uow,
                    &plan_id,
                    &available,
                    SystemClock.now_ms(),
                )?;
                Ok(HostResponse::RouteDecision(decision))
            }
            HostRequest::ListRouteDecisions { plan_id } => {
                let mut uow = self.open_uow()?;
                let decisions = plan_observation::list_route_decisions(&mut uow, &plan_id)?;
                Ok(HostResponse::RouteDecisions(decisions))
            }
            HostRequest::GetApprovalSnapshot { plan_id } => {
                let mut uow = self.open_uow()?;
                let snapshot =
                    plan_observation::approval_snapshot(&mut uow, &plan_id, SystemClock.now_ms())?;
                Ok(HostResponse::ApprovalSnapshot(snapshot))
            }
            HostRequest::GetCapabilityRegistry => {
                let snapshot = self.current_capability_registry()?;
                Ok(HostResponse::CapabilityRegistry(snapshot))
            }
            HostRequest::GetCapabilityDisclosure(request) => {
                let declared = all_capability_snapshot()?;
                let registry = self.current_capability_registry()?;
                if request.level == autov_contracts::observation::CapabilityDisclosureLevel::L1 {
                    let (reviewed_recipes, reviewed_recipes_truncated) = {
                        let mut uow = self.open_uow()?;
                        capability_disclosure::reviewed_recipe_disclosures(&mut uow)?
                    };
                    return Ok(HostResponse::CapabilityDisclosure(
                        capability_disclosure::capability_disclosure_with_reviewed_recipes(
                            &declared,
                            &registry,
                            &reviewed_recipes,
                            reviewed_recipes_truncated,
                            &request,
                        )?,
                    ));
                }
                Ok(HostResponse::CapabilityDisclosure(
                    capability_disclosure::capability_disclosure(&declared, &registry, &request)?,
                ))
            }
            HostRequest::ProbeCapabilities => {
                let snapshot = self.current_capability_registry()?;
                let mut uow = self.open_uow()?;
                capability_registry::persist_registry_snapshot(&mut uow, &snapshot)?;
                Ok(HostResponse::CapabilityRegistry(snapshot))
            }
            HostRequest::ProbeVideoEncoders => {
                let provider = self.providers.media_ops.as_ref().ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::UnsupportedCapability,
                        "media.ops provider is not configured",
                    )
                })?;
                let result = provider.execute(
                    &autov_contracts::media_ops::MediaOpRequest::ProbeEncoders,
                    &autov_contracts::ports::CancelToken::new(),
                )?;
                match result {
                    autov_contracts::media_ops::MediaOpResult::ProbeEncoders { report } => {
                        let snapshot = capability_registry::attach_video_encoder_report(
                            self.current_capability_registry()?,
                            &report,
                        )?;
                        let mut uow = self.open_uow()?;
                        capability_registry::persist_registry_snapshot(&mut uow, &snapshot)?;
                        Ok(HostResponse::VideoEncoderCapabilities(report))
                    }
                    _ => Err(CoreError::new(
                        ErrorCode::WorkerFailed,
                        "media.ops returned an unexpected result for encoder probe",
                    )),
                }
            }
            HostRequest::ListCapabilitySnapshots => {
                let mut uow = self.open_uow()?;
                let snapshots = capability_registry::list_registry_snapshots(&mut uow)?;
                Ok(HostResponse::CapabilitySnapshots(snapshots))
            }
        }
    }

    fn open_uow(&self) -> CoreResult<SqliteUnitOfWork> {
        SqliteUnitOfWork::open(self.database_path())
    }

    fn current_capability_registry(&self) -> CoreResult<CapabilityRegistrySnapshot> {
        let declared = all_capability_snapshot()?;
        let installed = available_provider_builds(
            self.providers.source_fetch.is_some(),
            self.providers.local_import.is_some(),
        )
        .into_keys()
        .collect::<BTreeSet<_>>();
        let parallelism = std::thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(0);
        let device_class = format!(
            "{}-{}-{parallelism}cpu",
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        let mut uow = self.open_uow()?;
        capability_registry::current_registry_snapshot(
            &mut uow,
            &declared,
            &installed,
            &device_class,
            SystemClock.now_ms(),
        )
    }

    fn export_artifact(&self, request: ExportArtifactRequest) -> CoreResult<ExportReceipt> {
        let mut uow = self.open_uow()?;
        let authorization =
            delivery::authorize_artifact_export(&mut uow, &request.job_id, &request.artifact_id)?;
        drop(uow);
        let target = export::resolve_target(
            &self.workspace_root,
            &request.target_path,
            request.overwrite,
        )?;
        let blobs = self.blob_store()?;
        if !blobs.validate(&authorization.artifact.content_hash)? {
            return Err(CoreError::new(
                ErrorCode::BlobCorrupt,
                "export source blob is missing or invalid",
            )
            .with_stage("delivery.export"));
        }
        let blob_path = blobs.path_for(&authorization.artifact.content_hash)?;
        let now_ms = SystemClock.now_ms();
        let receipt = ExportReceipt {
            receipt_id: export::new_export_id(
                &authorization.job_id,
                &authorization.artifact.artifact_id,
                &target.path,
                now_ms,
            )?,
            job_id: authorization.job_id,
            acceptance_id: authorization.acceptance_id,
            artifact_id: authorization.artifact.artifact_id,
            content_hash: authorization.artifact.content_hash,
            byte_len: authorization.artifact.byte_len,
            target_redacted: export::redact_path(&target.path),
            overwritten: target.existed,
            actor: request.actor,
            exported_at_ms: now_ms,
        };
        receipt.validate()?;
        export::write_verified_blob(
            &blob_path,
            &target,
            &receipt.content_hash,
            receipt.byte_len,
            request.overwrite,
        )?;
        let mut uow = self.open_uow()?;
        delivery::record_export_receipt(&mut uow, &receipt)?;
        Ok(receipt)
    }

    fn issue_approval_grant(
        &self,
        request: IssueApprovalGrantRequest,
    ) -> CoreResult<ApprovalGrant> {
        let mut uow = self.open_uow()?;
        let (plan, policy_epoch) = within_transaction(&mut uow, |repositories| {
            let plan = repositories.plans().get_plan(&request.plan_id)?;
            let policy_epoch = repositories.policy().policy_epoch(&self.workspace_id)?;
            Ok((plan, policy_epoch))
        })?;
        let plan = plan
            .ok_or_else(|| CoreError::not_found(format!("plan {} not found", request.plan_id)))?;
        plan.verify_hash()?;
        if plan.contract.scope.workspace_id() != &self.workspace_id {
            return Err(CoreError::new(
                ErrorCode::WorkspaceMismatch,
                "approval plan belongs to a different workspace",
            ));
        }
        let required_actions = required_authorization_actions(&plan.contract);
        if !required_actions.contains(&request.action) {
            return Err(CoreError::validation(format!(
                "action {:?} is not required by this plan",
                request.action
            )));
        }
        let now_ms = SystemClock.now_ms();
        if request
            .expires_at_ms
            .is_some_and(|expires_at_ms| expires_at_ms <= now_ms)
        {
            return Err(CoreError::validation(
                "approval grant expiry must be in the future",
            ));
        }
        let grant_request = GrantIssueRequest {
            grant_id: request.grant_id,
            workspace_id: self.workspace_id.clone(),
            project_id: plan.contract.scope.project_id().cloned(),
            actor: request.actor,
            action: request.action,
            origin: ApprovalOrigin::TrustedLocalUserUi,
            plan_id: Some(plan.plan_id.clone()),
            plan_hash: Some(plan.canonical_plan_hash.clone()),
            agent_run_id: None,
            data_classes: Default::default(),
            destinations: plan.contract.approved_data_destinations.clone(),
            cost_upper_bound: plan.contract.cost_upper_bound,
            resource_limits: Some(plan.contract.resource_limits.clone()),
            issued_at_ms: now_ms,
            expires_at_ms: request.expires_at_ms,
            policy_epoch,
            remaining_uses: request.remaining_uses,
        };
        policy::issue_grant(&mut uow, grant_request)
    }

    fn revoke_approval_grant(&self, grant_id: &GrantId) -> CoreResult<ApprovalGrant> {
        let mut uow = self.open_uow()?;
        let grant = within_transaction(&mut uow, |repositories| {
            repositories.policy().get_grant(grant_id)
        })?
        .ok_or_else(|| CoreError::not_found(format!("grant {grant_id} not found")))?;
        if grant.workspace_id != self.workspace_id {
            return Err(CoreError::new(
                ErrorCode::WorkspaceMismatch,
                "approval grant belongs to a different workspace",
            ));
        }
        policy::revoke_grant(&mut uow, grant_id, SystemClock.now_ms())
    }

    fn database_path(&self) -> PathBuf {
        self.workspace_root.join(".autov").join("autov.db")
    }

    fn blob_store(&self) -> CoreResult<FileBlobStore> {
        FileBlobStore::open(self.workspace_root.join(".autov"))
    }

    fn spawn_job(&self, job_id: JobId) -> CoreResult<()> {
        let workspace_root = self.workspace_root.clone();
        let providers = self.providers.clone();
        let cancel = CancelToken::new();
        {
            let mut cancellations = self.job_cancellations.lock().map_err(|_| {
                CoreError::new(
                    ErrorCode::Internal,
                    "job cancellation registry lock is poisoned",
                )
            })?;
            if cancellations.contains_key(&job_id) {
                return Ok(());
            }
            cancellations.insert(job_id.clone(), cancel.clone());
        }
        let cancellations = Arc::clone(&self.job_cancellations);
        let job_id_for_thread = job_id.clone();
        let job_id_for_error = job_id.clone();
        std::thread::Builder::new()
            .name(format!("autov-job-{}", job_id.as_str()))
            .spawn(move || {
                if let Err(error) =
                    execute_job_thread(workspace_root, providers, job_id_for_thread.clone(), cancel)
                {
                    eprintln!("job {job_id_for_thread}: execution failed: {error}");
                }
                if let Ok(mut registry) = cancellations.lock() {
                    registry.remove(&job_id_for_thread);
                }
            })
            .map(|_| ())
            .map_err(|error| {
                if let Ok(mut registry) = self.job_cancellations.lock() {
                    registry.remove(&job_id_for_error);
                }
                CoreError::new(
                    ErrorCode::WorkerFailed,
                    format!("could not start job worker: {error}"),
                )
            })
    }

    fn job_result(&self, job_id: &JobId) -> CoreResult<JobResult> {
        let mut uow = self.open_uow()?;
        let job = job::get_job(&mut uow, job_id)?
            .ok_or_else(|| CoreError::not_found(format!("job {job_id} not found")))?;
        let refs = job::job_result_refs(&mut uow, job_id)?;
        let import_report = within_transaction(&mut uow, |repositories| {
            repositories.content().get_import_report(job_id)
        })?;
        let blob_store = self.blob_store()?;
        let mut artifacts = Vec::with_capacity(refs.len());
        for artifact_ref in refs {
            if let Some(artifact) =
                autov_core::transaction::within_transaction(&mut uow, |repositories| {
                    repositories
                        .content()
                        .get_artifact(&artifact_ref.artifact_id)
                })?
            {
                let path = blob_store.path_for(&artifact.content_hash)?;
                artifacts.push(ArtifactView {
                    artifact,
                    path: path.to_string_lossy().into_owned(),
                });
            }
        }
        let result = JobResult {
            job,
            artifacts,
            import_report,
        };
        if result.job.state == JobState::Succeeded {
            let preview_artifact = result.artifacts.iter().find(|view| {
                view.artifact.kind == autov_contracts::content::ArtifactKind::PreviewFrame
            });
            if let Some(preview_artifact) = preview_artifact {
                if let Some(plan_envelope) =
                    autov_core::plan::get_plan(&mut uow, &result.job.plan_id)?
                {
                    if plan_envelope.contract.purpose == autov_contracts::plan::PlanPurpose::Preview
                    {
                        if let Some(manifest) =
                            autov_core::render_cache::manifest_from_plan(&plan_envelope)?
                        {
                            let entry = autov_contracts::ports::StoredSegmentCacheEntry {
                                cache_key: manifest.cache_key()?,
                                dependency_json: autov_contracts::canonical::canonical_json(
                                    &manifest,
                                )?,
                                job_id: result.job.job_id.clone(),
                                artifact_id: preview_artifact.artifact.artifact_id.clone(),
                                content_hash: preview_artifact.artifact.content_hash.clone(),
                                plan_node_id: manifest.plan_node_id.clone(),
                                created_at_ms: SystemClock.now_ms(),
                            };
                            within_transaction(&mut uow, |repositories| {
                                repositories.render_cache().insert_segment_cache(&entry)
                            })?;
                            record_cache_execution_audit(
                                &mut uow,
                                &result.job,
                                &plan_envelope,
                                &manifest,
                                &entry.content_hash,
                                false,
                            )?;
                        }
                    }
                }
            }
            let video_artifact = result.artifacts.iter().find(|view| {
                view.artifact.kind == autov_contracts::content::ArtifactKind::RenderedVideo
            });
            if let Some(video_artifact) = video_artifact {
                if let Some(plan_envelope) =
                    autov_core::plan::get_plan(&mut uow, &result.job.plan_id)?
                {
                    if plan_envelope.contract.purpose
                        == autov_contracts::plan::PlanPurpose::Production
                    {
                        if let Some(manifest) =
                            autov_core::render_cache::manifest_from_production_plan(&plan_envelope)?
                        {
                            let entry = autov_contracts::ports::StoredSegmentCacheEntry {
                                cache_key: manifest.cache_key()?,
                                dependency_json: autov_contracts::canonical::canonical_json(
                                    &manifest,
                                )?,
                                job_id: result.job.job_id.clone(),
                                artifact_id: video_artifact.artifact.artifact_id.clone(),
                                content_hash: video_artifact.artifact.content_hash.clone(),
                                plan_node_id: manifest.plan_node_id.clone(),
                                created_at_ms: SystemClock.now_ms(),
                            };
                            within_transaction(&mut uow, |repositories| {
                                repositories.render_cache().insert_segment_cache(&entry)
                            })?;
                            record_cache_execution_audit(
                                &mut uow,
                                &result.job,
                                &plan_envelope,
                                &manifest,
                                &entry.content_hash,
                                false,
                            )?;
                        }
                    }
                }
            }
        }
        Ok(result)
    }

    fn artifact_view(&self, request: &ArtifactViewRequest) -> CoreResult<Option<ArtifactView>> {
        let mut uow = self.open_uow()?;
        let artifact = autov_core::transaction::within_transaction(&mut uow, |repositories| {
            repositories.content().get_artifact(&request.artifact_id)
        })?;
        let Some(artifact) = artifact else {
            return Ok(None);
        };
        let blob_store = self.blob_store()?;
        let path = blob_store.path_for(&artifact.content_hash)?;
        Ok(Some(ArtifactView {
            artifact,
            path: path.to_string_lossy().into_owned(),
        }))
    }

    fn register_component_pack(
        &self,
        request: &RegisterComponentPackRequest,
    ) -> CoreResult<HostResponse> {
        if request.review_ref.trim().is_empty() {
            return Err(CoreError::validation(
                "component pack registration requires a non-empty review reference",
            )
            .with_stage("host.component_pack"));
        }
        let canonical = std::fs::canonicalize(&request.source_path).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!(
                    "could not resolve component pack manifest {:?}: {error}",
                    request.source_path
                ),
            )
            .with_stage("host.component_pack")
        })?;
        let metadata = std::fs::metadata(&canonical).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!(
                    "could not inspect component pack manifest {:?}: {error}",
                    canonical
                ),
            )
            .with_stage("host.component_pack")
        })?;
        if !metadata.is_file() {
            return Err(CoreError::new(
                ErrorCode::InvalidInput,
                "component pack manifest must be a regular file",
            )
            .with_stage("host.component_pack"));
        }
        if metadata.len() > MAX_COMPONENT_PACK_MANIFEST_BYTES {
            return Err(CoreError::new(
                ErrorCode::InvalidInput,
                "component pack manifest exceeds the local registration limit",
            )
            .with_stage("host.component_pack"));
        }
        let bytes = std::fs::read(&canonical).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!(
                    "could not read component pack manifest {:?}: {error}",
                    canonical
                ),
            )
            .with_stage("host.component_pack")
        })?;
        let manifest = ComponentPackManifest::from_json_bytes(&bytes)
            .map_err(|error| error.with_stage("host.component_pack"))?;
        let mut uow = self.open_uow()?;
        let registered = component_packs::register_component_pack(
            &mut uow,
            manifest,
            &request.review_ref,
            SystemClock.now_ms(),
        )?;
        Ok(HostResponse::ComponentPack(Some(registered)))
    }

    fn register_pack_document(
        &self,
        request: &autov_contracts::api::RegisterPackDocumentRequest,
    ) -> CoreResult<HostResponse> {
        if request.review_ref.trim().is_empty() {
            return Err(CoreError::validation(
                "pack document registration requires a non-empty review reference",
            )
            .with_stage("host.pack_document"));
        }
        let canonical = std::fs::canonicalize(&request.source_path).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!(
                    "could not resolve pack document manifest {:?}: {error}",
                    request.source_path
                ),
            )
            .with_stage("host.pack_document")
        })?;
        let bytes = std::fs::read(&canonical).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!(
                    "could not read pack document manifest {:?}: {error}",
                    canonical
                ),
            )
            .with_stage("host.pack_document")
        })?;
        let mut uow = self.open_uow()?;
        let now_ms = SystemClock.now_ms();
        let registered = match request.kind {
            autov_contracts::pack_document::PackDocumentKind::Template => {
                let manifest =
                    autov_contracts::template_pack::TemplatePackManifest::from_json_bytes(&bytes)
                        .map_err(|error| error.with_stage("host.pack_document"))?;
                pack_documents::register_template_pack(
                    &mut uow,
                    &manifest,
                    &request.review_ref,
                    now_ms,
                )?
            }
            autov_contracts::pack_document::PackDocumentKind::Brand => {
                let manifest =
                    autov_contracts::brand_pack::BrandPackManifest::from_json_bytes(&bytes)
                        .map_err(|error| error.with_stage("host.pack_document"))?;
                pack_documents::register_brand_pack(
                    &mut uow,
                    &manifest,
                    &request.review_ref,
                    now_ms,
                )?
            }
            autov_contracts::pack_document::PackDocumentKind::ScenarioKit => {
                let manifest =
                    autov_contracts::scenario_kit::ScenarioKitManifest::from_json_bytes(&bytes)
                        .map_err(|error| error.with_stage("host.pack_document"))?;
                pack_documents::register_ready_scenario_kit(
                    &mut uow,
                    &manifest,
                    &request.review_ref,
                    now_ms,
                )?
            }
            autov_contracts::pack_document::PackDocumentKind::Recipe => {
                let manifest = autov_contracts::recipe::RecipeManifest::from_json_bytes(&bytes)
                    .map_err(|error| error.with_stage("host.pack_document"))?;
                pack_documents::register_recipe(&mut uow, &manifest, &request.review_ref, now_ms)?
            }
        };
        Ok(HostResponse::PackDocument(Some(registered)))
    }
}

pub fn database_path(workspace_root: &Path) -> PathBuf {
    workspace_root.join(".autov").join("autov.db")
}

fn execute_job_thread(
    workspace_root: PathBuf,
    providers: Arc<Providers>,
    job_id: JobId,
    cancel: CancelToken,
) -> CoreResult<()> {
    let clock = SystemClock;
    let mut uow = SqliteUnitOfWork::open(workspace_root.join(".autov").join("autov.db"))?;
    let mut blobs = FileBlobStore::open(workspace_root.join(".autov"))?;
    job::run_job(
        &mut uow,
        providers.as_ref(),
        &mut blobs,
        &clock,
        &job_id,
        &cancel,
    )?;
    Ok(())
}

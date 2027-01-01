use crate::clock::Clock;
use crate::ids::{artifact_id_for, asset_id_for, import_session_id_for, lease_id_for};
use crate::plan_support::{LOCAL_IMPORT_STAGING_LABEL, SOURCE_FETCH_STAGING_LABEL};
use crate::policy::{budget_entry_id_for_job, transition_budget_in_repositories};
use crate::transaction::within_transaction;
use autov_contracts::canonical::{canonical_hash, sha256_hex};
use autov_contracts::capability::{
    source_fetch_origin, FileSource, MediaComposeRequest, MediaEncodeSpec, MediaProbeRequest,
    MediaVideoInput, RenderedFrames,
};
use autov_contracts::content::{
    Artifact, ArtifactKind, ArtifactRef, Asset, AssetKind, ContentHash, ImportReport,
    ImportSession, ImportSessionState, ImportSourceKind, Representation, RepresentationKind,
    RightsRecord, RightsStatus,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{JobId, LeaseId, NodeId, ProjectId, WorkspaceId};
use autov_contracts::job::{
    AttemptState, CancelOutcome, Job, JobNodeAttempt, JobState, Lease, RemoteOperation,
    RemoteOperationResolution, RemoteOperationState,
};
use autov_contracts::media_ops::{MediaOpRequest, MediaOpResult};
use autov_contracts::plan::{
    GraphNode, MediaGraph, NodeParameters, PlanEnvelope, PlanPurpose, PlanScope, ResourceLimits,
};
use autov_contracts::policy::BudgetState;
use autov_contracts::ports::{
    AttemptContext, BlobStore, CancelToken, Providers, Repositories, UnitOfWork,
};
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ClaimedAttempt {
    pub job_id: JobId,
    pub node_id: NodeId,
    pub attempt_no: u32,
    pub lease_epoch: u64,
    pub lease_id: LeaseId,
}

impl ClaimedAttempt {
    pub fn context(&self) -> AttemptContext {
        AttemptContext {
            job_id: self.job_id.clone(),
            node_id: self.node_id.clone(),
            attempt_no: self.attempt_no,
            lease_epoch: self.lease_epoch,
            lease_id: self.lease_id.clone(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LeaseRecoveryReport {
    pub expired_leases: usize,
    pub requeued_job_ids: Vec<JobId>,
    pub cancelled_job_ids: Vec<JobId>,
    pub reconciling_job_ids: Vec<JobId>,
}

/// Lease duration used for a claimed node attempt. The host renews active
/// leases while the attempt is running; recovery only runs after expiry.
pub const ATTEMPT_LEASE_DURATION_MS: i64 = 600_000;

pub fn list_project_jobs(
    uow: &mut dyn UnitOfWork,
    workspace_id: &WorkspaceId,
    project_id: &ProjectId,
) -> CoreResult<Vec<Job>> {
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(project_id)?
            .ok_or_else(|| CoreError::not_found(format!("project {project_id} not found")))?;
        if project.workspace_id != *workspace_id {
            return Err(CoreError::new(
                ErrorCode::WorkspaceMismatch,
                "job list targets a different workspace",
            ));
        }
        let plan_ids = repositories
            .plans()
            .list_plans()?
            .into_iter()
            .filter(|plan| plan.contract.scope.project_id() == Some(project_id))
            .map(|plan| plan.plan_id)
            .collect::<std::collections::BTreeSet<_>>();
        let mut jobs = repositories
            .jobs()
            .list_jobs()?
            .into_iter()
            .filter(|job| plan_ids.contains(&job.plan_id))
            .collect::<Vec<_>>();
        jobs.sort_by(|left, right| {
            left.created_at_ms
                .cmp(&right.created_at_ms)
                .then_with(|| left.job_id.as_str().cmp(right.job_id.as_str()))
        });
        Ok(jobs)
    })
}

/// Executes one queued job synchronously on the caller's thread. The host
/// normally runs this in its background worker; it uses only provider/blob
/// ports and never hands the database to a provider.
pub fn run_job(
    uow: &mut dyn UnitOfWork,
    providers: &Providers,
    blobs: &mut dyn BlobStore,
    clock: &dyn Clock,
    job_id: &JobId,
    cancel: &CancelToken,
) -> CoreResult<Job> {
    let (job, plan) = load_job_and_plan(uow, job_id)?;
    if job.state.is_terminal() {
        return Ok(job);
    }
    if job.cancel_requested || job.state == JobState::Cancelling || cancel.is_cancelled() {
        return finish_cancelled(uow, job_id, None, clock.now_ms());
    }
    if job.state != JobState::Queued {
        return Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "this M0 runner only resumes freshly queued jobs",
        ));
    }
    let order = topological_order(&plan.contract.graph)?;
    let mut rendered: Vec<RenderedFrames> = Vec::new();
    let mut stage_dirs: Vec<PathBuf> = Vec::new();

    for (index, node_id) in order.iter().enumerate() {
        if cancel.is_cancelled() {
            let job = finish_cancelled(uow, job_id, None, clock.now_ms())?;
            cleanup_dirs(&stage_dirs);
            return Ok(job);
        }
        let node = plan
            .contract
            .graph
            .nodes
            .iter()
            .find(|node| &node.node_id == node_id)
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::Internal,
                    format!("graph node {node_id} disappeared after validation"),
                )
            })?;
        let is_final = index + 1 == order.len();
        let claim = match claim_attempt(
            uow,
            job_id,
            node_id,
            clock.now_ms(),
            ATTEMPT_LEASE_DURATION_MS,
        ) {
            Ok(claim) => claim,
            Err(error) if error.code == ErrorCode::Cancelled => {
                let job = finish_cancelled(uow, job_id, None, clock.now_ms())?;
                cleanup_dirs(&stage_dirs);
                return Ok(job);
            }
            Err(error) => {
                cleanup_dirs(&stage_dirs);
                return Err(error);
            }
        };
        let stage_dir = attempt_staging_dir(blobs, &claim)?;
        fs::create_dir_all(&stage_dir).map_err(io_error)?;
        stage_dirs.push(stage_dir.clone());
        begin_import_session_if_needed(uow, &plan, node, &claim, clock.now_ms())?;
        let remote_operation = begin_remote_operation(uow, &claim, &plan, node, clock.now_ms())?;

        let task = NodeTask {
            node,
            claim: &claim,
            plan_id: &plan.plan_id,
            plan: &plan,
            stage_dir: &stage_dir,
            is_final,
            purpose: plan.contract.purpose,
        };
        let outcome = execute_node(
            providers,
            blobs,
            clock,
            uow,
            &task,
            &mut rendered,
            cancel,
            &plan.contract.resource_limits,
        );
        match outcome {
            Ok(NodeExecution::Intermediate) => {
                match complete_attempt(uow, &claim, clock.now_ms()) {
                    Ok(()) => {}
                    Err(error) if error.code == ErrorCode::Cancelled => {
                        let job = finish_cancelled(uow, job_id, Some(&claim), clock.now_ms())?;
                        cleanup_dirs(&stage_dirs);
                        return Ok(job);
                    }
                    Err(error) => {
                        cleanup_dirs(&stage_dirs);
                        return Err(error);
                    }
                }
            }
            Ok(NodeExecution::Final { artifact }) => {
                match finalize_attempt(
                    uow,
                    &claim,
                    NodeFinalization::Artifact(artifact),
                    remote_operation.as_ref(),
                    clock.now_ms(),
                ) {
                    Ok(()) => {}
                    Err(error) if error.code == ErrorCode::Cancelled => {
                        let job = finish_cancelled(uow, job_id, Some(&claim), clock.now_ms())?;
                        cleanup_dirs(&stage_dirs);
                        return Ok(job);
                    }
                    Err(error) => {
                        cleanup_dirs(&stage_dirs);
                        return Err(error);
                    }
                }
            }
            Ok(NodeExecution::FinalImport(commit)) => {
                match finalize_attempt(
                    uow,
                    &claim,
                    NodeFinalization::Import(commit),
                    remote_operation.as_ref(),
                    clock.now_ms(),
                ) {
                    Ok(()) => {}
                    Err(error) if error.code == ErrorCode::Cancelled => {
                        let job = finish_cancelled(uow, job_id, Some(&claim), clock.now_ms())?;
                        cleanup_dirs(&stage_dirs);
                        return Ok(job);
                    }
                    Err(error) => {
                        cleanup_dirs(&stage_dirs);
                        return Err(error);
                    }
                }
            }
            Err(error) if error.code == ErrorCode::Cancelled || cancel.is_cancelled() => {
                let job = finish_cancelled(uow, job_id, Some(&claim), clock.now_ms())?;
                cleanup_dirs(&stage_dirs);
                return Ok(job);
            }
            Err(error) => {
                if error.code == ErrorCode::RemoteTimeout {
                    if let Some(operation) = remote_operation.as_ref() {
                        let job =
                            mark_remote_unknown(uow, &claim, operation, &error, clock.now_ms())?;
                        cleanup_dirs(&stage_dirs);
                        return Ok(job);
                    }
                }
                if let Err(commit_error) = fail_attempt(
                    uow,
                    &claim,
                    &error,
                    remote_operation.as_ref(),
                    clock.now_ms(),
                ) {
                    if commit_error.code == ErrorCode::Cancelled {
                        let job = finish_cancelled(uow, job_id, Some(&claim), clock.now_ms())?;
                        cleanup_dirs(&stage_dirs);
                        return Ok(job);
                    }
                    return Err(commit_error);
                }
                cleanup_dirs(&stage_dirs);
                return load_job(uow, job_id);
            }
        }
    }
    cleanup_dirs(&stage_dirs);
    load_job(uow, job_id)
}

enum NodeExecution {
    Intermediate,
    Final { artifact: Artifact },
    FinalImport(ImportCommit),
}

enum NodeFinalization {
    Artifact(Artifact),
    Import(ImportCommit),
}

struct ImportCommit {
    asset: Asset,
    report: Box<ImportReport>,
    representations: Vec<Representation>,
    artifacts: Vec<Artifact>,
}

struct NodeTask<'a> {
    node: &'a GraphNode,
    claim: &'a ClaimedAttempt,
    plan_id: &'a autov_contracts::ids::PlanId,
    plan: &'a PlanEnvelope,
    stage_dir: &'a Path,
    is_final: bool,
    purpose: PlanPurpose,
}

fn remote_operation_id_for(claim: &ClaimedAttempt) -> String {
    format!(
        "remote-{}-{}-{}-{}",
        claim.job_id.as_str(),
        claim.node_id.as_str(),
        claim.attempt_no,
        claim.lease_epoch
    )
}

fn begin_remote_operation(
    uow: &mut dyn UnitOfWork,
    claim: &ClaimedAttempt,
    plan: &PlanEnvelope,
    node: &GraphNode,
    now_ms: i64,
) -> CoreResult<Option<RemoteOperation>> {
    if !matches!(node.parameters, NodeParameters::SourceFetch { .. }) {
        return Ok(None);
    }
    let request_fingerprint = ContentHash::new(canonical_hash(&node.parameters)?)?;
    let operation = RemoteOperation {
        operation_id: remote_operation_id_for(claim),
        job_id: claim.job_id.clone(),
        plan_node_id: claim.node_id.clone(),
        attempt_no: claim.attempt_no,
        lease_epoch: claim.lease_epoch,
        provider: node.capability.as_str().to_owned(),
        request_fingerprint,
        provider_task_id: None,
        state: RemoteOperationState::Submitted,
        budget_entry_id: budget_entry_id_for_job(&claim.job_id, &plan.canonical_plan_hash),
        created_at_ms: now_ms,
        updated_at_ms: now_ms,
        resolved_at_ms: None,
        error: None,
    };
    operation.validate()?;
    within_transaction(uow, |repositories| {
        repositories.jobs().insert_remote_operation(&operation)
    })?;
    Ok(Some(operation))
}

fn update_remote_operation_in_repositories(
    repositories: &mut dyn Repositories,
    operation: &RemoteOperation,
    next_state: RemoteOperationState,
    error: Option<&CoreError>,
    now_ms: i64,
) -> CoreResult<RemoteOperation> {
    let mut updated = operation.clone();
    if updated.state != next_state {
        if !updated.state.can_transition_to(next_state) {
            return Err(CoreError::validation(format!(
                "invalid remote operation transition {:?} -> {:?}",
                updated.state, next_state
            )));
        }
        updated.state = next_state;
    }
    updated.updated_at_ms = now_ms;
    updated.resolved_at_ms = if matches!(
        next_state,
        RemoteOperationState::Succeeded | RemoteOperationState::Failed
    ) {
        Some(now_ms)
    } else {
        None
    };
    updated.error = error.cloned();
    updated.validate()?;
    repositories.jobs().update_remote_operation(&updated)?;
    Ok(updated)
}

/// Resolves the single PNG frame file produced by a preview render. The frame
/// pattern is a printf-style decimal conversion such as `frame_%06d.png`.
fn single_rendered_frame_path(frames: &RenderedFrames, frame_index: u64) -> CoreResult<PathBuf> {
    let pattern = frames.frame_pattern.as_str();
    let conversion = pattern.find('%').ok_or_else(|| {
        CoreError::validation("rendered frame pattern is missing a decimal conversion")
    })?;
    let rest = &pattern[conversion + 1..];
    let zero_padded = rest.starts_with('0');
    let digits_start = usize::from(zero_padded);
    let bytes = rest.as_bytes();
    let mut position = digits_start;
    while position < bytes.len() && bytes[position].is_ascii_digit() {
        position += 1;
    }
    if bytes.get(position) != Some(&b'd') {
        return Err(CoreError::validation(
            "rendered frame pattern must use a decimal conversion such as %06d",
        ));
    }
    let width = if position == digits_start {
        0
    } else {
        rest[digits_start..position]
            .parse::<usize>()
            .map_err(|_| CoreError::validation("rendered frame pattern width is invalid"))?
    };
    let prefix = &pattern[..conversion];
    let suffix = &rest[position + 1..];
    let file_name = if width == 0 {
        format!("{prefix}{frame_index}{suffix}")
    } else {
        format!("{prefix}{frame_index:0width$}{suffix}")
    };
    Ok(Path::new(&frames.output_dir).join(file_name))
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct CachedRenderSegment {
    first_frame: u64,
    frame_count: u64,
    width: u32,
    height: u32,
    frame_hashes: Vec<ContentHash>,
}

fn materialize_cached_render_segment(
    blobs: &dyn BlobStore,
    manifest_content_hash: &ContentHash,
    stage_dir: &Path,
    spec: &autov_contracts::capability::RenderSpec,
) -> CoreResult<Option<RenderedFrames>> {
    let manifest_path = blobs.path_for(manifest_content_hash)?;
    let bytes = fs::read(&manifest_path).map_err(io_error)?;
    let cached: CachedRenderSegment = serde_json::from_slice(&bytes).map_err(|error| {
        CoreError::new(
            ErrorCode::WorkerFailed,
            format!("cached render segment manifest is invalid: {error}"),
        )
    })?;
    if cached.first_frame != spec.frame_range.first_frame
        || cached.frame_count != spec.frame_range.frame_count
        || cached.width != spec.width
        || cached.height != spec.height
        || cached.frame_hashes.len() as u64 != cached.frame_count
    {
        return Ok(None);
    }
    let output_dir = stage_dir.join("cached-segment-frames");
    fs::create_dir_all(&output_dir).map_err(io_error)?;
    for (offset, content_hash) in cached.frame_hashes.iter().enumerate() {
        let frame_index = cached
            .first_frame
            .checked_add(u64::try_from(offset).unwrap_or(u64::MAX))
            .ok_or_else(|| CoreError::validation("cached render frame index overflow"))?;
        let source = blobs.path_for(content_hash)?;
        let destination = output_dir.join(format!("frame_{frame_index:06}.png"));
        fs::copy(&source, &destination).map_err(io_error)?;
    }
    Ok(Some(RenderedFrames {
        output_dir: output_dir.to_string_lossy().into_owned(),
        frame_pattern: "frame_%06d.png".to_owned(),
        first_frame: cached.first_frame,
        frame_count: cached.frame_count,
        width: cached.width,
        height: cached.height,
    }))
}

fn store_render_segment_cache(
    uow: &mut dyn UnitOfWork,
    blobs: &mut dyn BlobStore,
    clock: &dyn Clock,
    task: &NodeTask<'_>,
    manifest: &autov_contracts::plan::DependencyManifest,
    frames: &RenderedFrames,
) -> CoreResult<Option<ContentHash>> {
    let mut frame_paths = Vec::with_capacity(usize::try_from(frames.frame_count).unwrap_or(0));
    for offset in 0..frames.frame_count {
        let frame_index = frames
            .first_frame
            .checked_add(offset)
            .ok_or_else(|| CoreError::validation("render cache frame index overflow"))?;
        let frame_path = single_rendered_frame_path(frames, frame_index)?;
        if !frame_path.is_file() {
            return Ok(None);
        }
        frame_paths.push(frame_path);
    }
    let mut frame_hashes = Vec::with_capacity(usize::try_from(frames.frame_count).unwrap_or(0));
    for frame_path in &frame_paths {
        let committed = blobs.put_file(frame_path)?;
        frame_hashes.push(committed.content_hash);
    }
    let manifest_path = task.stage_dir.join("render-segment-cache.json");
    let manifest_json = serde_json::to_vec(&CachedRenderSegment {
        first_frame: frames.first_frame,
        frame_count: frames.frame_count,
        width: frames.width,
        height: frames.height,
        frame_hashes,
    })
    .map_err(|error| {
        CoreError::new(
            ErrorCode::WorkerFailed,
            format!("render segment cache manifest could not serialize: {error}"),
        )
    })?;
    fs::write(&manifest_path, manifest_json).map_err(io_error)?;
    let committed = blobs.put_file(&manifest_path)?;
    let artifact_id = autov_contracts::ids::ArtifactId::new(format!(
        "artifact-seg-{}",
        &committed.content_hash.as_str()[..16]
    ))?;
    let artifact = Artifact {
        artifact_id: artifact_id.clone(),
        content_hash: committed.content_hash.clone(),
        media_type: "application/json".to_owned(),
        byte_len: committed.byte_len,
        kind: ArtifactKind::Other,
        created_at_ms: clock.now_ms(),
    };
    let entry = autov_contracts::ports::StoredSegmentCacheEntry {
        cache_key: manifest.cache_key()?,
        dependency_json: autov_contracts::canonical::canonical_json(manifest)?,
        job_id: task.claim.job_id.clone(),
        artifact_id,
        content_hash: committed.content_hash.clone(),
        plan_node_id: task.node.node_id.clone(),
        created_at_ms: clock.now_ms(),
    };
    within_transaction(uow, |repositories| {
        if repositories
            .content()
            .get_artifact(&artifact.artifact_id)?
            .is_none()
        {
            repositories.content().insert_artifact(&artifact)?;
        }
        repositories.render_cache().insert_segment_cache(&entry)
    })?;
    Ok(Some(committed.content_hash))
}

fn record_node_cache_audit(
    uow: &mut dyn UnitOfWork,
    task: &NodeTask<'_>,
    manifest: &autov_contracts::plan::DependencyManifest,
    content_hash: &ContentHash,
    cache_hit: bool,
    observed_dependencies: &[autov_contracts::plan::DependencyRef],
    cache_undeclared: bool,
    now_ms: i64,
) -> CoreResult<()> {
    let provider = task
        .plan
        .contract
        .node_bindings
        .get(&task.node.node_id)
        .map(|binding| binding.provider_id.clone())
        .unwrap_or_else(|| "worker".to_owned());
    let record = autov_contracts::job::ExecutionRecord {
        job_id: task.claim.job_id.clone(),
        plan_hash: task.plan.canonical_plan_hash.clone(),
        node_id: task.node.node_id.clone(),
        attempt_no: task.claim.attempt_no,
        lease_epoch: task.claim.lease_epoch,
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
        observed_dependencies: observed_dependencies.to_vec(),
        cache_undeclared,
    };
    within_transaction(uow, |repositories| {
        repositories
            .execution_records()
            .insert_execution_record(&record, now_ms)
    })
}

fn combine_rendered_segments(
    segments: &[RenderedFrames],
    stage_dir: &Path,
    spec: &autov_contracts::capability::MediaEncodeSpec,
) -> CoreResult<RenderedFrames> {
    if segments.is_empty() {
        return Err(CoreError::new(
            ErrorCode::MissingInput,
            "media compose has no preceding rendered frame sequence",
        ));
    }
    if segments.len() == 1 {
        return Ok(segments[0].clone());
    }
    let mut sorted = segments.to_vec();
    sorted.sort_by_key(|segment| segment.first_frame);
    let mut cursor = spec.first_frame;
    for segment in &sorted {
        if segment.width != spec.width || segment.height != spec.height {
            return Err(CoreError::validation(
                "rendered segment dimensions do not match the media compose spec",
            ));
        }
        if segment.first_frame != cursor {
            return Err(CoreError::validation(
                "rendered segments do not form a contiguous frame range",
            ));
        }
        cursor = cursor
            .checked_add(segment.frame_count)
            .ok_or_else(|| CoreError::validation("rendered segment frame range overflow"))?;
    }
    let expected_end = spec
        .first_frame
        .checked_add(spec.frame_count)
        .ok_or_else(|| CoreError::validation("media compose frame range overflow"))?;
    if cursor != expected_end {
        return Err(CoreError::validation(
            "rendered segments do not cover the media compose frame range",
        ));
    }
    let output_dir = stage_dir.join("combined-frames");
    fs::create_dir_all(&output_dir).map_err(io_error)?;
    for segment in &sorted {
        for offset in 0..segment.frame_count {
            let frame_index = segment
                .first_frame
                .checked_add(offset)
                .ok_or_else(|| CoreError::validation("rendered frame index overflow"))?;
            let source = single_rendered_frame_path(segment, frame_index)?;
            let destination = output_dir.join(format!("frame_{frame_index:06}.png"));
            fs::copy(&source, &destination).map_err(io_error)?;
        }
    }
    Ok(RenderedFrames {
        output_dir: output_dir.to_string_lossy().into_owned(),
        frame_pattern: "frame_%06d.png".to_owned(),
        first_frame: spec.first_frame,
        frame_count: spec.frame_count,
        width: spec.width,
        height: spec.height,
    })
}

/// Resolves the imported narration asset from the managed Blob store and
/// verifies the real media before passing a path to the Worker. The plan only
/// carries a content hash; no caller-supplied path is trusted here.
fn resolve_production_audio_path(
    providers: &Providers,
    blobs: &dyn BlobStore,
    spec: &MediaEncodeSpec,
    cancel: &CancelToken,
    limits: &ResourceLimits,
    context: &AttemptContext,
) -> CoreResult<Option<String>> {
    let Some(audio) = &spec.audio_input else {
        return Ok(None);
    };
    let timing = spec.mux_timing.as_ref().ok_or_else(|| {
        CoreError::validation("production audio requires an explicit mux timing plan")
            .with_stage("job.media_compose.audio")
    })?;
    if timing.sample_rate == 0 {
        return Err(CoreError::validation(
            "production audio mux timing requires a positive sample rate",
        )
        .with_stage("job.media_compose.audio"));
    }
    if !blobs.validate(&audio.content_hash)? {
        return Err(CoreError::new(
            ErrorCode::MissingInput,
            "production narration audio blob is missing or failed content-address validation",
        )
        .with_stage("job.media_compose.audio"));
    }
    let path = blobs.path_for(&audio.content_hash)?;
    let byte_len = fs::metadata(&path).map_err(io_error)?.len();
    let probe = providers
        .media_probe
        .probe_with_limits(
            &MediaProbeRequest {
                source: FileSource {
                    path: path.to_string_lossy().into_owned(),
                    content_hash: audio.content_hash.clone(),
                    byte_len,
                },
            },
            cancel,
            limits,
            context,
        )
        .map_err(|error| error.with_stage("job.media_compose.audio.probe"))?;
    if !probe.has_audio {
        return Err(CoreError::validation(
            "production narration asset does not contain an audio stream",
        )
        .with_stage("job.media_compose.audio"));
    }
    if probe.sample_rate != Some(timing.sample_rate) {
        return Err(CoreError::validation(format!(
            "production narration sample rate {:?} does not match the compiled mux timing {}",
            probe.sample_rate, timing.sample_rate
        ))
        .with_stage("job.media_compose.audio"));
    }
    let required_samples = timing.audio_timing.presentation.end_sample_exclusive;
    let available_samples = probe
        .duration_ms
        .checked_mul(u64::from(timing.sample_rate))
        .map(|product| product / 1_000)
        .unwrap_or(u64::MAX);
    // Probe reports duration in whole milliseconds; allow up to one millisecond
    // of rounding slack when proving the narration covers the timeline.
    if available_samples.saturating_add(u64::from(timing.sample_rate) / 1_000) < required_samples {
        return Err(CoreError::validation(format!(
            "production narration audio is shorter than the timeline ({available_samples} < {required_samples} samples)"
        ))
        .with_stage("job.media_compose.audio"));
    }
    Ok(Some(path.to_string_lossy().into_owned()))
}

fn resolve_production_video_inputs(
    providers: &Providers,
    blobs: &dyn BlobStore,
    spec: &MediaEncodeSpec,
    cancel: &CancelToken,
    limits: &ResourceLimits,
    context: &AttemptContext,
) -> CoreResult<Vec<MediaVideoInput>> {
    let mut inputs = Vec::new();
    for clip in &spec.video_clips {
        if !blobs.validate(&clip.content_hash)? {
            return Err(CoreError::new(
                ErrorCode::MissingInput,
                "production video source clip blob is missing or failed content-address validation",
            )
            .with_stage("job.media_compose.video"));
        }
        let path = blobs.path_for(&clip.content_hash)?;
        let byte_len = fs::metadata(&path).map_err(io_error)?.len();
        let probe = providers
            .media_probe
            .probe_with_limits(
                &MediaProbeRequest {
                    source: FileSource {
                        path: path.to_string_lossy().into_owned(),
                        content_hash: clip.content_hash.clone(),
                        byte_len,
                    },
                },
                cancel,
                limits,
                context,
            )
            .map_err(|error| error.with_stage("job.media_compose.video.probe"))?;
        if !probe.has_video {
            return Err(CoreError::validation(
                "production video source clip does not contain a video stream",
            )
            .with_stage("job.media_compose.video"));
        }
        if probe.width != Some(spec.width) || probe.height != Some(spec.height) {
            return Err(CoreError::validation(format!(
                "production video source clip dimensions {:?}x{:?} must match compose {}x{}",
                probe.width, probe.height, spec.width, spec.height
            ))
            .with_stage("job.media_compose.video"));
        }
        if probe.frame_rate != Some(spec.fps) {
            return Err(CoreError::validation(format!(
                "production video source clip frame rate {:?} must match compose {:?}",
                probe.frame_rate, spec.fps
            ))
            .with_stage("job.media_compose.video"));
        }
        let required_frames = clip
            .source_start_frame
            .checked_add(clip.frame_count)
            .ok_or_else(|| {
                CoreError::validation("production video source clip range overflows")
                    .with_stage("job.media_compose.video")
            })?;
        let numerator = required_frames
            .saturating_mul(1_000)
            .saturating_mul(spec.fps.den)
            .saturating_add(spec.fps.num.saturating_sub(1));
        let required_ms = numerator / spec.fps.num;
        if probe.duration_ms.saturating_add(1) < required_ms {
            return Err(CoreError::validation(format!(
                "production video source clip is too short: {}ms < {}ms",
                probe.duration_ms, required_ms
            ))
            .with_stage("job.media_compose.video"));
        }
        inputs.push(MediaVideoInput {
            path: path.to_string_lossy().into_owned(),
            content_hash: clip.content_hash.clone(),
            start_frame: clip.start_frame,
            frame_count: clip.frame_count,
            source_start_frame: clip.source_start_frame,
        });
    }
    Ok(inputs)
}

fn execute_node(
    providers: &Providers,
    blobs: &mut dyn BlobStore,
    clock: &dyn Clock,
    uow: &mut dyn UnitOfWork,
    task: &NodeTask<'_>,
    rendered: &mut Vec<RenderedFrames>,
    cancel: &CancelToken,
    limits: &ResourceLimits,
) -> CoreResult<NodeExecution> {
    let _ = task.plan.contract.graph.nodes.len();
    let node = task.node;
    let claim = task.claim;
    let stage_dir = task.stage_dir;
    let context = claim.context();
    let is_final = task.is_final;
    match &node.parameters {
        NodeParameters::RenderScene2D { spec } => {
            let preview_final = task.purpose == PlanPurpose::Preview;
            if is_final && !preview_final {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedOperation,
                    "a render node cannot be the final M0 node",
                ));
            }
            if preview_final && (!is_final || spec.frame_range.frame_count != 1) {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedOperation,
                    "a preview plan must be a single final render node for exactly one frame",
                ));
            }
            let segment_manifest = if task.purpose == PlanPurpose::Production {
                crate::render_cache::manifest_for_node(task.plan, &task.node.node_id)?
            } else {
                None
            };
            let mut observed_dependencies = Vec::new();
            let cache_undeclared = if let Some(manifest) = &segment_manifest {
                observed_dependencies = crate::render_cache::observed_dependencies_for_node(
                    task.plan,
                    &task.node.node_id,
                )?;
                crate::render_cache::has_undeclared_dependencies(manifest, &observed_dependencies)
            } else {
                false
            };
            let mut cache_asset_blocked = false;
            if task.purpose == PlanPurpose::Production && !cache_undeclared {
                if let PlanScope::Project { project_id, .. } = &task.plan.contract.scope {
                    let asset_refs = crate::render_cache::segment_asset_refs_for_node(
                        task.plan,
                        &task.node.node_id,
                    )?;
                    if !asset_refs.is_empty() {
                        let all_usable = within_transaction(uow, |repositories| {
                            for asset_ref in &asset_refs {
                                if crate::content_library::ensure_asset_reference_usable(
                                    repositories,
                                    project_id,
                                    asset_ref,
                                )
                                .is_err()
                                {
                                    return Ok(false);
                                }
                            }
                            Ok(true)
                        })?;
                        cache_asset_blocked = !all_usable;
                    }
                }
            }
            let cache_eligible = !cache_undeclared && !cache_asset_blocked;
            if let Some(manifest) = &segment_manifest {
                if cache_eligible {
                    let cache_key = manifest.cache_key()?;
                    let cached = within_transaction(uow, |repositories| {
                        repositories.render_cache().get_segment_cache(&cache_key)
                    })?;
                    if let Some(entry) = cached {
                        if let Some(cached_frames) = materialize_cached_render_segment(
                            blobs,
                            &entry.content_hash,
                            stage_dir,
                            spec,
                        )? {
                            record_node_cache_audit(
                                uow,
                                task,
                                manifest,
                                &entry.content_hash,
                                true,
                                &observed_dependencies,
                                false,
                                clock.now_ms(),
                            )?;
                            rendered.push(cached_frames);
                            return Ok(NodeExecution::Intermediate);
                        }
                    }
                }
            }
            let frames = providers
                .renderer
                .render_frames_with_limits(spec, stage_dir, cancel, limits, &context)?;
            if frames.first_frame != spec.frame_range.first_frame
                || frames.frame_count != spec.frame_range.frame_count
                || frames.width != spec.width
                || frames.height != spec.height
            {
                return Err(CoreError::new(
                    ErrorCode::WorkerFailed,
                    "renderer output does not match the approved RenderSpec",
                ));
            }
            if preview_final {
                let frame_path = single_rendered_frame_path(&frames, spec.frame_range.first_frame)?;
                let committed = blobs.put_file(&frame_path)?;
                let artifact_id =
                    artifact_id_for(&claim.job_id, &claim.node_id, claim.attempt_no, "frame")?;
                let artifact = Artifact {
                    artifact_id,
                    content_hash: committed.content_hash,
                    media_type: node.output_contract.media_type.clone(),
                    byte_len: committed.byte_len,
                    kind: node.output_contract.artifact_kind,
                    created_at_ms: clock.now_ms(),
                };
                return Ok(NodeExecution::Final { artifact });
            }
            if let Some(manifest) = &segment_manifest {
                if !cache_eligible {
                    record_node_cache_audit(
                        uow,
                        task,
                        manifest,
                        &ContentHash::new(manifest.cache_key()?)?,
                        false,
                        &observed_dependencies,
                        cache_undeclared,
                        clock.now_ms(),
                    )?;
                } else if let Some(audit_content_hash) =
                    store_render_segment_cache(uow, blobs, clock, task, manifest, &frames)?
                {
                    record_node_cache_audit(
                        uow,
                        task,
                        manifest,
                        &audit_content_hash,
                        false,
                        &observed_dependencies,
                        false,
                        clock.now_ms(),
                    )?;
                }
            }
            rendered.push(frames);
            Ok(NodeExecution::Intermediate)
        }
        NodeParameters::MediaCompose { spec } => {
            if !is_final {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedOperation,
                    "a media compose node must be final in the M0 graph",
                ));
            }
            spec.validate_encoder_selection()
                .map_err(|error| error.with_stage("job.media_compose"))?;
            spec.validate_audio_input()
                .map_err(|error| error.with_stage("job.media_compose"))?;
            let audio_input_path =
                resolve_production_audio_path(providers, blobs, spec, cancel, limits, &context)?;
            let video_inputs =
                resolve_production_video_inputs(providers, blobs, spec, cancel, limits, &context)?;
            let frames = combine_rendered_segments(rendered, stage_dir, spec)?;
            if frames.first_frame != spec.first_frame
                || frames.frame_count != spec.frame_count
                || frames.width != spec.width
                || frames.height != spec.height
            {
                return Err(CoreError::new(
                    ErrorCode::WorkerFailed,
                    "renderer output does not satisfy the media compose node contract",
                ));
            }
            let output_path = stage_dir.join("output.mp4");
            let request = MediaComposeRequest {
                frames_dir: frames.output_dir.clone(),
                frame_pattern: frames.frame_pattern.clone(),
                first_frame: frames.first_frame,
                frame_count: frames.frame_count,
                fps: spec.fps,
                width: spec.width,
                height: spec.height,
                output_path: output_path.to_string_lossy().into_owned(),
                video_codec: spec.video_codec.clone(),
                mux_timing: spec.mux_timing,
                audio_input_path,
                audio_gain_db: None,
                audio_mix_inputs: Vec::new(),
                audio_fade_in_samples: None,
                audio_fade_out_samples: None,
                audio_loudness_target_lufs: None,
                audio_true_peak_db: None,
                audio_lra_lu: None,
                video_inputs,
            };
            let result = providers
                .media_compose
                .compose_frames_with_limits(&request, cancel, limits, &context)?;
            if result.frame_count != spec.frame_count
                || result.width != spec.width
                || result.height != spec.height
            {
                return Err(CoreError::new(
                    ErrorCode::WorkerFailed,
                    "media compose output does not match the approved output contract",
                ));
            }
            let committed = blobs.put_file(Path::new(&result.output_path))?;
            let artifact_id =
                artifact_id_for(&claim.job_id, &claim.node_id, claim.attempt_no, "video")?;
            let artifact = Artifact {
                artifact_id,
                content_hash: committed.content_hash,
                media_type: node.output_contract.media_type.clone(),
                byte_len: committed.byte_len,
                kind: node.output_contract.artifact_kind,
                created_at_ms: clock.now_ms(),
            };
            Ok(NodeExecution::Final { artifact })
        }
        NodeParameters::MediaOp { request } => {
            if !is_final {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedOperation,
                    "a media op node must be final",
                ));
            }
            if task.purpose == PlanPurpose::Preview {
                if let MediaOpRequest::Decode { .. } = request {
                    let provider = providers.media_ops.as_ref().ok_or_else(|| {
                        CoreError::new(
                            ErrorCode::UnsupportedCapability,
                            "media.ops provider is not configured",
                        )
                        .with_stage("job.media_ops")
                    })?;
                    let mut execution_request = request.clone();
                    let MediaOpRequest::Decode { request: decode } = &mut execution_request else {
                        return Err(CoreError::new(
                            ErrorCode::UnsupportedOperation,
                            "preview video decode request is not a decode operation",
                        )
                        .with_stage("job.media_ops"));
                    };
                    if !blobs.validate(&decode.source.content_hash)? {
                        return Err(CoreError::new(
                            ErrorCode::MissingInput,
                            "preview video source blob is missing or failed content-address validation",
                        )
                        .with_stage("job.media_ops.preview"));
                    }
                    let source_path = blobs.path_for(&decode.source.content_hash)?;
                    decode.source.byte_len = fs::metadata(&source_path).map_err(io_error)?.len();
                    decode.source.path = source_path.to_string_lossy().into_owned();
                    decode.output_dir = stage_dir
                        .join("preview-video-source")
                        .to_string_lossy()
                        .into_owned();
                    let result = provider.execute(&execution_request, cancel)?;
                    let MediaOpResult::Decode { result } = result else {
                        return Err(CoreError::new(
                            ErrorCode::WorkerFailed,
                            "preview video decode returned an unexpected result",
                        )
                        .with_stage("job.media_ops.preview"));
                    };
                    let frame_path = Path::new(&result.output_dir).join("frame_000000.png");
                    if !frame_path.is_file() {
                        return Err(CoreError::validation(
                            "preview video decode produced no frame",
                        )
                        .with_stage("job.media_ops.preview"));
                    }
                    let canonical_stage = fs::canonicalize(stage_dir).map_err(io_error)?;
                    let canonical_frame = fs::canonicalize(&frame_path).map_err(io_error)?;
                    if !canonical_frame.starts_with(&canonical_stage) {
                        return Err(CoreError::validation(
                            "preview video frame escaped the attempt staging directory",
                        )
                        .with_stage("job.media_ops.preview"));
                    }
                    let committed = blobs.put_file(&canonical_frame)?;
                    let artifact_id = artifact_id_for(
                        &claim.job_id,
                        &claim.node_id,
                        claim.attempt_no,
                        "preview",
                    )?;
                    let artifact = Artifact {
                        artifact_id,
                        content_hash: committed.content_hash,
                        media_type: node.output_contract.media_type.clone(),
                        byte_len: committed.byte_len,
                        kind: node.output_contract.artifact_kind,
                        created_at_ms: clock.now_ms(),
                    };
                    return Ok(NodeExecution::Final { artifact });
                }
            }
            let Some(_) = request.output_path() else {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedOperation,
                    "decode frame directories are not supported as a final job artifact",
                ));
            };
            let provider = providers.media_ops.as_ref().ok_or_else(|| {
                CoreError::new(
                    ErrorCode::UnsupportedCapability,
                    "media.ops provider is not configured",
                )
                .with_stage("job.media_ops")
            })?;
            let mut execution_request = request.clone();
            let output_path = stage_dir.join("media-op.mp4");
            if !execution_request.set_output_path(output_path.to_string_lossy().into_owned()) {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedOperation,
                    "decode frame directories are not supported as a final job artifact",
                )
                .with_stage("job.media_ops"));
            }
            let result = provider.execute(&execution_request, cancel)?;
            let result_path = match &result {
                MediaOpResult::Decode { .. } => {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedOperation,
                        "decode frame directories are not supported as a final job artifact",
                    )
                    .with_stage("job.media_ops"))
                }
                MediaOpResult::Cut { result } => &result.output_path,
                MediaOpResult::Concat { result } => &result.output_path,
                MediaOpResult::Transition { result } => &result.output_path,
                MediaOpResult::Overlay { result } => &result.output_path,
                MediaOpResult::Subtitle { result } => &result.output_path,
                MediaOpResult::ProbeEncoders { .. } => {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedOperation,
                        "encoder capability probes are not a final job artifact",
                    )
                    .with_stage("job.media_ops"))
                }
            };
            let result_path = Path::new(result_path);
            if !result_path.is_file() {
                return Err(
                    CoreError::validation("media op did not produce a ready output file")
                        .with_stage("job.media_ops"),
                );
            }
            let canonical_stage = fs::canonicalize(stage_dir).map_err(io_error)?;
            let canonical_output = fs::canonicalize(result_path).map_err(io_error)?;
            if !canonical_output.starts_with(&canonical_stage) {
                return Err(CoreError::validation(
                    "media op output escaped the attempt staging directory",
                )
                .with_stage("job.media_ops"));
            }
            let committed = blobs.put_file(&canonical_output)?;
            let artifact_id =
                artifact_id_for(&claim.job_id, &claim.node_id, claim.attempt_no, "media-op")?;
            let artifact = Artifact {
                artifact_id,
                content_hash: committed.content_hash,
                media_type: node.output_contract.media_type.clone(),
                byte_len: committed.byte_len,
                kind: node.output_contract.artifact_kind,
                created_at_ms: clock.now_ms(),
            };
            Ok(NodeExecution::Final { artifact })
        }
        NodeParameters::MediaProbe { request } => {
            if !is_final {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedOperation,
                    "a probe node must be final",
                ));
            }
            let result = providers
                .media_probe
                .probe_with_limits(request, cancel, limits, &context)?;
            let report_path = stage_dir.join("probe.json");
            let bytes = serde_json::to_vec_pretty(&result).map_err(|error| {
                CoreError::new(
                    ErrorCode::Internal,
                    format!("could not serialize media probe result: {error}"),
                )
            })?;
            fs::write(&report_path, &bytes).map_err(io_error)?;
            let committed = blobs.put_file(&report_path)?;
            let artifact_id =
                artifact_id_for(&claim.job_id, &claim.node_id, claim.attempt_no, "probe")?;
            let artifact = Artifact {
                artifact_id,
                content_hash: committed.content_hash,
                media_type: node.output_contract.media_type.clone(),
                byte_len: committed.byte_len,
                kind: node.output_contract.artifact_kind,
                created_at_ms: clock.now_ms(),
            };
            Ok(NodeExecution::Final { artifact })
        }
        NodeParameters::SourceFetch { request } => {
            if !is_final {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedOperation,
                    "a source.fetch import node must be final",
                ));
            }
            if request.destination_dir != SOURCE_FETCH_STAGING_LABEL {
                return Err(CoreError::validation(
                    "source.fetch plan must use the controlled staging label",
                )
                .with_stage("job.source_fetch"));
            }
            let provider = providers.source_fetch.as_ref().ok_or_else(|| {
                CoreError::new(
                    ErrorCode::UnsupportedCapability,
                    "source.fetch provider is not configured",
                )
                .with_stage("job.source_fetch")
            })?;
            let mut execution_request = request.clone();
            execution_request.destination_dir = stage_dir.to_string_lossy().into_owned();
            let fetched = provider.fetch(&execution_request, cancel)?;
            let output_path = Path::new(&fetched.output_path);
            if !output_path.is_file() {
                return Err(CoreError::validation(
                    "source.fetch did not produce a ready staging file",
                )
                .with_stage("job.source_fetch"));
            }
            let canonical_stage = fs::canonicalize(stage_dir).map_err(io_error)?;
            let canonical_output = fs::canonicalize(output_path).map_err(io_error)?;
            if !canonical_output.starts_with(&canonical_stage) {
                return Err(CoreError::validation(
                    "source.fetch output escaped the attempt staging directory",
                )
                .with_stage("job.source_fetch"));
            }
            let committed = blobs.put_file(&canonical_output)?;
            if committed.content_hash != fetched.content_hash
                || committed.byte_len != fetched.byte_len
            {
                return Err(CoreError::new(
                    ErrorCode::WorkerFailed,
                    "source.fetch result hash or byte length does not match the committed blob",
                )
                .with_stage("job.source_fetch"));
            }
            let now_ms = clock.now_ms();
            let rights = RightsRecord {
                status: RightsStatus::Declared,
                attribution: None,
                note: Some(
                    "access/use confirmed for direct-link import; commercial/distribution rights not declared"
                        .to_owned(),
                ),
                access_right: RightsStatus::Declared,
                use_right: RightsStatus::Declared,
                source_url: Some(fetched.requested_url.clone()),
                acquired_at_ms: request.acquired_at_ms,
                declarant: Some(request.declarant.clone()),
                commercial_right: RightsStatus::Unknown,
                distribution_right: RightsStatus::Unknown,
                attribution_right: RightsStatus::Unknown,
            };
            let asset = Asset {
                asset_id: asset_id_for(&claim.job_id, &claim.node_id, claim.attempt_no, "source")?,
                content_hash: fetched.content_hash.clone(),
                media_type: fetched.media_type.clone(),
                byte_len: fetched.byte_len,
                original_name: None,
                rights: rights.clone(),
                created_at_ms: now_ms,
                kind: AssetKind::SourceAsset,
            };
            let report = ImportReport {
                import_id: import_session_id_for(&claim.job_id, &claim.node_id, claim.attempt_no)?,
                job_id: claim.job_id.clone(),
                plan_id: task.plan_id.clone(),
                purpose: request.purpose,
                requested_url: fetched.requested_url.clone(),
                final_url: fetched.final_url,
                redirect_count: fetched.redirect_count,
                asset_id: asset.asset_id.clone(),
                content_hash: fetched.content_hash,
                media_type: fetched.media_type,
                byte_len: fetched.byte_len,
                rights,
                warnings: Vec::new(),
                created_at_ms: now_ms,
                source_kind: ImportSourceKind::DirectUrl,
                source_name: fetched.requested_url,
                format_report: None,
                dataset_report: None,
            };
            report.validate()?;
            let representation = Representation {
                representation_id: format!("{}-original", asset.asset_id.as_str()),
                asset_id: asset.asset_id.clone(),
                artifact_id: None,
                content_hash: asset.content_hash.clone(),
                purpose: "original".to_owned(),
                media_type: asset.media_type.clone(),
                created_at_ms: now_ms,
                representation_kind: RepresentationKind::Original,
            };
            Ok(NodeExecution::FinalImport(ImportCommit {
                asset,
                report: Box::new(report),
                representations: vec![representation],
                artifacts: Vec::new(),
            }))
        }
        NodeParameters::LocalImport { request } => {
            if !is_final {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedOperation,
                    "a local import node must be final",
                ));
            }
            if request.destination_dir != LOCAL_IMPORT_STAGING_LABEL {
                return Err(CoreError::validation(
                    "local import plan must use the controlled staging label",
                )
                .with_stage("job.local_import"));
            }
            let provider = providers.local_import.as_ref().ok_or_else(|| {
                CoreError::new(
                    ErrorCode::UnsupportedCapability,
                    "local import provider is not configured",
                )
                .with_stage("job.local_import")
            })?;
            let mut execution_request = request.clone();
            execution_request.destination_dir = stage_dir.to_string_lossy().into_owned();
            let imported = provider.import_local(&execution_request, cancel)?;
            if imported.asset_kind != AssetKind::DatasetAsset
                && (imported.content_hash != request.source.content_hash
                    || imported.byte_len != request.source.byte_len)
            {
                return Err(CoreError::new(
                    ErrorCode::WorkerFailed,
                    "local import result does not match the planned source fingerprint",
                )
                .with_stage("job.local_import"));
            }
            let canonical_stage = fs::canonicalize(stage_dir).map_err(io_error)?;
            let original_path = checked_stage_path(&canonical_stage, &imported.output_path)?;
            let committed = blobs.put_file(&original_path)?;
            if committed.content_hash != imported.content_hash
                || committed.byte_len != imported.byte_len
            {
                return Err(CoreError::new(
                    ErrorCode::WorkerFailed,
                    "local import original hash or byte length does not match the committed blob",
                )
                .with_stage("job.local_import"));
            }
            let now_ms = clock.now_ms();
            let file_name = Path::new(&request.source.path)
                .file_name()
                .and_then(|name| name.to_str())
                .filter(|name| !name.trim().is_empty())
                .unwrap_or("local-file")
                .to_owned();
            let rights = RightsRecord {
                status: RightsStatus::Declared,
                attribution: None,
                note: Some(
                    "access/use confirmed for local import; commercial/distribution rights not declared"
                        .to_owned(),
                ),
                access_right: RightsStatus::Declared,
                use_right: RightsStatus::Declared,
                source_url: None,
                acquired_at_ms: request.acquired_at_ms,
                declarant: Some(request.declarant.clone()),
                commercial_right: RightsStatus::Unknown,
                distribution_right: RightsStatus::Unknown,
                attribution_right: RightsStatus::Unknown,
            };
            let asset = Asset {
                asset_id: asset_id_for(&claim.job_id, &claim.node_id, claim.attempt_no, "source")?,
                content_hash: imported.content_hash.clone(),
                media_type: imported.media_type.clone(),
                byte_len: imported.byte_len,
                original_name: Some(if imported.asset_kind == AssetKind::DatasetAsset {
                    format!("{file_name}.snapshot.json")
                } else {
                    file_name.clone()
                }),
                rights: rights.clone(),
                created_at_ms: now_ms,
                kind: imported.asset_kind,
            };
            let mut representations = vec![Representation {
                representation_id: format!("{}-original", asset.asset_id.as_str()),
                asset_id: asset.asset_id.clone(),
                artifact_id: None,
                content_hash: asset.content_hash.clone(),
                purpose: "original".to_owned(),
                media_type: asset.media_type.clone(),
                created_at_ms: now_ms,
                representation_kind: RepresentationKind::Original,
            }];
            let mut artifacts = Vec::new();
            for (index, derivative) in imported.derivatives.iter().enumerate() {
                let derivative_path =
                    checked_stage_path(&canonical_stage, &derivative.output_path)?;
                let committed_preview = blobs.put_file(&derivative_path)?;
                if committed_preview.content_hash != derivative.content_hash
                    || committed_preview.byte_len != derivative.byte_len
                {
                    return Err(CoreError::new(
                        ErrorCode::WorkerFailed,
                        "local import preview hash or byte length does not match its committed blob",
                    )
                    .with_stage("job.local_import"));
                }
                let (artifact_kind, label) = match derivative.representation_kind {
                    RepresentationKind::Proxy => (ArtifactKind::Proxy, "proxy"),
                    RepresentationKind::Thumbnail => (ArtifactKind::Thumbnail, "thumbnail"),
                    _ => (ArtifactKind::Other, "representation"),
                };
                let artifact = Artifact {
                    artifact_id: artifact_id_for(
                        &claim.job_id,
                        &claim.node_id,
                        claim.attempt_no,
                        &format!("{label}-{index}"),
                    )?,
                    content_hash: derivative.content_hash.clone(),
                    media_type: derivative.media_type.clone(),
                    byte_len: derivative.byte_len,
                    kind: artifact_kind,
                    created_at_ms: now_ms,
                };
                representations.push(Representation {
                    representation_id: format!("{}-{}-{}", asset.asset_id.as_str(), label, index),
                    asset_id: asset.asset_id.clone(),
                    artifact_id: Some(artifact.artifact_id.clone()),
                    content_hash: derivative.content_hash.clone(),
                    purpose: label.to_owned(),
                    media_type: derivative.media_type.clone(),
                    created_at_ms: now_ms,
                    representation_kind: derivative.representation_kind,
                });
                artifacts.push(artifact);
            }
            let report = ImportReport {
                import_id: import_session_id_for(&claim.job_id, &claim.node_id, claim.attempt_no)?,
                job_id: claim.job_id.clone(),
                plan_id: task.plan_id.clone(),
                purpose: request.purpose,
                requested_url: String::new(),
                final_url: String::new(),
                redirect_count: 0,
                asset_id: asset.asset_id.clone(),
                content_hash: imported.content_hash,
                media_type: imported.media_type,
                byte_len: imported.byte_len,
                rights,
                warnings: imported.format_report.warnings.clone(),
                created_at_ms: now_ms,
                source_kind: ImportSourceKind::LocalFile,
                source_name: file_name,
                format_report: Some(imported.format_report),
                dataset_report: imported.dataset_report,
            };
            report.validate()?;
            Ok(NodeExecution::FinalImport(ImportCommit {
                asset,
                report: Box::new(report),
                representations,
                artifacts,
            }))
        }
    }
}

fn checked_stage_path(stage_root: &Path, path: &str) -> CoreResult<PathBuf> {
    let path = Path::new(path);
    if !path.is_file() {
        return Err(
            CoreError::validation("local import provider did not produce a staged file")
                .with_stage("job.local_import"),
        );
    }
    let canonical = fs::canonicalize(path).map_err(io_error)?;
    if !canonical.starts_with(stage_root) {
        return Err(CoreError::validation(
            "local import output escaped the attempt staging directory",
        )
        .with_stage("job.local_import"));
    }
    Ok(canonical)
}

fn begin_import_session_if_needed(
    uow: &mut dyn UnitOfWork,
    plan: &PlanEnvelope,
    node: &GraphNode,
    claim: &ClaimedAttempt,
    now_ms: i64,
) -> CoreResult<()> {
    let (source_kind, source_name, purpose) = match &node.parameters {
        NodeParameters::SourceFetch { request } => (
            ImportSourceKind::DirectUrl,
            source_fetch_origin(&request.url)?,
            request.purpose,
        ),
        NodeParameters::LocalImport { request } => (
            ImportSourceKind::LocalFile,
            local_source_name(&request.source.path),
            request.purpose,
        ),
        _ => return Ok(()),
    };
    let import_id = import_session_id_for(&claim.job_id, &claim.node_id, claim.attempt_no)?;
    within_transaction(uow, |repositories| {
        if repositories
            .content()
            .get_import_session(&import_id)?
            .is_some()
        {
            return Ok(());
        }
        repositories
            .content()
            .insert_import_session(&ImportSession {
                import_id,
                job_id: claim.job_id.clone(),
                plan_id: plan.plan_id.clone(),
                source_kind,
                source_name,
                purpose,
                state: ImportSessionState::Running,
                asset_id: None,
                content_hash: None,
                media_type: None,
                byte_len: None,
                error: None,
                created_at_ms: now_ms,
                closed_at_ms: None,
            })
    })
}

fn upsert_import_session_ready(
    repositories: &mut dyn Repositories,
    report: &ImportReport,
    now_ms: i64,
) -> CoreResult<()> {
    let existing = repositories
        .content()
        .get_import_session(&report.import_id)?;
    let session = ImportSession {
        import_id: report.import_id.clone(),
        job_id: report.job_id.clone(),
        plan_id: report.plan_id.clone(),
        source_kind: report.source_kind,
        source_name: if report.source_name.trim().is_empty() {
            report.requested_url.clone()
        } else {
            report.source_name.clone()
        },
        purpose: report.purpose,
        state: ImportSessionState::Ready,
        asset_id: Some(report.asset_id.clone()),
        content_hash: Some(report.content_hash.clone()),
        media_type: Some(report.media_type.clone()),
        byte_len: Some(report.byte_len),
        error: None,
        created_at_ms: existing
            .as_ref()
            .map(|session| session.created_at_ms)
            .unwrap_or(report.created_at_ms),
        closed_at_ms: Some(now_ms),
    };
    if existing.is_some() {
        repositories.content().update_import_session(&session)
    } else {
        repositories.content().insert_import_session(&session)
    }
}

fn mark_import_session_terminal_if_exists(
    repositories: &mut dyn Repositories,
    claim: &ClaimedAttempt,
    state: ImportSessionState,
    error: String,
    now_ms: i64,
) -> CoreResult<()> {
    let import_id = import_session_id_for(&claim.job_id, &claim.node_id, claim.attempt_no)?;
    let Some(mut session) = repositories.content().get_import_session(&import_id)? else {
        return Ok(());
    };
    if session.state != ImportSessionState::Running {
        return Ok(());
    }
    session.state = state;
    session.error = Some(error);
    session.closed_at_ms = Some(now_ms);
    repositories.content().update_import_session(&session)
}

fn local_source_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or("local-file")
        .to_owned()
}

fn claim_attempt(
    uow: &mut dyn UnitOfWork,
    job_id: &JobId,
    node_id: &NodeId,
    now_ms: i64,
    lease_duration_ms: i64,
) -> CoreResult<ClaimedAttempt> {
    if lease_duration_ms <= 0 {
        return Err(CoreError::validation("lease duration must be positive"));
    }
    within_transaction(uow, |repositories| {
        let mut job = repositories
            .jobs()
            .get_job(job_id)?
            .ok_or_else(|| CoreError::not_found(format!("job {job_id} not found")))?;
        if job.state.is_terminal() {
            return Err(CoreError::new(
                ErrorCode::JobTerminal,
                "cannot claim an attempt for a terminal job",
            ));
        }
        if job.cancel_requested {
            return Err(CoreError::new(
                ErrorCode::Cancelled,
                "job cancellation was requested",
            ));
        }
        if job.state == JobState::Queued {
            let expected = job.aggregate_version;
            job.transition(JobState::Running)?;
            job.updated_at_ms = now_ms;
            if !repositories.jobs().update_job_cas(&job, expected)? {
                return Err(CoreError::new(
                    ErrorCode::LeaseFenced,
                    "job version changed while claiming its first attempt",
                ));
            }
        } else if job.state != JobState::Running {
            return Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                format!("job cannot claim attempts in state {:?}", job.state),
            ));
        }
        let latest_attempt = repositories.jobs().latest_attempt(job_id, node_id)?;
        let attempt_no = latest_attempt
            .as_ref()
            .map(|attempt| attempt.attempt_no.saturating_add(1))
            .unwrap_or(1);
        let latest_lease = repositories.jobs().latest_lease(job_id, node_id)?;
        let previous_epoch = latest_lease
            .as_ref()
            .map(|lease| lease.lease_epoch)
            .unwrap_or(0)
            .max(
                latest_attempt
                    .as_ref()
                    .map(|attempt| attempt.lease_epoch)
                    .unwrap_or(0),
            );
        let lease_epoch = previous_epoch
            .checked_add(1)
            .ok_or_else(|| CoreError::new(ErrorCode::LeaseFenced, "lease epoch overflow"))?;
        let lease_id = lease_id_for(job_id, node_id, attempt_no, lease_epoch)?;
        let expires_at_ms = now_ms
            .checked_add(lease_duration_ms)
            .ok_or_else(|| CoreError::validation("lease expiry overflow"))?;
        let attempt = JobNodeAttempt {
            job_id: job_id.clone(),
            plan_node_id: node_id.clone(),
            attempt_no,
            state: AttemptState::Running,
            lease_epoch,
            lease_ref: Some(lease_id.clone()),
            checkpoint_ref: None,
            result_refs: Vec::new(),
            error: None,
            started_at_ms: Some(now_ms),
            ended_at_ms: None,
        };
        attempt.validate()?;
        repositories.jobs().insert_attempt(&attempt)?;
        repositories.jobs().insert_lease(&Lease {
            lease_id: lease_id.clone(),
            job_id: job_id.clone(),
            plan_node_id: node_id.clone(),
            attempt_no,
            lease_epoch,
            expires_at_ms,
        })?;
        Ok(ClaimedAttempt {
            job_id: job_id.clone(),
            node_id: node_id.clone(),
            attempt_no,
            lease_epoch,
            lease_id,
        })
    })
}

fn complete_attempt(
    uow: &mut dyn UnitOfWork,
    claim: &ClaimedAttempt,
    now_ms: i64,
) -> CoreResult<()> {
    within_transaction(uow, |repositories| {
        let mut job = verify_claim(repositories, claim, now_ms)?;
        if job.cancel_requested {
            return Err(CoreError::new(
                ErrorCode::Cancelled,
                "job cancellation was requested before committing node progress",
            ));
        }
        let mut attempt = repositories
            .jobs()
            .get_attempt(&claim.job_id, &claim.node_id, claim.attempt_no)?
            .ok_or_else(|| CoreError::new(ErrorCode::LeaseFenced, "claimed attempt disappeared"))?;
        if attempt.state != AttemptState::Running {
            return Err(CoreError::new(
                ErrorCode::LeaseFenced,
                "attempt is no longer running",
            ));
        }
        if attempt.lease_epoch != claim.lease_epoch {
            return Err(CoreError::new(
                ErrorCode::LeaseFenced,
                "attempt epoch does not match the claimed lease",
            ));
        }
        attempt.state = AttemptState::Succeeded;
        attempt.ended_at_ms = Some(now_ms);
        attempt.validate()?;
        repositories.jobs().update_attempt(&attempt)?;
        let expected_version = job.aggregate_version;
        job.progress.completed_nodes = job.progress.completed_nodes.saturating_add(1);
        job.updated_at_ms = now_ms;
        job.aggregate_version = expected_version.saturating_add(1);
        if !repositories.jobs().update_job_cas(&job, expected_version)? {
            return Err(CoreError::new(
                ErrorCode::LeaseFenced,
                "job version changed while committing node result",
            ));
        }
        Ok(())
    })
}

fn finalize_attempt(
    uow: &mut dyn UnitOfWork,
    claim: &ClaimedAttempt,
    finalization: NodeFinalization,
    remote_operation: Option<&RemoteOperation>,
    now_ms: i64,
) -> CoreResult<()> {
    within_transaction(uow, |repositories| {
        let mut job = verify_claim(repositories, claim, now_ms)?;
        if job.cancel_requested {
            return Err(CoreError::new(
                ErrorCode::Cancelled,
                "job cancellation was requested before committing node result",
            ));
        }
        let mut attempt = repositories
            .jobs()
            .get_attempt(&claim.job_id, &claim.node_id, claim.attempt_no)?
            .ok_or_else(|| CoreError::new(ErrorCode::LeaseFenced, "claimed attempt disappeared"))?;
        if attempt.state != AttemptState::Running {
            return Err(CoreError::new(
                ErrorCode::LeaseFenced,
                "attempt is no longer running",
            ));
        }
        if attempt.lease_epoch != claim.lease_epoch {
            return Err(CoreError::new(
                ErrorCode::LeaseFenced,
                "attempt epoch does not match the claimed lease",
            ));
        }
        match finalization {
            NodeFinalization::Artifact(artifact) => {
                repositories.content().insert_artifact(&artifact)?;
                attempt.result_refs.push(ArtifactRef::new(
                    artifact.artifact_id.clone(),
                    artifact.content_hash.clone(),
                ));
            }
            NodeFinalization::Import(commit) => {
                repositories.content().insert_asset(&commit.asset)?;
                for artifact in &commit.artifacts {
                    repositories.content().insert_artifact(artifact)?;
                    attempt.result_refs.push(ArtifactRef::new(
                        artifact.artifact_id.clone(),
                        artifact.content_hash.clone(),
                    ));
                }
                for representation in &commit.representations {
                    repositories
                        .content()
                        .insert_representation(representation)?;
                }
                repositories
                    .content()
                    .insert_import_report(&commit.report)?;
                upsert_import_session_ready(repositories, &commit.report, now_ms)?;
            }
        }
        if let Some(operation) = remote_operation {
            let updated = update_remote_operation_in_repositories(
                repositories,
                operation,
                RemoteOperationState::Succeeded,
                None,
                now_ms,
            )?;
            transition_budget_in_repositories(
                repositories,
                &updated.budget_entry_id,
                BudgetState::Committed,
            )?;
        }
        attempt.state = AttemptState::Succeeded;
        attempt.ended_at_ms = Some(now_ms);
        attempt.validate()?;
        repositories.jobs().update_attempt(&attempt)?;
        let expected_progress_version = job.aggregate_version;
        job.progress.completed_nodes = job.progress.completed_nodes.saturating_add(1);
        job.updated_at_ms = now_ms;
        job.aggregate_version = expected_progress_version.saturating_add(1);
        if !repositories
            .jobs()
            .update_job_cas(&job, expected_progress_version)?
        {
            return Err(CoreError::new(
                ErrorCode::LeaseFenced,
                "job version changed while recording progress",
            ));
        }
        let expected_verifying_version = job.aggregate_version;
        job.transition(JobState::Verifying)?;
        job.updated_at_ms = now_ms;
        if !repositories
            .jobs()
            .update_job_cas(&job, expected_verifying_version)?
        {
            return Err(CoreError::new(
                ErrorCode::LeaseFenced,
                "job version changed while entering verifying",
            ));
        }
        let expected_success_version = job.aggregate_version;
        job.transition(JobState::Succeeded)?;
        job.terminal_reason = Some("completed".to_owned());
        job.updated_at_ms = now_ms;
        if !repositories
            .jobs()
            .update_job_cas(&job, expected_success_version)?
        {
            return Err(CoreError::new(
                ErrorCode::LeaseFenced,
                "job version changed while committing success",
            ));
        }
        Ok(())
    })
}

fn fail_attempt(
    uow: &mut dyn UnitOfWork,
    claim: &ClaimedAttempt,
    error: &CoreError,
    remote_operation: Option<&RemoteOperation>,
    now_ms: i64,
) -> CoreResult<()> {
    within_transaction(uow, |repositories| {
        let mut job = verify_claim(repositories, claim, now_ms)?;
        if job.cancel_requested {
            return Err(CoreError::new(
                ErrorCode::Cancelled,
                "job cancellation was requested before failing the attempt",
            ));
        }
        let mut attempt = repositories
            .jobs()
            .get_attempt(&claim.job_id, &claim.node_id, claim.attempt_no)?
            .ok_or_else(|| CoreError::new(ErrorCode::LeaseFenced, "claimed attempt disappeared"))?;
        if attempt.state != AttemptState::Running {
            return Err(CoreError::new(
                ErrorCode::LeaseFenced,
                "attempt is no longer running",
            ));
        }
        if attempt.lease_epoch != claim.lease_epoch {
            return Err(CoreError::new(
                ErrorCode::LeaseFenced,
                "attempt epoch does not match the claimed lease",
            ));
        }
        if let Some(operation) = remote_operation {
            let updated = update_remote_operation_in_repositories(
                repositories,
                operation,
                RemoteOperationState::Failed,
                Some(error),
                now_ms,
            )?;
            transition_budget_in_repositories(
                repositories,
                &updated.budget_entry_id,
                BudgetState::Released,
            )?;
        }
        attempt.state = AttemptState::Failed;
        attempt.ended_at_ms = Some(now_ms);
        attempt.error = Some(error.clone());
        attempt.validate()?;
        repositories.jobs().update_attempt(&attempt)?;
        let expected_version = job.aggregate_version;
        if job.state == JobState::Running {
            job.transition(JobState::Failed)?;
        } else {
            return Err(CoreError::new(
                ErrorCode::JobTerminal,
                "job state does not allow a failed attempt",
            ));
        }
        job.terminal_reason = Some(error.message.clone());
        job.updated_at_ms = now_ms;
        if !repositories.jobs().update_job_cas(&job, expected_version)? {
            return Err(CoreError::new(
                ErrorCode::LeaseFenced,
                "job version changed while failing the attempt",
            ));
        }
        mark_import_session_terminal_if_exists(
            repositories,
            claim,
            ImportSessionState::Failed,
            error.message.clone(),
            now_ms,
        )?;
        Ok(())
    })
}

fn mark_remote_unknown(
    uow: &mut dyn UnitOfWork,
    claim: &ClaimedAttempt,
    operation: &RemoteOperation,
    error: &CoreError,
    now_ms: i64,
) -> CoreResult<Job> {
    within_transaction(uow, |repositories| {
        let mut job = verify_claim(repositories, claim, now_ms)?;
        if job.cancel_requested {
            return Err(CoreError::new(
                ErrorCode::Cancelled,
                "job cancellation was requested before recording unknown remote state",
            ));
        }
        let mut attempt = repositories
            .jobs()
            .get_attempt(&claim.job_id, &claim.node_id, claim.attempt_no)?
            .ok_or_else(|| CoreError::new(ErrorCode::LeaseFenced, "claimed attempt disappeared"))?;
        if attempt.state != AttemptState::Running {
            return Err(CoreError::new(
                ErrorCode::LeaseFenced,
                "attempt is no longer running",
            ));
        }
        if attempt.lease_epoch != claim.lease_epoch {
            return Err(CoreError::new(
                ErrorCode::LeaseFenced,
                "attempt epoch does not match the claimed lease",
            ));
        }
        attempt.state = AttemptState::Failed;
        attempt.ended_at_ms = Some(now_ms);
        attempt.error = Some(error.clone());
        attempt.validate()?;
        repositories.jobs().update_attempt(&attempt)?;
        let updated = update_remote_operation_in_repositories(
            repositories,
            operation,
            RemoteOperationState::Unknown,
            Some(error),
            now_ms,
        )?;
        transition_budget_in_repositories(
            repositories,
            &updated.budget_entry_id,
            BudgetState::Unknown,
        )?;
        let expected_version = job.aggregate_version;
        job.transition(JobState::Reconciling)?;
        job.updated_at_ms = now_ms;
        if !repositories.jobs().update_job_cas(&job, expected_version)? {
            return Err(CoreError::new(
                ErrorCode::LeaseFenced,
                "job version changed while entering reconciling",
            ));
        }
        mark_import_session_terminal_if_exists(
            repositories,
            claim,
            ImportSessionState::Failed,
            error.message.clone(),
            now_ms,
        )?;
        Ok(job)
    })
}

fn verify_claim(
    repositories: &mut dyn autov_contracts::ports::Repositories,
    claim: &ClaimedAttempt,
    now_ms: i64,
) -> CoreResult<Job> {
    let job = repositories
        .jobs()
        .get_job(&claim.job_id)?
        .ok_or_else(|| CoreError::not_found(format!("job {} not found", claim.job_id)))?;
    if job.state.is_terminal() {
        return Err(CoreError::new(
            ErrorCode::JobTerminal,
            "job is already terminal",
        ));
    }
    let latest_lease = repositories
        .jobs()
        .latest_lease(&claim.job_id, &claim.node_id)?
        .ok_or_else(|| CoreError::new(ErrorCode::LeaseFenced, "no lease exists"))?;
    if latest_lease.lease_id != claim.lease_id
        || latest_lease.lease_epoch != claim.lease_epoch
        || latest_lease.attempt_no != claim.attempt_no
    {
        return Err(CoreError::new(
            ErrorCode::LeaseFenced,
            "attempt result was fenced by a newer lease epoch",
        ));
    }
    if latest_lease.expires_at_ms < now_ms {
        return Err(CoreError::new(
            ErrorCode::LeaseExpired,
            "attempt lease has expired",
        ));
    }
    Ok(job)
}

fn finish_cancelled(
    uow: &mut dyn UnitOfWork,
    job_id: &JobId,
    claim: Option<&ClaimedAttempt>,
    now_ms: i64,
) -> CoreResult<Job> {
    within_transaction(uow, |repositories| {
        finish_cancelled_in(repositories, job_id, claim, now_ms)
    })
}

fn finish_cancelled_in(
    repositories: &mut dyn Repositories,
    job_id: &JobId,
    claim: Option<&ClaimedAttempt>,
    now_ms: i64,
) -> CoreResult<Job> {
    let mut job = repositories
        .jobs()
        .get_job(job_id)?
        .ok_or_else(|| CoreError::not_found(format!("job {job_id} not found")))?;
    if job.state.is_terminal() {
        return Ok(job);
    }
    job.cancel_requested = true;
    if let Some(claim) = claim {
        if let Some(mut attempt) =
            repositories
                .jobs()
                .get_attempt(&claim.job_id, &claim.node_id, claim.attempt_no)?
        {
            if matches!(attempt.state, AttemptState::Claimed | AttemptState::Running)
                && attempt.lease_epoch == claim.lease_epoch
            {
                attempt.state = AttemptState::Cancelled;
                attempt.ended_at_ms = Some(now_ms);
                attempt.error = Some(CoreError::new(
                    ErrorCode::Cancelled,
                    "job cancellation completed before node commit",
                ));
                attempt.validate()?;
                repositories.jobs().update_attempt(&attempt)?;
            }
        }
    }
    if matches!(job.state, JobState::Running | JobState::Verifying) {
        let expected = job.aggregate_version;
        job.transition(JobState::Cancelling)?;
        job.updated_at_ms = now_ms;
        if !repositories.jobs().update_job_cas(&job, expected)? {
            return Err(CoreError::new(
                ErrorCode::LeaseFenced,
                "job version changed while entering cancelling",
            ));
        }
    }
    let expected = job.aggregate_version;
    if !matches!(
        job.state,
        JobState::Queued
            | JobState::Cancelling
            | JobState::InputRequired
            | JobState::Reconciling
            | JobState::RetryWait
    ) {
        return Err(CoreError::new(
            ErrorCode::JobTerminal,
            format!("job cannot be cancelled from state {:?}", job.state),
        ));
    }
    job.transition(JobState::Cancelled)?;
    job.terminal_reason = Some("cancelled".to_owned());
    job.updated_at_ms = now_ms;
    if !repositories.jobs().update_job_cas(&job, expected)? {
        return Err(CoreError::new(
            ErrorCode::LeaseFenced,
            "job version changed while finalizing cancellation",
        ));
    }
    if let Some(claim) = claim {
        mark_import_session_terminal_if_exists(
            repositories,
            claim,
            ImportSessionState::Cancelled,
            "job cancelled".to_owned(),
            now_ms,
        )?;
    }
    Ok(job)
}

/// Recovers jobs whose active attempt lease expired (for example after a host
/// crash). The plan is never changed: an expired running attempt is fenced as
/// failed, completed progress is reset and the job is requeued for a fresh
/// execution from the same immutable Plan. Cancellation always wins and is
/// finalized to a single terminal `Cancelled` state.
pub fn recover_expired_leases(
    uow: &mut dyn UnitOfWork,
    now_ms: i64,
) -> CoreResult<LeaseRecoveryReport> {
    within_transaction(uow, |repositories| {
        let leases = repositories.jobs().list_expired_active_leases(now_ms)?;
        let mut report = LeaseRecoveryReport {
            expired_leases: leases.len(),
            ..Default::default()
        };
        for lease in leases {
            let Some(mut job) = repositories.jobs().get_job(&lease.job_id)? else {
                continue;
            };
            if job.state.is_terminal() {
                continue;
            }
            let Some(mut attempt) = repositories.jobs().get_attempt(
                &lease.job_id,
                &lease.plan_node_id,
                lease.attempt_no,
            )?
            else {
                continue;
            };
            if attempt.state != AttemptState::Running || attempt.lease_epoch != lease.lease_epoch {
                continue;
            }
            let claim = ClaimedAttempt {
                job_id: lease.job_id.clone(),
                node_id: lease.plan_node_id.clone(),
                attempt_no: lease.attempt_no,
                lease_epoch: lease.lease_epoch,
                lease_id: lease.lease_id.clone(),
            };
            if job.cancel_requested || job.state == JobState::Cancelling {
                finish_cancelled_in(repositories, &lease.job_id, Some(&claim), now_ms)?;
                if !report.cancelled_job_ids.contains(&lease.job_id) {
                    report.cancelled_job_ids.push(lease.job_id);
                }
                continue;
            }
            if job.state != JobState::Running {
                continue;
            }
            let pending_remote = repositories
                .jobs()
                .list_remote_operations_for_job(&lease.job_id)?
                .into_iter()
                .find(|operation| {
                    operation.plan_node_id == lease.plan_node_id
                        && operation.attempt_no == lease.attempt_no
                        && matches!(
                            operation.state,
                            RemoteOperationState::Submitted | RemoteOperationState::Unknown
                        )
                });
            attempt.state = AttemptState::Failed;
            attempt.ended_at_ms = Some(now_ms);
            attempt.error = Some(CoreError::new(
                ErrorCode::LeaseExpired,
                "worker lease expired before the node completed",
            ));
            attempt.validate()?;
            repositories.jobs().update_attempt(&attempt)?;
            if let Some(operation) = pending_remote {
                let remote_error = CoreError::new(
                    ErrorCode::LeaseExpired,
                    "worker lease expired while a remote operation was pending",
                );
                let updated = update_remote_operation_in_repositories(
                    repositories,
                    &operation,
                    RemoteOperationState::Unknown,
                    Some(&remote_error),
                    now_ms,
                )?;
                transition_budget_in_repositories(
                    repositories,
                    &updated.budget_entry_id,
                    BudgetState::Unknown,
                )?;
                let expected = job.aggregate_version;
                job.transition(JobState::Reconciling)?;
                job.updated_at_ms = now_ms;
                if !repositories.jobs().update_job_cas(&job, expected)? {
                    return Err(CoreError::new(
                        ErrorCode::LeaseFenced,
                        "job version changed while entering remote reconciliation",
                    ));
                }
                mark_import_session_terminal_if_exists(
                    repositories,
                    &claim,
                    ImportSessionState::Failed,
                    remote_error.message.clone(),
                    now_ms,
                )?;
                if !report.reconciling_job_ids.contains(&lease.job_id) {
                    report.reconciling_job_ids.push(lease.job_id);
                }
                continue;
            }

            // The runner is serial today; restarting from zero completed nodes
            // re-runs the same immutable graph and avoids relying on partial
            // in-memory render state or stale staging directories.
            let expected = job.aggregate_version;
            job.progress.completed_nodes = 0;
            job.progress.phase = None;
            job.transition(JobState::RetryWait)?;
            job.updated_at_ms = now_ms;
            if !repositories.jobs().update_job_cas(&job, expected)? {
                return Err(CoreError::new(
                    ErrorCode::LeaseFenced,
                    "job version changed while recovering an expired lease",
                ));
            }
            let expected = job.aggregate_version;
            job.transition(JobState::Queued)?;
            job.updated_at_ms = now_ms;
            if !repositories.jobs().update_job_cas(&job, expected)? {
                return Err(CoreError::new(
                    ErrorCode::LeaseFenced,
                    "job version changed while requeueing a recovered job",
                ));
            }
            if !report.requeued_job_ids.contains(&lease.job_id) {
                report.requeued_job_ids.push(lease.job_id);
            }
        }
        Ok(report)
    })
}

/// Resolves one unknown remote operation after the caller has confirmed the
/// remote outcome. `Retry` requires confirmation that the call was not
/// executed; `Fail` closes the job. The budget entry is never released on an
/// unknown operation until all unknown operations for the job are resolved.
pub fn reconcile_remote_operation(
    uow: &mut dyn UnitOfWork,
    operation_id: &str,
    resolution: RemoteOperationResolution,
    now_ms: i64,
) -> CoreResult<RemoteOperation> {
    within_transaction(uow, |repositories| {
        let operation = repositories
            .jobs()
            .get_remote_operation(operation_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("remote operation {operation_id} not found"))
            })?;
        if operation.state != RemoteOperationState::Unknown {
            return Err(CoreError::validation(
                "only an unknown remote operation can be reconciled",
            ));
        }
        let mut job = repositories
            .jobs()
            .get_job(&operation.job_id)?
            .ok_or_else(|| CoreError::not_found(format!("job {} not found", operation.job_id)))?;
        if job.state != JobState::Reconciling {
            return Err(CoreError::validation(
                "job is not waiting for remote reconciliation",
            ));
        }
        let operations = repositories
            .jobs()
            .list_remote_operations_for_job(&operation.job_id)?;
        let other_unknown = operations.iter().any(|other| {
            other.operation_id != operation.operation_id
                && other.state == RemoteOperationState::Unknown
        });
        let updated = update_remote_operation_in_repositories(
            repositories,
            &operation,
            RemoteOperationState::Failed,
            operation.error.as_ref(),
            now_ms,
        )?;
        if other_unknown {
            return Ok(updated);
        }
        match resolution {
            RemoteOperationResolution::Retry => {
                let expected = job.aggregate_version;
                job.progress.completed_nodes = 0;
                job.progress.phase = None;
                job.terminal_reason = None;
                job.transition(JobState::Queued)?;
                job.updated_at_ms = now_ms;
                if !repositories.jobs().update_job_cas(&job, expected)? {
                    return Err(CoreError::new(
                        ErrorCode::LeaseFenced,
                        "job version changed while reconciling to queued",
                    ));
                }
            }
            RemoteOperationResolution::Fail => {
                let expected = job.aggregate_version;
                job.transition(JobState::Failed)?;
                job.terminal_reason = Some("remote operation confirmed failed".to_owned());
                job.updated_at_ms = now_ms;
                if !repositories.jobs().update_job_cas(&job, expected)? {
                    return Err(CoreError::new(
                        ErrorCode::LeaseFenced,
                        "job version changed while reconciling to failed",
                    ));
                }
                transition_budget_in_repositories(
                    repositories,
                    &updated.budget_entry_id,
                    BudgetState::Released,
                )?;
            }
        }
        Ok(updated)
    })
}

pub fn cancel_job(
    uow: &mut dyn UnitOfWork,
    job_id: &JobId,
    now_ms: i64,
) -> CoreResult<CancelOutcome> {
    within_transaction(uow, |repositories| {
        let mut job = repositories
            .jobs()
            .get_job(job_id)?
            .ok_or_else(|| CoreError::not_found(format!("job {job_id} not found")))?;
        if job.state.is_terminal() {
            return Ok(CancelOutcome::AlreadyTerminal);
        }
        if job.cancel_requested {
            return Ok(CancelOutcome::AlreadyCancelled);
        }
        let expected = job.aggregate_version;
        job.cancel_requested = true;
        match job.state {
            JobState::Queued | JobState::InputRequired | JobState::RetryWait => {
                job.transition(JobState::Cancelled)?;
                job.terminal_reason = Some("cancelled".to_owned());
            }
            JobState::Running | JobState::Verifying => {
                job.transition(JobState::Cancelling)?;
            }
            JobState::Reconciling | JobState::Cancelling | JobState::Cancelled => {}
            JobState::Failed | JobState::Succeeded => {
                return Ok(CancelOutcome::AlreadyTerminal);
            }
        }
        job.updated_at_ms = now_ms;
        if !repositories.jobs().update_job_cas(&job, expected)? {
            return Err(CoreError::new(
                ErrorCode::LeaseFenced,
                "job version changed while requesting cancellation",
            ));
        }
        Ok(CancelOutcome::Requested)
    })
}

pub fn get_job(uow: &mut dyn UnitOfWork, job_id: &JobId) -> CoreResult<Option<Job>> {
    within_transaction(uow, |repositories| repositories.jobs().get_job(job_id))
}

/// Collects the latest attempt result references for every graph node. The
/// M0 plan has at most one terminal artifact; intermediate render attempts
/// intentionally carry no persisted ArtifactRef.
pub fn job_result_refs(uow: &mut dyn UnitOfWork, job_id: &JobId) -> CoreResult<Vec<ArtifactRef>> {
    within_transaction(uow, |repositories| {
        let job = repositories
            .jobs()
            .get_job(job_id)?
            .ok_or_else(|| CoreError::not_found(format!("job {job_id} not found")))?;
        let plan = repositories
            .plans()
            .get_plan(&job.plan_id)?
            .ok_or_else(|| CoreError::not_found(format!("plan {} not found", job.plan_id)))?;
        let mut refs: Vec<ArtifactRef> = Vec::new();
        for node in &plan.contract.graph.nodes {
            if let Some(attempt) = repositories.jobs().latest_attempt(job_id, &node.node_id)? {
                for artifact in attempt.result_refs {
                    if !refs
                        .iter()
                        .any(|existing| existing.artifact_id == artifact.artifact_id)
                    {
                        refs.push(artifact);
                    }
                }
            }
        }
        Ok(refs)
    })
}

pub fn load_job(uow: &mut dyn UnitOfWork, job_id: &JobId) -> CoreResult<Job> {
    within_transaction(uow, |repositories| {
        repositories
            .jobs()
            .get_job(job_id)?
            .ok_or_else(|| CoreError::not_found(format!("job {job_id} not found")))
    })
}

pub fn load_job_and_plan(
    uow: &mut dyn UnitOfWork,
    job_id: &JobId,
) -> CoreResult<(Job, PlanEnvelope)> {
    within_transaction(uow, |repositories| {
        let job = repositories
            .jobs()
            .get_job(job_id)?
            .ok_or_else(|| CoreError::not_found(format!("job {job_id} not found")))?;
        let plan = repositories
            .plans()
            .get_plan(&job.plan_id)?
            .ok_or_else(|| CoreError::not_found(format!("plan {} not found", job.plan_id)))?;
        plan.verify_hash()?;
        if plan.canonical_plan_hash != job.plan_hash {
            return Err(CoreError::new(
                ErrorCode::PlanStructure,
                "job plan hash no longer matches the stored plan",
            ));
        }
        Ok((job, plan))
    })
}

fn topological_order(graph: &MediaGraph) -> CoreResult<Vec<NodeId>> {
    let mut indegree: BTreeMap<&NodeId, usize> = BTreeMap::new();
    let mut children: BTreeMap<&NodeId, Vec<&NodeId>> = BTreeMap::new();
    for node in &graph.nodes {
        indegree.entry(&node.node_id).or_insert(0);
        children.entry(&node.node_id).or_default();
    }
    for edge in &graph.edges {
        *indegree.entry(&edge.to).or_insert(0) += 1;
        children.entry(&edge.from).or_default().push(&edge.to);
    }
    let mut ready: VecDeque<&NodeId> = indegree
        .iter()
        .filter_map(|(node, degree)| (*degree == 0).then_some(*node))
        .collect();
    let mut order = Vec::with_capacity(graph.nodes.len());
    while let Some(node) = ready.pop_front() {
        order.push(node.clone());
        if let Some(nexts) = children.get(node) {
            for next in nexts {
                if let Some(degree) = indegree.get_mut(next) {
                    *degree = degree.saturating_sub(1);
                    if *degree == 0 {
                        ready.push_back(next);
                    }
                }
            }
        }
    }
    if order.len() != graph.nodes.len() {
        return Err(CoreError::new(
            ErrorCode::PlanStructure,
            "plan graph could not be topologically ordered",
        ));
    }
    Ok(order)
}

fn attempt_staging_dir(blobs: &dyn BlobStore, claim: &ClaimedAttempt) -> CoreResult<PathBuf> {
    let tag = format!(
        "{}\u{1f}{}\u{1f}{}\u{1f}{}",
        claim.job_id, claim.node_id, claim.attempt_no, claim.lease_epoch
    );
    let hash = sha256_hex(tag.as_bytes());
    Ok(blobs.staging_dir().join(format!("run-{}", &hash[..24])))
}

fn cleanup_dirs(dirs: &[PathBuf]) {
    for dir in dirs {
        let _ = fs::remove_dir_all(dir);
    }
}

fn io_error(error: std::io::Error) -> CoreError {
    CoreError::new(ErrorCode::Io, error.to_string())
}

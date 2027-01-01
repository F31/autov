//! Host-side process-backed provider implementations. Each node invocation
//! acquires a reusable `autov-worker` session (or starts one), assigns it to a
//! kill-on-close Windows Job Object, sends one bounded JSON request, and
//! consumes a bounded stream of heartbeat lines followed by one final response.
//! The worker process receives no database path or storage credentials.

use crate::worker_heartbeat::WorkerHeartbeatRegistry;
use crate::worker_session::{
    WorkerProcessConfig, WorkerSession, WorkerSessionEvent, WorkerSessionPool,
};
use autov_contracts::capability::{
    MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult, RenderSpec,
    RenderedFrames,
};
use autov_contracts::composition::LayerContent;
use autov_contracts::content::ContentHash;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::media_ops::{MediaOpRequest, MediaOpResult};
use autov_contracts::plan::ResourceLimits;
use autov_contracts::ports::{
    AttemptContext, BlobStore, CancelToken, MediaComposeProvider, MediaOpsProvider,
    MediaProbeProvider, Providers, Scene2DRenderer,
};
use autov_contracts::worker::{
    WorkerInputHandle, WorkerRenderImage, WorkerRequest, WorkerResponse, WorkerResult, WorkerTask,
    MAX_WORKER_REQUEST_BYTES, WORKER_PROTOCOL_VERSION,
};
use autov_infra::FileBlobStore;
use autov_providers::ImageResolver;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const DEFAULT_WORKER_TIMEOUT: Duration = Duration::from_secs(600);
const WORKER_POLL_INTERVAL: Duration = Duration::from_millis(5);
const WORKER_STAGE: &str = "worker";
const DISK_SAFETY_MARGIN_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Clone)]
pub struct WorkerProcessClient {
    worker_path: PathBuf,
    timeout: Duration,
    args: Vec<String>,
    env: Vec<(String, String)>,
    heartbeats: Option<Arc<WorkerHeartbeatRegistry>>,
    pool: Arc<WorkerSessionPool>,
}

impl WorkerProcessClient {
    pub fn from_env() -> CoreResult<Self> {
        let worker_path = match std::env::var_os("AUTOV_WORKER") {
            Some(path) => PathBuf::from(path),
            None => {
                let executable = std::env::current_exe().map_err(|error| {
                    CoreError::new(
                        ErrorCode::WorkerFailed,
                        format!(
                            "could not resolve current executable for worker discovery: {error}"
                        ),
                    )
                    .with_stage(WORKER_STAGE)
                })?;
                let name = if cfg!(windows) {
                    "autov-worker.exe"
                } else {
                    "autov-worker"
                };
                executable.with_file_name(name)
            }
        };
        if !worker_path.is_file() {
            return Err(CoreError::new(
                ErrorCode::UnsupportedCapability,
                format!(
                    "worker executable was not found at {}",
                    worker_path.display()
                ),
            )
            .with_stage(WORKER_STAGE)
            .with_suggestion(
                "build/install autov-worker or configure AUTOV_WORKER with its executable path",
            ));
        }
        let timeout = std::env::var("AUTOV_WORKER_TIMEOUT_MS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .map(Duration::from_millis)
            .filter(|duration| !duration.is_zero())
            .unwrap_or(DEFAULT_WORKER_TIMEOUT);
        Ok(Self {
            worker_path,
            timeout,
            args: Vec::new(),
            env: Vec::new(),
            heartbeats: None,
            pool: Arc::new(WorkerSessionPool::new()),
        })
    }

    pub fn with_timeout(worker_path: impl Into<PathBuf>, timeout: Duration) -> Self {
        Self {
            worker_path: worker_path.into(),
            timeout,
            args: Vec::new(),
            env: Vec::new(),
            heartbeats: None,
            pool: Arc::new(WorkerSessionPool::new()),
        }
    }

    pub fn with_command(
        worker_path: impl Into<PathBuf>,
        args: Vec<String>,
        timeout: Duration,
    ) -> Self {
        Self {
            worker_path: worker_path.into(),
            timeout,
            args,
            env: Vec::new(),
            heartbeats: None,
            pool: Arc::new(WorkerSessionPool::new()),
        }
    }

    pub fn with_env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    pub fn with_heartbeat_registry(mut self, heartbeats: Arc<WorkerHeartbeatRegistry>) -> Self {
        self.heartbeats = Some(heartbeats);
        self
    }

    pub fn worker_spawn_count(&self) -> u64 {
        self.pool.spawned()
    }

    pub fn idle_worker_count(&self) -> usize {
        self.pool.idle_count()
    }

    pub fn idle_worker_pids(&self) -> Vec<u32> {
        self.pool.idle_pids()
    }

    /// Explicitly unload host-owned idle worker processes. Running workers
    /// are unaffected; they are released to the pool after their task ends.
    pub fn unload_idle_workers(&self) -> usize {
        self.pool.shutdown_idle()
    }

    fn config(&self) -> WorkerProcessConfig {
        WorkerProcessConfig {
            worker_path: self.worker_path.clone(),
            args: self.args.clone(),
            env: self.env.clone(),
        }
    }

    fn run(
        &self,
        task: WorkerTask,
        cancel: &CancelToken,
        limits: Option<&ResourceLimits>,
        disk_scope: Option<&Path>,
        context: Option<&AttemptContext>,
    ) -> CoreResult<WorkerResult> {
        if cancel.is_cancelled() {
            return Err(CoreError::new(
                ErrorCode::Cancelled,
                "worker task was cancelled before start",
            )
            .with_stage(WORKER_STAGE));
        }
        let expected = expected_worker_result(&task);
        let (task, input_handles) = task_with_input_handles(task)?;
        let request = WorkerRequest {
            protocol_version: WORKER_PROTOCOL_VERSION,
            input_handles,
            task,
        };
        let encoded = serde_json::to_vec(&request).map_err(|error| {
            CoreError::new(
                ErrorCode::InvalidInput,
                format!("could not encode worker request: {error}"),
            )
            .with_stage(WORKER_STAGE)
        })?;
        if encoded.len() > MAX_WORKER_REQUEST_BYTES {
            return Err(CoreError::new(
                ErrorCode::InvalidInput,
                "worker request exceeded the protocol size limit",
            )
            .with_stage(WORKER_STAGE));
        }
        let disk_limit_bytes = match (limits, disk_scope) {
            (Some(limits), Some(_)) => {
                Some(limits.disk_mb.checked_mul(1024 * 1024).ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::InvalidInput,
                        "worker disk limit overflowed bytes",
                    )
                    .with_stage(WORKER_STAGE)
                })?)
            }
            _ => None,
        };
        if let (Some(scope), Some(limit_bytes)) = (disk_scope, disk_limit_bytes) {
            if let Some(available_bytes) = available_disk_bytes(scope) {
                let watermark = disk_watermark_bytes(limit_bytes);
                if available_bytes < watermark {
                    let unloaded = self.pool.shutdown_idle();
                    return Err(CoreError::new(
                        ErrorCode::Io,
                        format!(
                            "worker disk watermark reached: {available_bytes} bytes available, need {watermark} bytes including the {DISK_SAFETY_MARGIN_BYTES}-byte safety margin; unloaded {unloaded} idle workers"
                        ),
                    )
                    .with_stage(WORKER_STAGE)
                    .with_suggestion(
                        "free disk space on the staging volume or lower the plan disk limit, then retry",
                    ));
                }
            }
        }
        let deadline = Instant::now() + self.timeout;
        let pooled = limits.is_some();
        let mut session = match limits {
            Some(limits) => self.pool.acquire(&self.config(), limits)?,
            None => self.pool.acquire_oneshot(&self.config(), None)?,
        };
        let heartbeat_guard = match (context, self.heartbeats.as_ref()) {
            (Some(context), Some(registry)) => Some(registry.begin(context)),
            _ => None,
        };
        let execution = TaskExecution {
            request: &encoded,
            cancel,
            disk_limit_bytes,
            disk_scope,
            deadline,
            heartbeats: self.heartbeats.as_deref(),
            context,
            close_stdin: !pooled,
        };
        let result = execute_worker_task(&mut session, &execution)
            .and_then(|result| validate_worker_result(&expected, result));
        drop(heartbeat_guard);
        match result {
            Ok(result) => {
                if pooled {
                    self.pool.release(session);
                } else {
                    drop(session);
                }
                Ok(result)
            }
            Err(error) => {
                drop(session);
                Err(error)
            }
        }
    }
}

enum ExpectedWorkerResult {
    Render(String),
    Probe,
    Compose(String),
    MediaOp(String),
}

fn canonical_input_path(path: &str) -> String {
    fs::canonicalize(path)
        .map(|canonical| canonical.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.to_owned())
}

fn task_with_input_handles(task: WorkerTask) -> CoreResult<(WorkerTask, Vec<WorkerInputHandle>)> {
    let mut handles = Vec::new();
    match task {
        WorkerTask::Probe { mut request } => {
            let handle = "input-source".to_owned();
            handles.push(WorkerInputHandle::File {
                handle: handle.clone(),
                path: canonical_input_path(&request.source.path),
                content_hash: request.source.content_hash.clone(),
                byte_len: Some(request.source.byte_len),
            });
            request.source.path = handle;
            Ok((WorkerTask::Probe { request }, handles))
        }
        WorkerTask::Render {
            mut spec,
            output_dir,
            mut images,
        } => {
            for (index, font) in spec.fonts.iter_mut().enumerate() {
                let handle = format!("input-font-{index}");
                handles.push(WorkerInputHandle::File {
                    handle: handle.clone(),
                    path: canonical_input_path(&font.path),
                    content_hash: font.sha256.clone(),
                    byte_len: None,
                });
                font.path = handle;
            }
            for (index, image) in images.iter_mut().enumerate() {
                let handle = format!("input-image-{index}");
                handles.push(WorkerInputHandle::File {
                    handle: handle.clone(),
                    path: canonical_input_path(&image.path),
                    content_hash: image.content_hash.clone(),
                    byte_len: None,
                });
                image.path = handle;
            }
            Ok((
                WorkerTask::Render {
                    spec,
                    output_dir,
                    images,
                },
                handles,
            ))
        }
        WorkerTask::Compose { mut request } => {
            let handle = "input-frames".to_owned();
            handles.push(WorkerInputHandle::Directory {
                handle: handle.clone(),
                path: canonical_input_path(&request.frames_dir),
            });
            request.frames_dir = handle;
            if let Some(audio_path) = request.audio_input_path.take() {
                let handle = "input-audio".to_owned();
                let bytes = fs::read(&audio_path).map_err(|error| {
                    protocol_error(&format!(
                        "could not read production audio input {audio_path:?}: {error}"
                    ))
                })?;
                handles.push(WorkerInputHandle::File {
                    handle: handle.clone(),
                    path: canonical_input_path(&audio_path),
                    content_hash: ContentHash::from_bytes(&bytes),
                    byte_len: Some(bytes.len() as u64),
                });
                request.audio_input_path = Some(handle);
            }
            for (index, video) in request.video_inputs.iter_mut().enumerate() {
                let handle = format!("input-video-{index}");
                handles.push(WorkerInputHandle::File {
                    handle: handle.clone(),
                    path: canonical_input_path(&video.path),
                    content_hash: video.content_hash.clone(),
                    byte_len: None,
                });
                video.path = handle;
            }
            Ok((WorkerTask::Compose { request }, handles))
        }
        WorkerTask::MediaOp { mut request } => {
            if let MediaOpRequest::Subtitle { request: subtitle } = &mut request {
                let handle = "input-font".to_owned();
                let bytes = fs::read(&subtitle.font_path).unwrap_or_default();
                handles.push(WorkerInputHandle::File {
                    handle: handle.clone(),
                    path: canonical_input_path(&subtitle.font_path),
                    content_hash: ContentHash::from_bytes(&bytes),
                    byte_len: Some(bytes.len() as u64),
                });
                subtitle.font_path = handle;
            }
            for (index, source) in request.input_sources_mut().into_iter().enumerate() {
                let handle = format!("input-media-{index}");
                handles.push(WorkerInputHandle::File {
                    handle: handle.clone(),
                    path: canonical_input_path(&source.path),
                    content_hash: source.content_hash.clone(),
                    byte_len: Some(source.byte_len),
                });
                source.path = handle;
            }
            Ok((WorkerTask::MediaOp { request }, handles))
        }
    }
}

fn expected_worker_result(task: &WorkerTask) -> ExpectedWorkerResult {
    match task {
        WorkerTask::Render { output_dir, .. } => ExpectedWorkerResult::Render(output_dir.clone()),
        WorkerTask::Probe { .. } => ExpectedWorkerResult::Probe,
        WorkerTask::Compose { request } => {
            ExpectedWorkerResult::Compose(request.output_path.clone())
        }
        WorkerTask::MediaOp { request } => {
            ExpectedWorkerResult::MediaOp(request.output_target().to_owned())
        }
    }
}

fn validate_worker_result(
    expected: &ExpectedWorkerResult,
    result: WorkerResult,
) -> CoreResult<WorkerResult> {
    match (&result, expected) {
        (WorkerResult::Failed { .. }, _) => Ok(result),
        (WorkerResult::Rendered { frames }, ExpectedWorkerResult::Render(output_dir))
            if frames.output_dir == *output_dir =>
        {
            Ok(result)
        }
        (WorkerResult::Probed { .. }, ExpectedWorkerResult::Probe) => Ok(result),
        (
            WorkerResult::Composed { result: composed },
            ExpectedWorkerResult::Compose(output_path),
        ) if composed.output_path == *output_path => Ok(result),
        (WorkerResult::MediaOp { result: media_op }, ExpectedWorkerResult::MediaOp(target))
            if media_op.output_target() == target =>
        {
            Ok(result)
        }
        (WorkerResult::Rendered { .. }, _) => Err(protocol_error(
            "worker renderer returned an output directory outside the requested staging directory",
        )),
        (WorkerResult::Composed { .. }, _) => Err(protocol_error(
            "worker composer returned an output path outside the requested staging file",
        )),
        (WorkerResult::Probed { .. }, _) => Err(protocol_error(
            "worker returned an unexpected result for media.probe",
        )),
        (WorkerResult::MediaOp { .. }, _) => Err(protocol_error(
            "worker returned an unexpected result for media.ops",
        )),
    }
}

struct TaskExecution<'a> {
    request: &'a [u8],
    cancel: &'a CancelToken,
    disk_limit_bytes: Option<u64>,
    disk_scope: Option<&'a Path>,
    deadline: Instant,
    heartbeats: Option<&'a WorkerHeartbeatRegistry>,
    context: Option<&'a AttemptContext>,
    close_stdin: bool,
}

fn execute_worker_task(
    session: &mut WorkerSession,
    execution: &TaskExecution<'_>,
) -> CoreResult<WorkerResult> {
    session.write_request(execution.request, execution.close_stdin)?;
    let mut next_disk_check = Instant::now() + Duration::from_millis(50);
    loop {
        if execution.cancel.is_cancelled() {
            return Err(
                CoreError::new(ErrorCode::Cancelled, "worker task was cancelled")
                    .with_stage(WORKER_STAGE),
            );
        }
        if Instant::now() >= execution.deadline {
            return Err(
                CoreError::new(ErrorCode::WorkerFailed, "worker task timed out")
                    .with_stage(WORKER_STAGE),
            );
        }
        if let (Some(limit), Some(scope)) = (execution.disk_limit_bytes, execution.disk_scope) {
            if Instant::now() >= next_disk_check {
                let used = directory_size_bytes(scope).map_err(|error| {
                    CoreError::new(
                        ErrorCode::WorkerFailed,
                        format!("could not measure worker staging usage: {error}"),
                    )
                    .with_stage(WORKER_STAGE)
                })?;
                if used > limit {
                    return Err(CoreError::new(
                        ErrorCode::WorkerFailed,
                        "worker staging exceeded the plan disk quota",
                    )
                    .with_stage(WORKER_STAGE));
                }
                next_disk_check = Instant::now() + Duration::from_millis(50);
            }
        }
        while let Some(event) = session.try_recv_event()? {
            match event {
                WorkerSessionEvent::Heartbeat => {
                    if let (Some(registry), Some(context)) =
                        (execution.heartbeats, execution.context)
                    {
                        registry.record_heartbeat(context);
                    }
                }
                WorkerSessionEvent::Final(bytes) => {
                    if let (Some(limit), Some(scope)) =
                        (execution.disk_limit_bytes, execution.disk_scope)
                    {
                        let used = directory_size_bytes(scope).map_err(|error| {
                            CoreError::new(
                                ErrorCode::WorkerFailed,
                                format!("could not measure final worker staging usage: {error}"),
                            )
                            .with_stage(WORKER_STAGE)
                        })?;
                        if used > limit {
                            return Err(CoreError::new(
                                ErrorCode::WorkerFailed,
                                "worker staging exceeded the plan disk quota",
                            )
                            .with_stage(WORKER_STAGE));
                        }
                    }
                    let response: WorkerResponse =
                        serde_json::from_slice(&bytes).map_err(|error| {
                            CoreError::new(
                                ErrorCode::WorkerFailed,
                                format!("worker returned invalid protocol JSON: {error}"),
                            )
                            .with_stage(WORKER_STAGE)
                        })?;
                    if response.protocol_version != WORKER_PROTOCOL_VERSION {
                        return Err(CoreError::new(
                            ErrorCode::ProtocolMismatch,
                            "worker protocol version does not match",
                        )
                        .with_stage(WORKER_STAGE));
                    }
                    return Ok(response.result);
                }
                WorkerSessionEvent::ProtocolError(error) => return Err(error),
                WorkerSessionEvent::Closed => {
                    let stderr = session.stderr_snapshot();
                    return Err(CoreError::new(
                        ErrorCode::WorkerFailed,
                        format!("worker process closed the event stream: {stderr}"),
                    )
                    .with_stage(WORKER_STAGE));
                }
            }
        }
        std::thread::sleep(WORKER_POLL_INTERVAL);
    }
}

fn directory_size_bytes(path: &Path) -> std::io::Result<u64> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    if metadata.file_type().is_symlink() {
        return Ok(0);
    }
    if metadata.is_file() {
        return Ok(metadata.len());
    }
    if !metadata.is_dir() {
        return Ok(0);
    }
    let mut total = 0_u64;
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        let size = if file_type.is_dir() {
            directory_size_bytes(&entry.path())?
        } else {
            fs::metadata(entry.path())?.len()
        };
        total = total.saturating_add(size);
    }
    Ok(total)
}

fn protocol_error(message: &str) -> CoreError {
    CoreError::new(ErrorCode::WorkerFailed, message).with_stage(WORKER_STAGE)
}

pub struct WorkerSceneRenderer {
    client: Arc<WorkerProcessClient>,
    image_resolver: Option<Arc<dyn ImageResolver>>,
}

/// Resolves image assets from the managed Blob store in the Host process. The
/// Worker only receives the resulting files as hashed input handles.
pub struct BlobImageResolver {
    blob_root: PathBuf,
}

impl BlobImageResolver {
    pub fn new(blob_root: PathBuf) -> Self {
        Self { blob_root }
    }
}

impl ImageResolver for BlobImageResolver {
    fn resolve_image(&self, asset: &autov_contracts::content::AssetRef) -> CoreResult<PathBuf> {
        let blobs = FileBlobStore::open(&self.blob_root)?;
        if !blobs.validate(&asset.content_hash)? {
            return Err(CoreError::new(
                ErrorCode::MissingInput,
                format!(
                    "image asset {} is missing or failed content-address validation",
                    asset.asset_id
                ),
            )
            .with_stage("scene2d.image"));
        }
        blobs.path_for(&asset.content_hash)
    }
}

impl Scene2DRenderer for WorkerSceneRenderer {
    fn render_frames(
        &self,
        spec: &RenderSpec,
        output_dir: &Path,
        cancel: &CancelToken,
    ) -> CoreResult<RenderedFrames> {
        render_with(
            &self.client,
            spec,
            output_dir,
            cancel,
            None,
            None,
            self.image_resolver.as_ref(),
        )
    }

    fn render_frames_with_limits(
        &self,
        spec: &RenderSpec,
        output_dir: &Path,
        cancel: &CancelToken,
        limits: &ResourceLimits,
        context: &AttemptContext,
    ) -> CoreResult<RenderedFrames> {
        render_with(
            &self.client,
            spec,
            output_dir,
            cancel,
            Some(limits),
            Some(context),
            self.image_resolver.as_ref(),
        )
    }
}

pub struct WorkerMediaProbeProvider {
    client: Arc<WorkerProcessClient>,
}

impl MediaProbeProvider for WorkerMediaProbeProvider {
    fn probe(
        &self,
        request: &MediaProbeRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaProbeResult> {
        probe_with(&self.client, request, cancel, None, None)
    }

    fn probe_with_limits(
        &self,
        request: &MediaProbeRequest,
        cancel: &CancelToken,
        limits: &ResourceLimits,
        context: &AttemptContext,
    ) -> CoreResult<MediaProbeResult> {
        probe_with(&self.client, request, cancel, Some(limits), Some(context))
    }
}

pub struct WorkerMediaComposeProvider {
    client: Arc<WorkerProcessClient>,
}

pub struct WorkerMediaOpsProvider {
    client: Arc<WorkerProcessClient>,
}

impl MediaOpsProvider for WorkerMediaOpsProvider {
    fn execute(&self, request: &MediaOpRequest, cancel: &CancelToken) -> CoreResult<MediaOpResult> {
        media_op_with(&self.client, request, cancel, None, None)
    }
}

impl MediaComposeProvider for WorkerMediaComposeProvider {
    fn compose_frames(
        &self,
        request: &MediaComposeRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaComposeResult> {
        compose_with(&self.client, request, cancel, None, None)
    }

    fn compose_frames_with_limits(
        &self,
        request: &MediaComposeRequest,
        cancel: &CancelToken,
        limits: &ResourceLimits,
        context: &AttemptContext,
    ) -> CoreResult<MediaComposeResult> {
        compose_with(&self.client, request, cancel, Some(limits), Some(context))
    }
}

fn render_with(
    client: &WorkerProcessClient,
    spec: &RenderSpec,
    output_dir: &Path,
    cancel: &CancelToken,
    limits: Option<&ResourceLimits>,
    context: Option<&AttemptContext>,
    image_resolver: Option<&Arc<dyn ImageResolver>>,
) -> CoreResult<RenderedFrames> {
    let mut images = Vec::new();
    let mut seen = BTreeSet::new();
    for scene in &spec.composition.scenes {
        for layer in &scene.layers {
            let LayerContent::Image(image) = &layer.content else {
                continue;
            };
            if !seen.insert(image.asset.content_hash.clone()) {
                continue;
            }
            let resolver = image_resolver.ok_or_else(|| {
                CoreError::validation(
                    "render spec contains an image layer but no host image resolver is configured",
                )
                .with_stage(WORKER_STAGE)
            })?;
            let path = resolver.resolve_image(&image.asset)?;
            images.push(WorkerRenderImage {
                content_hash: image.asset.content_hash.clone(),
                path: path.to_string_lossy().into_owned(),
            });
        }
    }
    let output_text = output_dir
        .to_str()
        .ok_or_else(|| protocol_error("worker output directory is not valid UTF-8"))?;
    let result = client.run(
        WorkerTask::Render {
            spec: Box::new(spec.clone()),
            output_dir: output_text.to_owned(),
            images,
        },
        cancel,
        limits,
        Some(output_dir),
        context,
    )?;
    match result {
        WorkerResult::Rendered { frames } => {
            if frames.output_dir != output_text {
                return Err(protocol_error(
                    "worker renderer returned an output directory outside the requested staging directory",
                ));
            }
            Ok(frames)
        }
        WorkerResult::Failed { error } => Err(error),
        _ => Err(protocol_error(
            "worker returned an unexpected result for scene2d.render",
        )),
    }
}

fn probe_with(
    client: &WorkerProcessClient,
    request: &MediaProbeRequest,
    cancel: &CancelToken,
    limits: Option<&ResourceLimits>,
    context: Option<&AttemptContext>,
) -> CoreResult<MediaProbeResult> {
    let result = client.run(
        WorkerTask::Probe {
            request: request.clone(),
        },
        cancel,
        limits,
        None,
        context,
    )?;
    match result {
        WorkerResult::Probed { result } => Ok(result),
        WorkerResult::Failed { error } => Err(error),
        _ => Err(protocol_error(
            "worker returned an unexpected result for media.probe",
        )),
    }
}

fn compose_with(
    client: &WorkerProcessClient,
    request: &MediaComposeRequest,
    cancel: &CancelToken,
    limits: Option<&ResourceLimits>,
    context: Option<&AttemptContext>,
) -> CoreResult<MediaComposeResult> {
    let expected_path = request.output_path.clone();
    let disk_scope = Path::new(&request.output_path)
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    let result = client.run(
        WorkerTask::Compose {
            request: request.clone(),
        },
        cancel,
        limits,
        disk_scope,
        context,
    )?;
    match result {
        WorkerResult::Composed { result } => {
            if result.output_path != expected_path {
                return Err(protocol_error(
                    "worker composer returned an output path outside the requested staging file",
                ));
            }
            Ok(result)
        }
        WorkerResult::Failed { error } => Err(error),
        _ => Err(protocol_error(
            "worker returned an unexpected result for media.compose",
        )),
    }
}

fn media_op_with(
    client: &WorkerProcessClient,
    request: &MediaOpRequest,
    cancel: &CancelToken,
    limits: Option<&ResourceLimits>,
    context: Option<&AttemptContext>,
) -> CoreResult<MediaOpResult> {
    let expected_target = request.output_target().to_owned();
    let disk_scope = Path::new(&expected_target)
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    let result = client.run(
        WorkerTask::MediaOp {
            request: request.clone(),
        },
        cancel,
        limits,
        disk_scope,
        context,
    )?;
    match result {
        WorkerResult::MediaOp { result } => {
            if result.output_target() != expected_target {
                return Err(protocol_error(
                    "worker media op returned an output target outside the requested path",
                ));
            }
            Ok(result)
        }
        WorkerResult::Failed { error } => Err(error),
        _ => Err(protocol_error(
            "worker returned an unexpected result for media.ops",
        )),
    }
}

pub fn worker_providers(client: Arc<WorkerProcessClient>) -> Providers {
    worker_providers_with_image_resolver(client, None)
}

pub fn worker_providers_with_image_resolver(
    client: Arc<WorkerProcessClient>,
    image_resolver: Option<Arc<dyn ImageResolver>>,
) -> Providers {
    Providers {
        renderer: Arc::new(WorkerSceneRenderer {
            client: Arc::clone(&client),
            image_resolver,
        }),
        media_probe: Arc::new(WorkerMediaProbeProvider {
            client: Arc::clone(&client),
        }),
        media_compose: Arc::new(WorkerMediaComposeProvider {
            client: Arc::clone(&client),
        }),
        media_ops: Some(Arc::new(WorkerMediaOpsProvider { client })),
        source_fetch: None,
        local_import: None,
    }
}

fn disk_watermark_bytes(limit_bytes: u64) -> u64 {
    limit_bytes.saturating_add(DISK_SAFETY_MARGIN_BYTES)
}

#[cfg(windows)]
fn available_disk_bytes(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    let mut available = 0_u64;
    // SAFETY: `wide` is a NUL-terminated UTF-16 buffer that outlives the call;
    // `available` is a valid out pointer and the other two out pointers are null.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(available)
}

#[cfg(not(windows))]
fn available_disk_bytes(_path: &Path) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_validation_rejects_forged_paths() {
        let compose_expected = ExpectedWorkerResult::Compose("staging/output.mp4".to_owned());
        let good_compose = WorkerResult::Composed {
            result: MediaComposeResult {
                output_path: "staging/output.mp4".to_owned(),
                media_type: "video/mp4".to_owned(),
                frame_count: 1,
                width: 64,
                height: 64,
                audio_timing: None,
            },
        };
        assert!(validate_worker_result(&compose_expected, good_compose).is_ok());
        let forged_compose = WorkerResult::Composed {
            result: MediaComposeResult {
                output_path: "C:/outside-of-staging/output.mp4".to_owned(),
                media_type: "video/mp4".to_owned(),
                frame_count: 1,
                width: 64,
                height: 64,
                audio_timing: None,
            },
        };
        let error = validate_worker_result(&compose_expected, forged_compose)
            .expect_err("forged compose output path must be rejected");
        assert_eq!(error.code, ErrorCode::WorkerFailed);

        let render_expected = ExpectedWorkerResult::Render("staging/render".to_owned());
        let forged_render = WorkerResult::Rendered {
            frames: RenderedFrames {
                output_dir: "C:/outside-of-staging/render".to_owned(),
                frame_pattern: "frame_%06d.png".to_owned(),
                first_frame: 0,
                frame_count: 1,
                width: 64,
                height: 64,
            },
        };
        let error = validate_worker_result(&render_expected, forged_render)
            .expect_err("forged render output directory must be rejected");
        assert_eq!(error.code, ErrorCode::WorkerFailed);
    }

    #[test]
    fn task_with_input_handles_rewrites_probe_source() {
        let source_hash = autov_contracts::content::ContentHash::from_bytes(b"probe source");
        let task = WorkerTask::Probe {
            request: MediaProbeRequest {
                source: autov_contracts::capability::FileSource {
                    path: "fixture.mp4".to_owned(),
                    content_hash: source_hash.clone(),
                    byte_len: 12,
                },
            },
        };
        let (task, handles) = task_with_input_handles(task).expect("rewrite handles");
        assert_eq!(handles.len(), 1);
        match &handles[0] {
            WorkerInputHandle::File {
                handle,
                path,
                content_hash,
                byte_len,
            } => {
                assert_eq!(handle, "input-source");
                assert_eq!(path, "fixture.mp4");
                assert_eq!(content_hash, &source_hash);
                assert_eq!(*byte_len, Some(12));
            }
            other => panic!("unexpected handle: {other:?}"),
        }
        match task {
            WorkerTask::Probe { request } => {
                assert_eq!(request.source.path, "input-source");
                assert_eq!(request.source.content_hash, source_hash);
            }
            other => panic!("unexpected task: {other:?}"),
        }
    }

    #[test]
    fn task_with_input_handles_declares_audio_as_a_hashed_file() {
        let root =
            std::env::temp_dir().join(format!("autov-worker-proxy-audio-{}", std::process::id()));
        let frames = root.join("frames");
        fs::create_dir_all(&frames).expect("frames directory");
        let audio = root.join("narration.wav");
        fs::write(&audio, b"audio fixture bytes").expect("audio fixture");
        let task = WorkerTask::Compose {
            request: MediaComposeRequest {
                frames_dir: frames.to_string_lossy().into_owned(),
                frame_pattern: "frame_%06d.png".to_owned(),
                first_frame: 0,
                frame_count: 1,
                fps: autov_contracts::time::Fps::new(30, 1).expect("fps"),
                width: 64,
                height: 64,
                output_path: root.join("output.mp4").to_string_lossy().into_owned(),
                video_codec: "libopenh264".to_owned(),
                mux_timing: None,
                audio_input_path: Some(audio.to_string_lossy().into_owned()),
                audio_gain_db: None,
                audio_mix_inputs: Vec::new(),
                audio_fade_in_samples: None,
                audio_fade_out_samples: None,
                audio_loudness_target_lufs: None,
                audio_true_peak_db: None,
                audio_lra_lu: None,
                video_inputs: Vec::new(),
            },
        };
        let (task, handles) = task_with_input_handles(task).expect("rewrite handles");
        assert_eq!(handles.len(), 2);
        let audio_handle = handles
            .iter()
            .find(|handle| {
                matches!(
                    handle,
                    WorkerInputHandle::File { handle, .. } if handle == "input-audio"
                )
            })
            .expect("audio handle");
        match audio_handle {
            WorkerInputHandle::File {
                content_hash,
                byte_len,
                ..
            } => {
                assert_eq!(
                    content_hash,
                    &ContentHash::from_bytes(b"audio fixture bytes")
                );
                assert_eq!(*byte_len, Some(b"audio fixture bytes".len() as u64));
            }
            other => panic!("unexpected handle: {other:?}"),
        }
        match task {
            WorkerTask::Compose { request } => {
                assert_eq!(request.audio_input_path.as_deref(), Some("input-audio"));
            }
            other => panic!("unexpected task: {other:?}"),
        }
        let _ = fs::remove_dir_all(&root);
    }
}

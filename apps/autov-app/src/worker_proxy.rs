//! Host-side process-backed provider implementations. Each node invocation
//! starts one `autov-worker` process, assigns it to a kill-on-close Windows Job
//! Object, sends one bounded JSON request, and consumes a bounded stream of
//! heartbeat lines followed by one final response. The worker process receives
//! no database path or storage credentials.

use crate::worker_heartbeat::WorkerHeartbeatRegistry;
use autov_contracts::capability::{
    MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult, RenderSpec,
    RenderedFrames,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::plan::ResourceLimits;
use autov_contracts::ports::{
    AttemptContext, CancelToken, MediaComposeProvider, MediaProbeProvider, Providers,
    Scene2DRenderer,
};
use autov_contracts::worker::{
    WorkerHeartbeat, WorkerRequest, WorkerResponse, WorkerResult, WorkerTask,
    MAX_WORKER_REQUEST_BYTES, MAX_WORKER_RESPONSE_BYTES, WORKER_PROTOCOL_VERSION,
};
use autov_kernel::ProcessJob;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const DEFAULT_WORKER_TIMEOUT: Duration = Duration::from_secs(600);
const MAX_WORKER_STDERR_BYTES: usize = 64 * 1024;
const WORKER_POLL_INTERVAL: Duration = Duration::from_millis(5);
const WORKER_STAGE: &str = "worker";

#[derive(Debug, Clone)]
pub struct WorkerProcessClient {
    worker_path: PathBuf,
    timeout: Duration,
    args: Vec<String>,
    env: Vec<(String, String)>,
    heartbeats: Option<Arc<WorkerHeartbeatRegistry>>,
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
        })
    }

    pub fn with_timeout(worker_path: impl Into<PathBuf>, timeout: Duration) -> Self {
        Self {
            worker_path: worker_path.into(),
            timeout,
            args: Vec::new(),
            env: Vec::new(),
            heartbeats: None,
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
        let request = WorkerRequest {
            protocol_version: WORKER_PROTOCOL_VERSION,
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
        let job = ProcessJob::new()?;
        if let Some(limits) = limits {
            configure_job_limits(&job, limits)?;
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
        let mut child = Command::new(&self.worker_path)
            .args(&self.args)
            .envs(self.env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| {
                CoreError::new(
                    ErrorCode::WorkerFailed,
                    format!(
                        "could not start worker {}: {error}",
                        self.worker_path.display()
                    ),
                )
                .with_stage(WORKER_STAGE)
            })?;
        if let Err(error) = job.assign(&child) {
            stop_worker(&job, &mut child, 1);
            return Err(error);
        }
        let _heartbeat_guard = match (context, self.heartbeats.as_ref()) {
            (Some(context), Some(registry)) => Some(registry.begin(context)),
            _ => None,
        };
        let mut stdin = child.stdin.take().ok_or_else(|| {
            CoreError::new(ErrorCode::WorkerFailed, "worker stdin pipe is unavailable")
                .with_stage(WORKER_STAGE)
        })?;
        if let Err(error) = stdin.write_all(&encoded).and_then(|_| stdin.flush()) {
            stop_worker(&job, &mut child, 1);
            return Err(CoreError::new(
                ErrorCode::WorkerFailed,
                format!("could not send worker request: {error}"),
            )
            .with_stage(WORKER_STAGE));
        }
        drop(stdin);
        let stdout = child.stdout.take().ok_or_else(|| {
            CoreError::new(ErrorCode::WorkerFailed, "worker stdout pipe is unavailable")
                .with_stage(WORKER_STAGE)
        })?;
        let stderr = child.stderr.take().ok_or_else(|| {
            CoreError::new(ErrorCode::WorkerFailed, "worker stderr pipe is unavailable")
                .with_stage(WORKER_STAGE)
        })?;
        let stdout_heartbeats = self.heartbeats.clone();
        let stdout_context = context.cloned();
        let stdout_handle = thread::spawn(move || {
            read_worker_stdout(
                stdout,
                MAX_WORKER_RESPONSE_BYTES,
                stdout_heartbeats.as_deref(),
                stdout_context.as_ref(),
            )
        });
        let stderr_handle = thread::spawn(move || read_bounded(stderr, MAX_WORKER_STDERR_BYTES));
        let deadline = Instant::now() + self.timeout;
        let mut next_disk_check = Instant::now() + Duration::from_millis(50);
        let status = loop {
            if cancel.is_cancelled() {
                stop_worker(&job, &mut child, 1);
                let _ = stdout_handle.join();
                let _ = stderr_handle.join();
                return Err(
                    CoreError::new(ErrorCode::Cancelled, "worker task was cancelled")
                        .with_stage(WORKER_STAGE),
                );
            }
            if Instant::now() >= deadline {
                stop_worker(&job, &mut child, 124);
                let _ = stdout_handle.join();
                let _ = stderr_handle.join();
                return Err(
                    CoreError::new(ErrorCode::WorkerFailed, "worker task timed out")
                        .with_stage(WORKER_STAGE),
                );
            }
            if let (Some(limit), Some(scope)) = (disk_limit_bytes, disk_scope) {
                if Instant::now() >= next_disk_check {
                    let used = directory_size_bytes(scope).map_err(|error| {
                        CoreError::new(
                            ErrorCode::WorkerFailed,
                            format!("could not measure worker staging usage: {error}"),
                        )
                        .with_stage(WORKER_STAGE)
                    })?;
                    if used > limit {
                        stop_worker(&job, &mut child, 1);
                        let _ = stdout_handle.join();
                        let _ = stderr_handle.join();
                        return Err(CoreError::new(
                            ErrorCode::WorkerFailed,
                            "worker staging exceeded the plan disk quota",
                        )
                        .with_stage(WORKER_STAGE));
                    }
                    next_disk_check = Instant::now() + Duration::from_millis(50);
                }
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => thread::sleep(WORKER_POLL_INTERVAL),
                Err(error) => {
                    stop_worker(&job, &mut child, 1);
                    let _ = stdout_handle.join();
                    let _ = stderr_handle.join();
                    return Err(CoreError::new(
                        ErrorCode::WorkerFailed,
                        format!("could not poll worker process: {error}"),
                    )
                    .with_stage(WORKER_STAGE));
                }
            }
        };
        // Dropping the job after joining the pipes also closes the job handle
        // with kill-on-close, so any unexpectedly surviving descendant is
        // terminated before the next node starts.
        drop(job);
        let stdout_response = join_stdout_reader(stdout_handle)?;
        let (stderr_bytes, _) = join_reader(stderr_handle)?;
        if let (Some(limit), Some(scope)) = (disk_limit_bytes, disk_scope) {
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
        if !status.success() {
            let stderr = String::from_utf8_lossy(&stderr_bytes);
            return Err(CoreError::new(
                ErrorCode::WorkerFailed,
                format!("worker exited with status {status}: {stderr}"),
            )
            .with_stage(WORKER_STAGE));
        }
        let stdout_bytes = stdout_response.ok_or_else(|| {
            CoreError::new(ErrorCode::WorkerFailed, "worker returned no response")
                .with_stage(WORKER_STAGE)
        })?;
        let response: WorkerResponse = serde_json::from_slice(&stdout_bytes).map_err(|error| {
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
        Ok(response.result)
    }
}

fn configure_job_limits(job: &ProcessJob, limits: &ResourceLimits) -> CoreResult<()> {
    let memory_bytes = limits
        .memory_mb
        .checked_mul(1024 * 1024)
        .and_then(|bytes| usize::try_from(bytes).ok())
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::InvalidInput,
                "worker memory limit does not fit this platform",
            )
            .with_stage(WORKER_STAGE)
        })?;
    let active_process_limit = limits.max_workers.saturating_add(1);
    let total_cpus = thread::available_parallelism()
        .map(|value| value.get() as u64)
        .unwrap_or(1);
    let allowed_cpus = u64::from(limits.cpu_cores).min(total_cpus).max(1);
    let cpu_rate = if allowed_cpus >= total_cpus {
        None
    } else {
        Some(((allowed_cpus * 10_000) / total_cpus).max(1) as u32)
    };
    job.set_resource_limits(memory_bytes, active_process_limit, cpu_rate)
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

fn stop_worker(job: &ProcessJob, child: &mut Child, exit_code: u32) {
    let _ = job.terminate(exit_code);
    let _ = child.kill();
    let _ = child.wait();
}

fn read_bounded<R: Read>(mut reader: R, limit: usize) -> std::io::Result<(Vec<u8>, bool)> {
    let mut data = Vec::new();
    let mut buffer = [0_u8; 8192];
    let mut overflow = false;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        if data.len() < limit {
            let remaining = limit - data.len();
            let take = remaining.min(read);
            data.extend_from_slice(&buffer[..take]);
            if take < read {
                overflow = true;
            }
        } else {
            overflow = true;
        }
    }
    Ok((data, overflow))
}

fn read_worker_stdout<R: Read>(
    mut reader: R,
    limit: usize,
    heartbeats: Option<&WorkerHeartbeatRegistry>,
    context: Option<&AttemptContext>,
) -> CoreResult<Option<Vec<u8>>> {
    let mut total = 0_usize;
    let mut chunk = [0_u8; 8192];
    let mut line = Vec::new();
    let mut response = Vec::new();
    loop {
        let read = reader.read(&mut chunk).map_err(|error| {
            CoreError::new(
                ErrorCode::WorkerFailed,
                format!("worker stdout read failed: {error}"),
            )
            .with_stage(WORKER_STAGE)
        })?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(read);
        if total > limit {
            return Err(CoreError::new(
                ErrorCode::WorkerFailed,
                "worker response exceeded the protocol size limit",
            )
            .with_stage(WORKER_STAGE));
        }
        for byte in &chunk[..read] {
            if *byte == b'\n' {
                handle_worker_line(&line, heartbeats, context, &mut response)?;
                line.clear();
            } else {
                line.push(*byte);
            }
        }
    }
    if !line.is_empty() {
        handle_worker_line(&line, heartbeats, context, &mut response)?;
    }
    if response.is_empty() {
        Ok(None)
    } else {
        Ok(Some(response))
    }
}

fn handle_worker_line(
    line: &[u8],
    heartbeats: Option<&WorkerHeartbeatRegistry>,
    context: Option<&AttemptContext>,
    response: &mut Vec<u8>,
) -> CoreResult<()> {
    if line.is_empty() {
        return Ok(());
    }
    if let Ok(heartbeat) = serde_json::from_slice::<WorkerHeartbeat>(line) {
        if heartbeat.protocol_version != WORKER_PROTOCOL_VERSION {
            return Err(CoreError::new(
                ErrorCode::ProtocolMismatch,
                "worker heartbeat protocol version does not match",
            )
            .with_stage(WORKER_STAGE));
        }
        if !heartbeat.heartbeat {
            return Err(protocol_error("worker heartbeat flag must be true"));
        }
        if let (Some(registry), Some(context)) = (heartbeats, context) {
            registry.record_heartbeat(context);
        }
        return Ok(());
    }
    if !response.is_empty() {
        response.push(b'\n');
    }
    response.extend_from_slice(line);
    Ok(())
}

fn join_reader(
    handle: JoinHandle<std::io::Result<(Vec<u8>, bool)>>,
) -> CoreResult<(Vec<u8>, bool)> {
    match handle.join() {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(CoreError::new(
            ErrorCode::WorkerFailed,
            format!("worker pipe read failed: {error}"),
        )
        .with_stage(WORKER_STAGE)),
        Err(_) => Err(
            CoreError::new(ErrorCode::Internal, "worker pipe reader thread panicked")
                .with_stage(WORKER_STAGE),
        ),
    }
}

fn join_stdout_reader(
    handle: JoinHandle<CoreResult<Option<Vec<u8>>>>,
) -> CoreResult<Option<Vec<u8>>> {
    match handle.join() {
        Ok(result) => result,
        Err(_) => Err(
            CoreError::new(ErrorCode::Internal, "worker stdout reader thread panicked")
                .with_stage(WORKER_STAGE),
        ),
    }
}

fn protocol_error(message: &str) -> CoreError {
    CoreError::new(ErrorCode::WorkerFailed, message).with_stage(WORKER_STAGE)
}

pub struct WorkerSceneRenderer {
    client: Arc<WorkerProcessClient>,
}

impl Scene2DRenderer for WorkerSceneRenderer {
    fn render_frames(
        &self,
        spec: &RenderSpec,
        output_dir: &Path,
        cancel: &CancelToken,
    ) -> CoreResult<RenderedFrames> {
        render_with(&self.client, spec, output_dir, cancel, None, None)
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
) -> CoreResult<RenderedFrames> {
    let output_text = output_dir
        .to_str()
        .ok_or_else(|| protocol_error("worker output directory is not valid UTF-8"))?;
    let result = client.run(
        WorkerTask::Render {
            spec: Box::new(spec.clone()),
            output_dir: output_text.to_owned(),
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

pub fn worker_providers(client: Arc<WorkerProcessClient>) -> Providers {
    Providers {
        renderer: Arc::new(WorkerSceneRenderer {
            client: Arc::clone(&client),
        }),
        media_probe: Arc::new(WorkerMediaProbeProvider {
            client: Arc::clone(&client),
        }),
        media_compose: Arc::new(WorkerMediaComposeProvider { client }),
        source_fetch: None,
    }
}

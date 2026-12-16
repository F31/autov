//! Host-side process-backed provider implementations. Each node invocation
//! starts one `autov-worker` process, assigns it to a kill-on-close Windows Job
//! Object, sends one bounded JSON request, and waits for one bounded response.
//! The worker process receives no database path or storage credentials.

use autov_contracts::capability::{
    MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult, RenderSpec,
    RenderedFrames,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::{
    CancelToken, MediaComposeProvider, MediaProbeProvider, Providers, Scene2DRenderer,
};
use autov_contracts::worker::{
    WorkerRequest, WorkerResponse, WorkerResult, WorkerTask, MAX_WORKER_REQUEST_BYTES,
    MAX_WORKER_RESPONSE_BYTES, WORKER_PROTOCOL_VERSION,
};
use autov_kernel::ProcessJob;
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
        })
    }

    pub fn with_timeout(worker_path: impl Into<PathBuf>, timeout: Duration) -> Self {
        Self {
            worker_path: worker_path.into(),
            timeout,
            args: Vec::new(),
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
        }
    }

    fn run(&self, task: WorkerTask, cancel: &CancelToken) -> CoreResult<WorkerResult> {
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
        let mut child = Command::new(&self.worker_path)
            .args(&self.args)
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
        let stdout_handle = thread::spawn(move || read_bounded(stdout, MAX_WORKER_RESPONSE_BYTES));
        let stderr_handle = thread::spawn(move || read_bounded(stderr, MAX_WORKER_STDERR_BYTES));
        let deadline = Instant::now() + self.timeout;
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
        let (stdout_bytes, stdout_overflow) = join_reader(stdout_handle)?;
        let (stderr_bytes, _) = join_reader(stderr_handle)?;
        if stdout_overflow {
            return Err(CoreError::new(
                ErrorCode::WorkerFailed,
                "worker response exceeded the protocol size limit",
            )
            .with_stage(WORKER_STAGE));
        }
        if !status.success() {
            let stderr = String::from_utf8_lossy(&stderr_bytes);
            return Err(CoreError::new(
                ErrorCode::WorkerFailed,
                format!("worker exited with status {status}: {stderr}"),
            )
            .with_stage(WORKER_STAGE));
        }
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
        let output_text = output_dir
            .to_str()
            .ok_or_else(|| protocol_error("worker output directory is not valid UTF-8"))?;
        let result = self.client.run(
            WorkerTask::Render {
                spec: Box::new(spec.clone()),
                output_dir: output_text.to_owned(),
            },
            cancel,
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
        let result = self.client.run(
            WorkerTask::Probe {
                request: request.clone(),
            },
            cancel,
        )?;
        match result {
            WorkerResult::Probed { result } => Ok(result),
            WorkerResult::Failed { error } => Err(error),
            _ => Err(protocol_error(
                "worker returned an unexpected result for media.probe",
            )),
        }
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
        let expected_path = request.output_path.clone();
        let result = self.client.run(
            WorkerTask::Compose {
                request: request.clone(),
            },
            cancel,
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

pub fn worker_providers_from_env() -> CoreResult<Providers> {
    let client = Arc::new(WorkerProcessClient::from_env()?);
    Ok(worker_providers(client))
}

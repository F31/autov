//! Single-request Worker process for M0 node execution.
//!
//! The worker receives one protocol request on stdin, uses only the providers
//! named by that request, emits periodic heartbeat lines while the provider
//! runs, and writes one final bounded JSON response to stdout. It never opens
//! the workspace database or any other storage authority.

use autov_contracts::error::{CoreError, ErrorCode};
use autov_contracts::ports::{
    CancelToken, MediaComposeProvider, MediaProbeProvider, Scene2DRenderer,
};
use autov_contracts::worker::{
    WorkerHeartbeat, WorkerRequest, WorkerResponse, WorkerResult, WorkerTask,
    MAX_WORKER_REQUEST_BYTES, WORKER_HEARTBEAT_INTERVAL_MS, WORKER_PROTOCOL_VERSION,
};
use autov_providers::{FfmpegMediaProvider, SkiaSceneRenderer};
use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("autov-worker: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = Vec::new();
    std::io::stdin()
        .lock()
        .take((MAX_WORKER_REQUEST_BYTES + 1) as u64)
        .read_to_end(&mut input)?;
    let result = if input.len() > MAX_WORKER_REQUEST_BYTES {
        WorkerResult::Failed {
            error: CoreError::new(
                ErrorCode::InvalidInput,
                "worker request exceeded the protocol size limit",
            ),
        }
    } else {
        match serde_json::from_slice::<WorkerRequest>(&input) {
            Ok(request) if request.protocol_version == WORKER_PROTOCOL_VERSION => {
                execute_with_heartbeat(request.task)
            }
            Ok(_) => WorkerResult::Failed {
                error: CoreError::new(
                    ErrorCode::ProtocolMismatch,
                    "worker protocol version is not supported",
                ),
            },
            Err(error) => WorkerResult::Failed {
                error: CoreError::new(
                    ErrorCode::InvalidInput,
                    format!("worker request is not valid protocol JSON: {error}"),
                ),
            },
        }
    };
    let response = WorkerResponse {
        protocol_version: WORKER_PROTOCOL_VERSION,
        result,
    };
    let bytes = serde_json::to_vec(&response)?;
    let mut stdout = std::io::stdout().lock();
    stdout.write_all(&bytes)?;
    stdout.write_all(b"\n")?;
    stdout.flush()?;
    Ok(())
}

fn execute_with_heartbeat(task: WorkerTask) -> WorkerResult {
    let heartbeat_bytes = serde_json::to_vec(&WorkerHeartbeat {
        protocol_version: WORKER_PROTOCOL_VERSION,
        heartbeat: true,
    })
    .ok();
    let (stop_sender, stop_receiver) = mpsc::channel::<()>();
    let heartbeat_thread = heartbeat_bytes.map(|bytes| {
        thread::spawn(move || loop {
            match stop_receiver.recv_timeout(heartbeat_interval()) {
                Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    let mut stdout = std::io::stdout().lock();
                    if stdout.write_all(&bytes).is_err()
                        || stdout.write_all(b"\n").is_err()
                        || stdout.flush().is_err()
                    {
                        break;
                    }
                }
            }
        })
    });
    let result = execute(task);
    drop(stop_sender);
    if let Some(thread) = heartbeat_thread {
        let _ = thread.join();
    }
    result
}

fn heartbeat_interval() -> Duration {
    std::env::var("AUTOV_WORKER_HEARTBEAT_INTERVAL_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|milliseconds| *milliseconds > 0)
        .map(Duration::from_millis)
        .unwrap_or_else(|| Duration::from_millis(WORKER_HEARTBEAT_INTERVAL_MS))
}

fn execute(task: WorkerTask) -> WorkerResult {
    match task {
        WorkerTask::Render { spec, output_dir } => {
            if output_dir.trim().is_empty() {
                return failed(ErrorCode::InvalidInput, "worker render output_dir is empty");
            }
            let renderer = SkiaSceneRenderer::new();
            match renderer.render_frames(&spec, Path::new(&output_dir), &CancelToken::new()) {
                Ok(frames) => WorkerResult::Rendered { frames },
                Err(error) => WorkerResult::Failed { error },
            }
        }
        WorkerTask::Probe { request } => match FfmpegMediaProvider::from_env() {
            Ok(provider) => match provider.probe(&request, &CancelToken::new()) {
                Ok(result) => WorkerResult::Probed { result },
                Err(error) => WorkerResult::Failed { error },
            },
            Err(error) => WorkerResult::Failed { error },
        },
        WorkerTask::Compose { request } => match FfmpegMediaProvider::from_env() {
            Ok(provider) => match provider.compose_frames(&request, &CancelToken::new()) {
                Ok(result) => WorkerResult::Composed { result },
                Err(error) => WorkerResult::Failed { error },
            },
            Err(error) => WorkerResult::Failed { error },
        },
    }
}

fn failed(code: ErrorCode, message: &str) -> WorkerResult {
    WorkerResult::Failed {
        error: CoreError::new(code, message),
    }
}

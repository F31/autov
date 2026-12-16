//! Single-request Worker process for M0 node execution.
//!
//! The worker receives one protocol request on stdin, uses only the providers
//! named by that request, and writes one bounded JSON response to stdout. It
//! never opens the workspace database or any other storage authority.

use autov_contracts::error::{CoreError, ErrorCode};
use autov_contracts::ports::{
    CancelToken, MediaComposeProvider, MediaProbeProvider, Scene2DRenderer,
};
use autov_contracts::worker::{
    WorkerRequest, WorkerResponse, WorkerResult, WorkerTask, MAX_WORKER_REQUEST_BYTES,
    WORKER_PROTOCOL_VERSION,
};
use autov_providers::{FfmpegMediaProvider, SkiaSceneRenderer};
use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;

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
                execute(request.task)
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
    stdout.flush()?;
    Ok(())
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

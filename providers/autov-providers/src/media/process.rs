//! Controlled child-process execution with bounded output capture and
//! cooperative cancellation.

use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::CancelToken;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use std::{ffi::OsString, io};

pub(crate) struct ProcessRequest<'a> {
    pub(crate) program: &'a Path,
    pub(crate) args: &'a [OsString],
    pub(crate) capture_stdout: bool,
    pub(crate) timeout: Option<Duration>,
    pub(crate) stdout_limit: usize,
    pub(crate) stderr_limit: usize,
    pub(crate) cancel: Option<&'a CancelToken>,
    pub(crate) stage: &'static str,
}

#[derive(Debug)]
pub(crate) struct ProcessOutput {
    pub(crate) status_code: Option<i32>,
    pub(crate) success: bool,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
    pub(crate) stdout_truncated: bool,
    pub(crate) stderr_truncated: bool,
}

struct Captured {
    bytes: Vec<u8>,
    truncated: bool,
}

const POLL_INTERVAL: Duration = Duration::from_millis(5);
const READ_CHUNK_BYTES: usize = 8 * 1024;

/// Runs a program with explicit arguments, never through a shell. The child's
/// stdin is closed, stdout is optional, stderr is always captured up to the
/// configured limit, and the child is killed when the cancel token fires or
/// the optional timeout expires.
pub(crate) fn run_process(request: &ProcessRequest<'_>) -> CoreResult<ProcessOutput> {
    if let Some(cancel) = request.cancel {
        if cancel.is_cancelled() {
            return Err(cancelled(request.stage));
        }
    }
    if !request.program.is_file() {
        return Err(CoreError::new(
            ErrorCode::UnsupportedCapability,
            format!(
                "executable {:?} does not exist or is not a file",
                request.program
            ),
        )
        .with_stage(request.stage)
        .with_suggestion(
            "configure an explicit executable path through the provider constructor or AUTOV_FFMPEG/AUTOV_FFPROBE",
        ));
    }

    let mut command = Command::new(request.program);
    command
        .args(request.args)
        .stdin(Stdio::null())
        .stdout(if request.capture_stdout {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| spawn_error(request.stage, request.program, &error))?;

    let stdout_handle = if request.capture_stdout {
        child
            .stdout
            .take()
            .map(|pipe| spawn_reader(pipe, request.stdout_limit))
    } else {
        None
    };
    let stderr_handle = child
        .stderr
        .take()
        .map(|pipe| spawn_reader(pipe, request.stderr_limit));

    let started = Instant::now();
    let mut was_cancelled = false;
    let mut timed_out = false;
    let status = loop {
        if let Some(cancel) = request.cancel {
            if cancel.is_cancelled() {
                was_cancelled = true;
                let _ = child.kill();
                break child.wait().map_err(|error| {
                    CoreError::new(
                        ErrorCode::Io,
                        format!("could not reap the cancelled child process: {error}"),
                    )
                    .with_stage(request.stage)
                })?;
            }
        }
        if let Some(timeout) = request.timeout {
            if started.elapsed() >= timeout {
                timed_out = true;
                let _ = child.kill();
                break child.wait().map_err(|error| {
                    CoreError::new(
                        ErrorCode::Io,
                        format!("could not reap the timed-out child process: {error}"),
                    )
                    .with_stage(request.stage)
                })?;
            }
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(POLL_INTERVAL),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CoreError::new(
                    ErrorCode::Io,
                    format!("could not observe the child process: {error}"),
                )
                .with_stage(request.stage));
            }
        }
    };

    let stdout = join_reader(stdout_handle, request.stage)?;
    let stderr = join_reader(stderr_handle, request.stage)?;
    if was_cancelled {
        return Err(cancelled(request.stage));
    }
    if timed_out {
        return Err(CoreError::new(
            ErrorCode::WorkerFailed,
            "child process exceeded its configured timeout",
        )
        .with_stage(request.stage)
        .with_details(serde_json::json!({
            "timeout_ms": request.timeout.map(|value| value.as_millis() as u64),
        }))
        .with_retryable(true));
    }

    Ok(ProcessOutput {
        status_code: status.code(),
        success: status.success(),
        stdout: stdout.bytes,
        stderr: stderr.bytes,
        stdout_truncated: stdout.truncated,
        stderr_truncated: stderr.truncated,
    })
}

fn spawn_reader<R: Read + Send + 'static>(
    mut reader: R,
    limit: usize,
) -> JoinHandle<io::Result<Captured>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let mut truncated = false;
        let mut buffer = [0_u8; READ_CHUNK_BYTES];
        loop {
            let read = reader.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            if bytes.len() < limit {
                let take = (limit - bytes.len()).min(read);
                bytes.extend_from_slice(&buffer[..take]);
                if take < read {
                    truncated = true;
                }
            } else {
                truncated = true;
            }
        }
        Ok(Captured { bytes, truncated })
    })
}

fn join_reader(
    handle: Option<JoinHandle<io::Result<Captured>>>,
    stage: &'static str,
) -> CoreResult<Captured> {
    match handle {
        None => Ok(Captured {
            bytes: Vec::new(),
            truncated: false,
        }),
        Some(handle) => match handle.join() {
            Ok(Ok(captured)) => Ok(captured),
            Ok(Err(error)) => Err(CoreError::new(
                ErrorCode::Io,
                format!("could not read child process output: {error}"),
            )
            .with_stage(stage)),
            Err(_) => Err(CoreError::new(
                ErrorCode::Internal,
                "child process output reader panicked",
            )
            .with_stage(stage)),
        },
    }
}

fn spawn_error(stage: &'static str, program: &Path, error: &io::Error) -> CoreError {
    match error.kind() {
        io::ErrorKind::NotFound => CoreError::new(
            ErrorCode::UnsupportedCapability,
            format!("executable {:?} could not be found: {error}", program),
        )
        .with_stage(stage)
        .with_suggestion("configure an explicit FFmpeg/ffprobe executable path"),
        io::ErrorKind::PermissionDenied => CoreError::new(
            ErrorCode::WorkerFailed,
            format!("executable {:?} could not be executed: {error}", program),
        )
        .with_stage(stage),
        _ => CoreError::new(
            ErrorCode::Io,
            format!("could not spawn executable {:?}: {error}", program),
        )
        .with_stage(stage),
    }
}

pub(crate) fn cancelled(stage: &str) -> CoreError {
    CoreError::new(ErrorCode::Cancelled, "operation was cancelled").with_stage(stage)
}

/// Returns the last `max_chars` characters of the lossy UTF-8 rendering of
/// `bytes`, safe for arbitrary (including non-UTF-8) process output.
pub(crate) fn tail_text(bytes: &[u8], max_chars: usize) -> String {
    let text = String::from_utf8_lossy(bytes);
    let count = text.chars().count();
    if count <= max_chars {
        return text.into_owned();
    }
    text.chars().skip(count - max_chars).collect()
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn cancellation_kills_a_running_child_process() {
        let Some(ping) = std::env::var_os("SystemRoot")
            .map(|root| PathBuf::from(root).join("System32").join("ping.exe"))
            .filter(|path| path.is_file())
        else {
            eprintln!("not_run: System32\\ping.exe is not available");
            return;
        };
        let args = vec![
            OsString::from("-n"),
            OsString::from("20"),
            OsString::from("127.0.0.1"),
        ];
        let token = CancelToken::new();
        let cancel_handle = {
            let token = token.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(100));
                token.cancel();
            })
        };
        let started = Instant::now();
        let result = run_process(&ProcessRequest {
            program: &ping,
            args: &args,
            capture_stdout: false,
            timeout: None,
            stdout_limit: 0,
            stderr_limit: 4096,
            cancel: Some(&token),
            stage: "test.cancel",
        });
        let elapsed = started.elapsed();
        cancel_handle.join().expect("cancel thread finishes");
        let error = result.expect_err("a cancelled child process must return Cancelled");
        assert_eq!(error.code, ErrorCode::Cancelled);
        assert!(
            elapsed < Duration::from_secs(5),
            "cancellation should kill the child promptly, took {elapsed:?}"
        );
    }
}

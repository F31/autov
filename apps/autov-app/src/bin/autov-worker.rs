//! Persistent Worker process for M0 node execution.
//!
//! The worker reads newline-delimited protocol requests on stdin until EOF,
//! uses only the providers named by each request, emits periodic heartbeat
//! lines while a provider runs, and writes one final bounded JSON response per
//! request. It never opens the workspace database or any other storage
//! authority.

use autov_contracts::content::{AssetRef, ContentHash};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::{
    CancelToken, MediaComposeProvider, MediaOpsProvider, MediaProbeProvider, Scene2DRenderer,
};
use autov_contracts::worker::{
    WorkerHeartbeat, WorkerInputHandle, WorkerRequest, WorkerResponse, WorkerResult, WorkerTask,
    MAX_WORKER_REQUEST_BYTES, WORKER_HEARTBEAT_INTERVAL_MS, WORKER_PROTOCOL_VERSION,
};
use autov_providers::{FfmpegMediaProvider, ImageResolver, SkiaSceneRenderer};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufRead, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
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
    let stdin = std::io::stdin();
    let mut reader = std::io::BufReader::new(stdin.lock());
    while let Some(input) = read_request_line(&mut reader, MAX_WORKER_REQUEST_BYTES)? {
        if input.is_empty() {
            continue;
        }
        let result = match serde_json::from_slice::<WorkerRequest>(&input) {
            Ok(request) if request.protocol_version == WORKER_PROTOCOL_VERSION => {
                let WorkerRequest {
                    input_handles,
                    task,
                    ..
                } = request;
                match resolve_worker_task(input_handles, task) {
                    Ok(task) => execute_with_heartbeat(task),
                    Err(error) => WorkerResult::Failed { error },
                }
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
    }
    Ok(())
}

fn read_request_line<R: BufRead>(reader: &mut R, limit: usize) -> std::io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    loop {
        let buffer = reader.fill_buf()?;
        if buffer.is_empty() {
            return Ok(if line.is_empty() { None } else { Some(line) });
        }
        let newline = buffer.iter().position(|byte| *byte == b'\n');
        let chunk_end = newline.unwrap_or(buffer.len());
        if line.len().saturating_add(chunk_end) > limit {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "worker request exceeded the protocol size limit",
            ));
        }
        line.extend_from_slice(&buffer[..chunk_end]);
        if let Some(position) = newline {
            reader.consume(position + 1);
            return Ok(Some(line));
        }
        let consumed = buffer.len();
        reader.consume(consumed);
    }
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

#[derive(Debug, Clone)]
enum ResolvedInput {
    File {
        path: PathBuf,
        content_hash: ContentHash,
        byte_len: u64,
    },
    Directory {
        path: PathBuf,
    },
}

fn handle_error(message: impl Into<String>) -> CoreError {
    CoreError::new(ErrorCode::WorkerFailed, message).with_stage("worker.input")
}

fn validate_handle_id(handle: &str) -> Result<(), CoreError> {
    if handle.is_empty() || handle.len() > 128 || handle.chars().any(char::is_control) {
        return Err(handle_error("worker input handle id is invalid"));
    }
    Ok(())
}

fn hash_file(path: &Path) -> Result<(ContentHash, u64), CoreError> {
    let mut file = File::open(path).map_err(|error| {
        handle_error(format!(
            "could not open worker input {}: {error}",
            path.display()
        ))
    })?;
    let mut hasher = Sha256::new();
    let mut byte_len = 0_u64;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|error| {
            handle_error(format!(
                "could not read worker input {}: {error}",
                path.display()
            ))
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        byte_len = byte_len
            .checked_add(read as u64)
            .ok_or_else(|| handle_error("worker input size overflow"))?;
    }
    let digest = hasher.finalize();
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut hex = String::with_capacity(64);
    for byte in digest {
        for nibble in [byte >> 4, byte & 0x0f] {
            hex.push(char::from(HEX[usize::from(nibble)]));
        }
    }
    let content_hash = ContentHash::new(hex)
        .map_err(|error| handle_error(format!("worker input hash is invalid: {error}")))?;
    Ok((content_hash, byte_len))
}

fn resolve_handle(handle: WorkerInputHandle) -> Result<(String, ResolvedInput), CoreError> {
    match handle {
        WorkerInputHandle::File {
            handle,
            path,
            content_hash,
            byte_len,
        } => {
            validate_handle_id(&handle)?;
            let input = Path::new(&path);
            if !input.is_absolute()
                || input
                    .components()
                    .any(|component| matches!(component, Component::ParentDir))
            {
                return Err(handle_error(format!(
                    "worker input handle {handle} path must be absolute and normalized"
                )));
            }
            let canonical = fs::canonicalize(input).map_err(|error| {
                handle_error(format!(
                    "worker input handle {handle} could not be resolved: {error}"
                ))
            })?;
            let metadata = fs::metadata(&canonical).map_err(|error| {
                handle_error(format!(
                    "worker input handle {handle} metadata failed: {error}"
                ))
            })?;
            if !metadata.is_file() {
                return Err(handle_error(format!(
                    "worker input handle {handle} is not a file"
                )));
            }
            let (actual_hash, actual_len) = hash_file(&canonical)?;
            if actual_hash != content_hash {
                return Err(handle_error(format!(
                    "worker input handle {handle} content hash does not match"
                )));
            }
            if byte_len.is_some_and(|expected| expected != actual_len) {
                return Err(handle_error(format!(
                    "worker input handle {handle} byte length does not match"
                )));
            }
            Ok((
                handle,
                ResolvedInput::File {
                    path: canonical,
                    content_hash: actual_hash,
                    byte_len: actual_len,
                },
            ))
        }
        WorkerInputHandle::Directory { handle, path } => {
            validate_handle_id(&handle)?;
            let input = Path::new(&path);
            if !input.is_absolute()
                || input
                    .components()
                    .any(|component| matches!(component, Component::ParentDir))
            {
                return Err(handle_error(format!(
                    "worker input handle {handle} path must be absolute and normalized"
                )));
            }
            let canonical = fs::canonicalize(input).map_err(|error| {
                handle_error(format!(
                    "worker input handle {handle} could not be resolved: {error}"
                ))
            })?;
            let metadata = fs::metadata(&canonical).map_err(|error| {
                handle_error(format!(
                    "worker input handle {handle} metadata failed: {error}"
                ))
            })?;
            if !metadata.is_dir() {
                return Err(handle_error(format!(
                    "worker input handle {handle} is not a directory"
                )));
            }
            Ok((handle, ResolvedInput::Directory { path: canonical }))
        }
    }
}

fn validate_output_path(path: &str, label: &str) -> Result<(), CoreError> {
    let path = Path::new(path);
    if !path.is_absolute()
        || path
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(handle_error(format!(
            "worker {label} must be an absolute normalized path"
        )));
    }
    Ok(())
}

fn resolve_worker_task(
    handles: Vec<WorkerInputHandle>,
    task: WorkerTask,
) -> Result<WorkerTask, CoreError> {
    let mut resolved = BTreeMap::new();
    for handle in handles {
        let (id, input) = resolve_handle(handle)?;
        if resolved.insert(id.clone(), input).is_some() {
            return Err(handle_error(format!("duplicate worker input handle {id}")));
        }
    }
    match task {
        WorkerTask::Probe { mut request } => {
            let handle_id = request.source.path.clone();
            let Some(ResolvedInput::File {
                path,
                content_hash,
                byte_len,
            }) = resolved.get(&handle_id)
            else {
                return Err(handle_error(format!(
                    "probe source handle {handle_id} is missing or is not a file"
                )));
            };
            if content_hash != &request.source.content_hash || *byte_len != request.source.byte_len
            {
                return Err(handle_error(format!(
                    "probe source handle {handle_id} does not match the request hash or length"
                )));
            }
            request.source.path = path.to_string_lossy().into_owned();
            Ok(WorkerTask::Probe { request })
        }
        WorkerTask::Render {
            mut spec,
            output_dir,
            mut images,
        } => {
            validate_output_path(&output_dir, "render output directory")?;
            for font in &mut spec.fonts {
                let handle_id = font.path.clone();
                let Some(ResolvedInput::File {
                    path, content_hash, ..
                }) = resolved.get(&handle_id)
                else {
                    return Err(handle_error(format!(
                        "render font handle {handle_id} is missing or is not a file"
                    )));
                };
                if content_hash != &font.sha256 {
                    return Err(handle_error(format!(
                        "render font handle {handle_id} does not match the declared font hash"
                    )));
                }
                font.path = path.to_string_lossy().into_owned();
            }
            for image in &mut images {
                let handle_id = image.path.clone();
                let Some(ResolvedInput::File {
                    path, content_hash, ..
                }) = resolved.get(&handle_id)
                else {
                    return Err(handle_error(format!(
                        "render image handle {handle_id} is missing or is not a file"
                    )));
                };
                if content_hash != &image.content_hash {
                    return Err(handle_error(format!(
                        "render image handle {handle_id} does not match the declared content hash"
                    )));
                }
                image.path = path.to_string_lossy().into_owned();
            }
            Ok(WorkerTask::Render {
                spec,
                output_dir,
                images,
            })
        }
        WorkerTask::Compose { mut request } => {
            validate_output_path(&request.output_path, "compose output path")?;
            let handle_id = request.frames_dir.clone();
            let Some(ResolvedInput::Directory { path }) = resolved.get(&handle_id) else {
                return Err(handle_error(format!(
                    "compose frames handle {handle_id} is missing or is not a directory"
                )));
            };
            request.frames_dir = path.to_string_lossy().into_owned();
            if let Some(handle_id) = request.audio_input_path.clone() {
                let Some(ResolvedInput::File { path, .. }) = resolved.get(&handle_id) else {
                    return Err(handle_error(format!(
                        "compose audio handle {handle_id} is missing or is not a file"
                    )));
                };
                request.audio_input_path = Some(path.to_string_lossy().into_owned());
            }
            for video in &mut request.video_inputs {
                let handle_id = video.path.clone();
                let Some(ResolvedInput::File {
                    path, content_hash, ..
                }) = resolved.get(&handle_id)
                else {
                    return Err(handle_error(format!(
                        "compose video handle {handle_id} is missing or is not a file"
                    )));
                };
                if content_hash != &video.content_hash {
                    return Err(handle_error(format!(
                        "compose video handle {handle_id} does not match the declared content hash"
                    )));
                }
                video.path = path.to_string_lossy().into_owned();
            }
            Ok(WorkerTask::Compose { request })
        }
        WorkerTask::MediaOp { mut request } => {
            if !request.output_target().is_empty() {
                validate_output_path(request.output_target(), "media op output path")?;
            }
            if let autov_contracts::media_ops::MediaOpRequest::Subtitle { request: subtitle } =
                &mut request
            {
                let handle_id = subtitle.font_path.clone();
                let Some(ResolvedInput::File { path, .. }) = resolved.get(&handle_id) else {
                    return Err(handle_error(format!(
                        "subtitle font handle {handle_id} is missing or is not a file"
                    )));
                };
                subtitle.font_path = path.to_string_lossy().into_owned();
            }
            for source in request.input_sources_mut() {
                let handle_id = source.path.clone();
                let Some(ResolvedInput::File {
                    path,
                    content_hash,
                    byte_len,
                }) = resolved.get(&handle_id)
                else {
                    return Err(handle_error(format!(
                        "media op input handle {handle_id} is missing or is not a file"
                    )));
                };
                if content_hash != &source.content_hash || *byte_len != source.byte_len {
                    return Err(handle_error(format!(
                        "media op input handle {handle_id} does not match the request hash or length"
                    )));
                }
                source.path = path.to_string_lossy().into_owned();
            }
            Ok(WorkerTask::MediaOp { request })
        }
    }
}

fn execute(task: WorkerTask) -> WorkerResult {
    match task {
        WorkerTask::Render {
            spec,
            output_dir,
            images,
        } => {
            if output_dir.trim().is_empty() {
                return failed(ErrorCode::InvalidInput, "worker render output_dir is empty");
            }
            let paths = images
                .into_iter()
                .map(|image| (image.content_hash, PathBuf::from(image.path)))
                .collect::<BTreeMap<_, _>>();
            let renderer = SkiaSceneRenderer::new()
                .with_image_resolver(Arc::new(ResolvedImageResolver { paths }));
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
        WorkerTask::MediaOp { request } => match FfmpegMediaProvider::from_env() {
            Ok(provider) => match provider.execute(&request, &CancelToken::new()) {
                Ok(result) => WorkerResult::MediaOp { result },
                Err(error) => WorkerResult::Failed { error },
            },
            Err(error) => WorkerResult::Failed { error },
        },
    }
}

struct ResolvedImageResolver {
    paths: BTreeMap<ContentHash, PathBuf>,
}

impl ImageResolver for ResolvedImageResolver {
    fn resolve_image(&self, asset: &AssetRef) -> CoreResult<PathBuf> {
        self.paths.get(&asset.content_hash).cloned().ok_or_else(|| {
            CoreError::new(
                ErrorCode::MissingInput,
                format!(
                    "worker render image asset {} ({}) was not provided as an input handle",
                    asset.asset_id,
                    asset.content_hash.as_str()
                ),
            )
            .with_stage("scene2d.image")
        })
    }
}

fn failed(code: ErrorCode, message: &str) -> WorkerResult {
    WorkerResult::Failed {
        error: CoreError::new(code, message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use autov_contracts::capability::{FileSource, MediaComposeRequest, MediaProbeRequest};
    use autov_contracts::time::Fps;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temporary_input(label: &str, bytes: &[u8]) -> (PathBuf, PathBuf) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!(
            "autov-worker-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create test input directory");
        let path = root.join("input.bin");
        fs::write(&path, bytes).expect("write test input");
        (root, path)
    }

    fn probe_task(handle: &str, hash: ContentHash, byte_len: u64) -> WorkerTask {
        WorkerTask::Probe {
            request: MediaProbeRequest {
                source: FileSource {
                    path: handle.to_owned(),
                    content_hash: hash,
                    byte_len,
                },
            },
        }
    }

    #[test]
    fn input_handles_resolve_and_verify_probe_source() {
        let bytes = b"worker input handle fixture";
        let (root, path) = temporary_input("probe-handle", bytes);
        let hash = ContentHash::from_bytes(bytes);
        let handle = WorkerInputHandle::File {
            handle: "input-source".to_owned(),
            path: path.to_string_lossy().into_owned(),
            content_hash: hash.clone(),
            byte_len: Some(bytes.len() as u64),
        };
        let resolved = resolve_worker_task(
            vec![handle],
            probe_task("input-source", hash, bytes.len() as u64),
        )
        .expect("valid probe handle");
        match resolved {
            WorkerTask::Probe { request } => {
                assert_eq!(
                    request.source.path,
                    fs::canonicalize(&path)
                        .expect("canonical input")
                        .to_string_lossy()
                );
            }
            other => panic!("unexpected resolved task: {other:?}"),
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn input_handles_reject_hash_mismatch_and_missing_handle() {
        let bytes = b"worker input handle mismatch";
        let (root, path) = temporary_input("mismatch-handle", bytes);
        let handle = WorkerInputHandle::File {
            handle: "input-source".to_owned(),
            path: path.to_string_lossy().into_owned(),
            content_hash: ContentHash::from_bytes(b"different bytes"),
            byte_len: Some(bytes.len() as u64),
        };
        let error = resolve_worker_task(
            vec![handle],
            probe_task(
                "input-source",
                ContentHash::from_bytes(bytes),
                bytes.len() as u64,
            ),
        )
        .expect_err("mismatched input hash must fail");
        assert_eq!(error.code, ErrorCode::WorkerFailed);
        let error = resolve_worker_task(
            Vec::new(),
            probe_task(
                "input-source",
                ContentHash::from_bytes(bytes),
                bytes.len() as u64,
            ),
        )
        .expect_err("missing input handle must fail");
        assert_eq!(error.code, ErrorCode::WorkerFailed);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn input_handles_resolve_directory_and_reject_relative_output() {
        let bytes = b"worker frame directory marker";
        let (root, path) = temporary_input("directory-handle", bytes);
        let frames = root.join("frames");
        fs::create_dir_all(&frames).expect("create frames");
        let request = MediaComposeRequest {
            frames_dir: "input-frames".to_owned(),
            frame_pattern: "frame_%06d.png".to_owned(),
            first_frame: 0,
            frame_count: 1,
            fps: Fps::new(30, 1).expect("fps"),
            width: 64,
            height: 64,
            output_path: root.join("output.mp4").to_string_lossy().into_owned(),
            video_codec: "libopenh264".to_owned(),

            mux_timing: None,

            audio_input_path: None,

            audio_gain_db: None,

            audio_mix_inputs: Vec::new(),

            audio_fade_in_samples: None,

            audio_fade_out_samples: None,

            audio_loudness_target_lufs: None,

            audio_true_peak_db: None,

            audio_lra_lu: None,
            video_inputs: Vec::new(),
        };
        let resolved = resolve_worker_task(
            vec![WorkerInputHandle::Directory {
                handle: "input-frames".to_owned(),
                path: frames.to_string_lossy().into_owned(),
            }],
            WorkerTask::Compose { request },
        )
        .expect("valid directory handle");
        match resolved {
            WorkerTask::Compose { request } => {
                assert_eq!(
                    request.frames_dir,
                    fs::canonicalize(&frames)
                        .expect("canonical frames")
                        .to_string_lossy()
                );
            }
            other => panic!("unexpected resolved task: {other:?}"),
        }
        let mut relative = MediaComposeRequest {
            frames_dir: "input-frames".to_owned(),
            frame_pattern: "frame_%06d.png".to_owned(),
            first_frame: 0,
            frame_count: 1,
            fps: Fps::new(30, 1).expect("fps"),
            width: 64,
            height: 64,
            output_path: "relative-output.mp4".to_owned(),
            video_codec: "libopenh264".to_owned(),

            mux_timing: None,

            audio_input_path: None,

            audio_gain_db: None,

            audio_mix_inputs: Vec::new(),

            audio_fade_in_samples: None,

            audio_fade_out_samples: None,

            audio_loudness_target_lufs: None,

            audio_true_peak_db: None,

            audio_lra_lu: None,
            video_inputs: Vec::new(),
        };
        relative.frames_dir = "input-frames".to_owned();
        let error = resolve_worker_task(
            vec![WorkerInputHandle::Directory {
                handle: "input-frames".to_owned(),
                path: frames.to_string_lossy().into_owned(),
            }],
            WorkerTask::Compose { request: relative },
        )
        .expect_err("relative output path must fail");
        assert_eq!(error.code, ErrorCode::WorkerFailed);
        let _ = fs::remove_file(path);
        let _ = fs::remove_dir_all(root);
    }
}

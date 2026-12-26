use super::{
    os_arg, probe,
    process::{cancelled, run_process, tail_text, ProcessRequest},
    FfmpegMediaProvider,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::media_decode::{MediaDecodeRequest, MediaDecodeResult};
use autov_contracts::ports::{CancelToken, MediaDecodeProvider};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

const DECODE_STAGE: &str = "media.decode";
const DECODE_STDERR_LIMIT: usize = 64 * 1024;
const DECODE_ERROR_TAIL_CHARS: usize = 4096;
const FRAME_PATTERN: &str = "frame_%06d.png";

impl MediaDecodeProvider for FfmpegMediaProvider {
    fn decode_frames(
        &self,
        request: &MediaDecodeRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaDecodeResult> {
        if cancel.is_cancelled() {
            return Err(cancelled(DECODE_STAGE));
        }
        request.fps.validate()?;
        if request.output_dir.trim().is_empty() {
            return Err(
                CoreError::validation("output_dir must not be empty").with_stage(DECODE_STAGE)
            );
        }
        let source = probe::probe(&self.ffprobe, &request.source, cancel)?;
        if !source.has_video {
            return Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                "decode requires a video stream",
            )
            .with_stage(DECODE_STAGE));
        }
        let width = source.width.ok_or_else(|| {
            CoreError::new(
                ErrorCode::UnsupportedOperation,
                "decode source width is unknown",
            )
            .with_stage(DECODE_STAGE)
        })?;
        let height = source.height.ok_or_else(|| {
            CoreError::new(
                ErrorCode::UnsupportedOperation,
                "decode source height is unknown",
            )
            .with_stage(DECODE_STAGE)
        })?;
        if request.width == Some(0) || request.height == Some(0) {
            return Err(CoreError::validation(
                "decode width/height must be positive when specified",
            )
            .with_stage(DECODE_STAGE));
        }
        match (request.start_ms, request.end_ms) {
            (Some(start), Some(end)) if start < end => {}
            (Some(_), Some(_)) => {
                return Err(
                    CoreError::validation("decode time window must have start_ms < end_ms")
                        .with_stage(DECODE_STAGE),
                )
            }
            (Some(_), None) | (None, Some(_)) => {
                return Err(CoreError::validation(
                    "decode start_ms and end_ms must be provided together",
                )
                .with_stage(DECODE_STAGE))
            }
            (None, None) => {}
        }
        if let (Some(_), Some(end)) = (request.start_ms, request.end_ms) {
            if end > source.duration_ms {
                return Err(
                    CoreError::validation("decode time window exceeds source duration")
                        .with_stage(DECODE_STAGE),
                );
            }
        }
        let source_width = width;
        let source_height = height;
        let (output_width, output_height) = match (request.width, request.height) {
            (Some(width), Some(height)) => (width, height),
            (Some(width), None) => {
                let scaled = (u64::from(source_height) * u64::from(width)
                    + u64::from(source_width) / 2)
                    / u64::from(source_width);
                (width, u32::try_from(scaled.max(1)).unwrap_or(u32::MAX))
            }
            (None, Some(height)) => {
                let scaled = (u64::from(source_width) * u64::from(height)
                    + u64::from(source_height) / 2)
                    / u64::from(source_height);
                (u32::try_from(scaled.max(1)).unwrap_or(u32::MAX), height)
            }
            (None, None) => (source_width, source_height),
        };
        let output_dir = PathBuf::from(&request.output_dir);
        let output_name = output_dir.file_name().ok_or_else(|| {
            CoreError::validation("output_dir must name a directory").with_stage(DECODE_STAGE)
        })?;
        let parent = output_dir
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!("could not create decode parent directory: {error}"),
            )
            .with_stage(DECODE_STAGE)
        })?;
        let absolute_output = fs::canonicalize(parent)
            .map_err(|error| {
                CoreError::new(
                    ErrorCode::Io,
                    format!("could not resolve decode parent directory: {error}"),
                )
                .with_stage(DECODE_STAGE)
            })?
            .join(output_name);
        let mut staging_name = OsString::from(".autov-partial-decode-");
        staging_name.push(output_name);
        staging_name.push(format!("-{}", std::process::id()));
        let staging = absolute_output
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(staging_name);
        if staging.exists() {
            fs::remove_dir_all(&staging).map_err(|error| {
                CoreError::new(
                    ErrorCode::Io,
                    format!("could not clear decode staging directory: {error}"),
                )
                .with_stage(DECODE_STAGE)
            })?;
        }
        fs::create_dir_all(&staging).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!("could not create decode staging directory: {error}"),
            )
            .with_stage(DECODE_STAGE)
        })?;
        let pattern_path = staging.join(FRAME_PATTERN);
        let fps = format!("{}/{}", request.fps.num, request.fps.den);
        let video_filter = if (output_width, output_height) == (source_width, source_height) {
            format!("fps={fps}")
        } else {
            format!("fps={fps},scale={output_width}:{output_height}")
        };
        let mut args = vec![
            os_arg("-nostdin"),
            os_arg("-y"),
            os_arg("-hide_banner"),
            os_arg("-loglevel"),
            os_arg("error"),
            os_arg("-i"),
            os_arg(&request.source.path),
        ];
        if let (Some(start), Some(end)) = (request.start_ms, request.end_ms) {
            args.extend([
                os_arg("-ss"),
                os_arg(&format!("{:.9}", start as f64 / 1000.0)),
                os_arg("-t"),
                os_arg(&format!("{:.9}", (end - start) as f64 / 1000.0)),
            ]);
        }
        args.extend([
            os_arg("-map"),
            os_arg("0:v:0"),
            os_arg("-an"),
            os_arg("-vf"),
            os_arg(&video_filter),
            os_arg("-c:v"),
            os_arg("png"),
            os_arg("-start_number"),
            os_arg("0"),
            os_arg("-f"),
            os_arg("image2"),
            os_arg(pattern_path.as_os_str()),
        ]);
        let output = match run_process(&ProcessRequest {
            program: &self.ffmpeg,
            args: &args,
            capture_stdout: false,
            timeout: None,
            stdout_limit: 0,
            stderr_limit: DECODE_STDERR_LIMIT,
            cancel: Some(cancel),
            stage: DECODE_STAGE,
        }) {
            Ok(output) => output,
            Err(error) => {
                let _ = fs::remove_dir_all(&staging);
                return Err(error);
            }
        };
        if !output.success {
            let _ = fs::remove_dir_all(&staging);
            return Err(CoreError::new(
                ErrorCode::WorkerFailed,
                format!(
                    "FFmpeg failed to decode frames (exit code {:?})",
                    output.status_code
                ),
            )
            .with_stage(DECODE_STAGE)
            .with_details(serde_json::json!({
                "stderr": tail_text(&output.stderr, DECODE_ERROR_TAIL_CHARS),
            })));
        }
        let mut frame_count = 0_u32;
        for entry in fs::read_dir(&staging).map_err(|error| {
            CoreError::new(
                ErrorCode::WorkerFailed,
                format!("could not list decoded frame files: {error}"),
            )
            .with_stage(DECODE_STAGE)
        })? {
            let entry = entry.map_err(|error| {
                CoreError::new(
                    ErrorCode::WorkerFailed,
                    format!("could not inspect decoded frame entry: {error}"),
                )
                .with_stage(DECODE_STAGE)
            })?;
            let name = entry.file_name();
            if name.to_string_lossy().ends_with(".png") {
                frame_count = frame_count.saturating_add(1);
            }
        }
        if frame_count == 0 {
            let _ = fs::remove_dir_all(&staging);
            return Err(CoreError::new(
                ErrorCode::WorkerFailed,
                "FFmpeg produced no decoded frames",
            )
            .with_stage(DECODE_STAGE));
        }
        if absolute_output.exists() {
            fs::remove_dir_all(&absolute_output).map_err(|error| {
                CoreError::new(
                    ErrorCode::Io,
                    format!("could not replace decoded frame directory: {error}"),
                )
                .with_stage(DECODE_STAGE)
            })?;
        }
        fs::rename(&staging, &absolute_output).map_err(|error| {
            let _ = fs::remove_dir_all(&staging);
            CoreError::new(
                ErrorCode::Io,
                format!("could not move decoded frames into place: {error}"),
            )
            .with_stage(DECODE_STAGE)
        })?;
        Ok(MediaDecodeResult {
            output_dir: request.output_dir.clone(),
            frame_pattern: FRAME_PATTERN.to_owned(),
            frame_count,
            fps: request.fps,
            width: output_width,
            height: output_height,
        })
    }
}

use super::{
    os_arg, probe,
    process::{cancelled, run_process, tail_text, ProcessRequest},
    FfmpegMediaProvider, APPROVED_VIDEO_ENCODER,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::media_overlay::{MediaOverlayRequest, MediaOverlayResult};
use autov_contracts::ports::{CancelToken, MediaOverlayProvider};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

const OVERLAY_STAGE: &str = "media.overlay";
const OVERLAY_STDERR_LIMIT: usize = 64 * 1024;
const OVERLAY_ERROR_TAIL_CHARS: usize = 4096;
const VIDEO_BITRATE: &str = "2M";

impl MediaOverlayProvider for FfmpegMediaProvider {
    fn overlay_image(
        &self,
        request: &MediaOverlayRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaOverlayResult> {
        if cancel.is_cancelled() {
            return Err(cancelled(OVERLAY_STAGE));
        }
        request.fps.validate()?;
        if request.video_codec != APPROVED_VIDEO_ENCODER {
            return Err(CoreError::new(
                ErrorCode::UnsupportedCapability,
                format!(
                    "video_codec {:?} is not an approved encoder; only {:?} is supported",
                    request.video_codec, APPROVED_VIDEO_ENCODER
                ),
            )
            .with_stage(OVERLAY_STAGE));
        }
        if request.output_path.trim().is_empty() {
            return Err(
                CoreError::validation("output_path must not be empty").with_stage(OVERLAY_STAGE)
            );
        }
        if request.overlay_width_px == 0 {
            return Err(CoreError::validation("overlay_width_px must be positive")
                .with_stage(OVERLAY_STAGE));
        }
        if request.opacity_percent.is_some_and(|opacity| opacity > 100) {
            return Err(
                CoreError::validation("opacity_percent must be between 0 and 100")
                    .with_stage(OVERLAY_STAGE),
            );
        }
        match (request.start_ms, request.end_ms) {
            (Some(start), Some(end)) if start < end => {}
            (Some(_), Some(_)) => {
                return Err(CoreError::validation(
                    "overlay time window must have start_ms < end_ms",
                )
                .with_stage(OVERLAY_STAGE))
            }
            (Some(_), None) | (None, Some(_)) => {
                return Err(CoreError::validation(
                    "overlay start_ms and end_ms must be provided together",
                )
                .with_stage(OVERLAY_STAGE))
            }
            (None, None) => {}
        }
        let source = probe::probe(&self.ffprobe, &request.source, cancel)?;
        if !source.has_video {
            return Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                "overlay requires a video source",
            )
            .with_stage(OVERLAY_STAGE));
        }
        if request.preserve_audio && !source.has_audio {
            return Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                "preserve_audio requested but the overlay source has no audio stream",
            )
            .with_stage(OVERLAY_STAGE));
        }
        let overlay = probe::probe(&self.ffprobe, &request.overlay, cancel)?;
        let overlay_width = overlay.width.ok_or_else(|| {
            CoreError::new(
                ErrorCode::UnsupportedOperation,
                "overlay image width is unknown",
            )
            .with_stage(OVERLAY_STAGE)
        })?;
        let overlay_height = overlay.height.ok_or_else(|| {
            CoreError::new(
                ErrorCode::UnsupportedOperation,
                "overlay image height is unknown",
            )
            .with_stage(OVERLAY_STAGE)
        })?;
        if !overlay.has_video || overlay_width == 0 || overlay_height == 0 {
            return Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                "overlay must decode as an image with positive dimensions",
            )
            .with_stage(OVERLAY_STAGE));
        }
        let scaled_height = (u64::from(overlay_height) * u64::from(request.overlay_width_px)
            + u64::from(overlay_width) / 2)
            / u64::from(overlay_width);
        let scaled_height = u32::try_from(scaled_height.max(1)).unwrap_or(u32::MAX);
        let source_width = source.width.unwrap_or(0);
        let source_height = source.height.unwrap_or(0);
        if u64::from(request.x_px) + u64::from(request.overlay_width_px) > u64::from(source_width)
            || u64::from(request.y_px) + u64::from(scaled_height) > u64::from(source_height)
        {
            return Err(CoreError::validation(
                "overlay placement exceeds the source frame safe bounds",
            )
            .with_stage(OVERLAY_STAGE));
        }
        if let (Some(_), Some(end)) = (request.start_ms, request.end_ms) {
            if end > source.duration_ms {
                return Err(
                    CoreError::validation("overlay time window exceeds source duration")
                        .with_stage(OVERLAY_STAGE),
                );
            }
        }
        let output_path = PathBuf::from(&request.output_path);
        let output_name = output_path.file_name().ok_or_else(|| {
            CoreError::validation("output_path must name a file").with_stage(OVERLAY_STAGE)
        })?;
        let parent = output_path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!("could not create output directory: {error}"),
            )
            .with_stage(OVERLAY_STAGE)
        })?;
        let absolute_output = fs::canonicalize(parent)
            .map_err(|error| {
                CoreError::new(
                    ErrorCode::Io,
                    format!("could not resolve output directory: {error}"),
                )
                .with_stage(OVERLAY_STAGE)
            })?
            .join(output_name);
        let mut temp_name = OsString::from(".autov-partial-overlay-");
        temp_name.push(output_name);
        temp_name.push(format!("-{}.mp4", std::process::id()));
        let temp_path = absolute_output
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(temp_name);
        let mut graph = format!("[1:v:0]scale={}:-1", request.overlay_width_px);
        if let Some(opacity) = request.opacity_percent.filter(|value| *value < 100) {
            graph.push_str(&format!(
                ",format=rgba,colorchannelmixer=aa={:.3}",
                opacity as f64 / 100.0
            ));
        }
        graph.push_str(&format!(
            "[ov];[0:v:0][ov]overlay=x={}:y={}",
            request.x_px, request.y_px
        ));
        if let (Some(start), Some(end)) = (request.start_ms, request.end_ms) {
            graph.push_str(&format!(
                ":enable='between(t,{:.3},{:.3})'",
                start as f64 / 1000.0,
                end as f64 / 1000.0
            ));
        }
        graph.push_str("[vout]");
        let fps = format!("{}/{}", request.fps.num, request.fps.den);
        let mut args = vec![
            os_arg("-nostdin"),
            os_arg("-y"),
            os_arg("-hide_banner"),
            os_arg("-loglevel"),
            os_arg("error"),
            os_arg("-i"),
            os_arg(&request.source.path),
            os_arg("-i"),
            os_arg(&request.overlay.path),
            os_arg("-filter_complex"),
            os_arg(graph),
            os_arg("-map"),
            os_arg("[vout]"),
        ];
        if request.preserve_audio {
            args.extend([
                os_arg("-map"),
                os_arg("0:a:0?"),
                os_arg("-c:a"),
                os_arg("copy"),
            ]);
        } else {
            args.push(os_arg("-an"));
        }
        args.extend([
            os_arg("-c:v"),
            os_arg(APPROVED_VIDEO_ENCODER),
            os_arg("-b:v"),
            os_arg(VIDEO_BITRATE),
            os_arg("-pix_fmt"),
            os_arg("yuv420p"),
            os_arg("-fps_mode"),
            os_arg("cfr"),
            os_arg("-r"),
            os_arg(&fps),
            os_arg("-f"),
            os_arg("mp4"),
            os_arg(temp_path.as_os_str()),
        ]);
        let output = match run_process(&ProcessRequest {
            program: &self.ffmpeg,
            args: &args,
            capture_stdout: false,
            timeout: None,
            stdout_limit: 0,
            stderr_limit: OVERLAY_STDERR_LIMIT,
            cancel: Some(cancel),
            stage: OVERLAY_STAGE,
        }) {
            Ok(output) => output,
            Err(error) => {
                let _ = fs::remove_file(&temp_path);
                return Err(error);
            }
        };
        if !output.success {
            let _ = fs::remove_file(&temp_path);
            return Err(CoreError::new(
                ErrorCode::WorkerFailed,
                format!(
                    "FFmpeg failed to overlay the image (exit code {:?})",
                    output.status_code
                ),
            )
            .with_stage(OVERLAY_STAGE)
            .with_details(serde_json::json!({
                "stderr": tail_text(&output.stderr, OVERLAY_ERROR_TAIL_CHARS),
            })));
        }
        let metadata = fs::metadata(&temp_path).map_err(|error| {
            CoreError::new(
                ErrorCode::WorkerFailed,
                format!("FFmpeg reported success but produced no overlay output: {error}"),
            )
            .with_stage(OVERLAY_STAGE)
        })?;
        if !metadata.is_file() || metadata.len() == 0 {
            let _ = fs::remove_file(&temp_path);
            return Err(CoreError::new(
                ErrorCode::WorkerFailed,
                "FFmpeg produced an empty overlay output",
            )
            .with_stage(OVERLAY_STAGE));
        }
        if absolute_output.exists() {
            fs::remove_file(&absolute_output).map_err(|error| {
                CoreError::new(ErrorCode::Io, format!("could not replace output: {error}"))
                    .with_stage(OVERLAY_STAGE)
            })?;
        }
        fs::rename(&temp_path, &absolute_output).map_err(|error| {
            let _ = fs::remove_file(&temp_path);
            CoreError::new(
                ErrorCode::Io,
                format!("could not move overlay output: {error}"),
            )
            .with_stage(OVERLAY_STAGE)
        })?;
        Ok(MediaOverlayResult {
            output_path: request.output_path.clone(),
            media_type: "video/mp4".to_owned(),
            overlay_width_px: request.overlay_width_px,
            x_px: request.x_px,
            y_px: request.y_px,
        })
    }
}

use super::{
    os_arg, probe,
    process::{cancelled, run_process, tail_text, ProcessRequest},
    FfmpegMediaProvider, APPROVED_VIDEO_ENCODER,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::media_subtitle::{MediaSubtitleRequest, MediaSubtitleResult};
use autov_contracts::ports::{CancelToken, MediaSubtitleProvider};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

const SUBTITLE_STAGE: &str = "media.subtitle";
const SUBTITLE_STDERR_LIMIT: usize = 64 * 1024;
const SUBTITLE_ERROR_TAIL_CHARS: usize = 4096;
const VIDEO_BITRATE: &str = "2M";

fn validate_cue_text(text: &str) -> CoreResult<()> {
    if text.trim().is_empty() {
        return Err(
            CoreError::validation("subtitle cue text must not be empty").with_stage(SUBTITLE_STAGE)
        );
    }
    if text.contains('\0') {
        return Err(
            CoreError::validation("subtitle cue text must not contain NUL")
                .with_stage(SUBTITLE_STAGE),
        );
    }
    Ok(())
}

impl MediaSubtitleProvider for FfmpegMediaProvider {
    fn render_subtitles(
        &self,
        request: &MediaSubtitleRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaSubtitleResult> {
        if cancel.is_cancelled() {
            return Err(cancelled(SUBTITLE_STAGE));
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
            .with_stage(SUBTITLE_STAGE));
        }
        if request.output_path.trim().is_empty() {
            return Err(
                CoreError::validation("output_path must not be empty").with_stage(SUBTITLE_STAGE)
            );
        }
        if request.font_size_px == 0 {
            return Err(
                CoreError::validation("font_size_px must be positive").with_stage(SUBTITLE_STAGE)
            );
        }
        if request.cues.is_empty() {
            return Err(CoreError::validation("subtitles require at least one cue")
                .with_stage(SUBTITLE_STAGE));
        }
        for (index, cue) in request.cues.iter().enumerate() {
            if cue.start_ms >= cue.end_ms {
                return Err(
                    CoreError::validation("subtitle cue must have start_ms < end_ms")
                        .with_stage(SUBTITLE_STAGE),
                );
            }
            validate_cue_text(&cue.text)?;
            if let Some(previous) = index.checked_sub(1).and_then(|i| request.cues.get(i)) {
                if cue.start_ms < previous.end_ms {
                    return Err(CoreError::validation(
                        "subtitle cues must not overlap and must be ordered",
                    )
                    .with_stage(SUBTITLE_STAGE));
                }
            }
        }
        if !Path::new(&request.font_path).is_file() {
            return Err(
                CoreError::validation("font_path must point to an existing font file")
                    .with_stage(SUBTITLE_STAGE),
            );
        }
        let source = probe::probe(&self.ffprobe, &request.source, cancel)?;
        if !source.has_video {
            return Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                "subtitle rendering requires a video stream",
            )
            .with_stage(SUBTITLE_STAGE));
        }
        if request.preserve_audio && !source.has_audio {
            return Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                "preserve_audio requested but the subtitle source has no audio stream",
            )
            .with_stage(SUBTITLE_STAGE));
        }
        if let Some(width) = source.width {
            if u64::from(request.font_size_px) > u64::from(width) * 4 {
                return Err(
                    CoreError::validation("font_size_px is outside the source safe area")
                        .with_stage(SUBTITLE_STAGE),
                );
            }
        }
        let height = source.height.ok_or_else(|| {
            CoreError::new(
                ErrorCode::UnsupportedOperation,
                "subtitle source height unknown",
            )
            .with_stage(SUBTITLE_STAGE)
        })?;
        if u64::from(request.font_size_px) + u64::from(request.safe_bottom_margin_px)
            > u64::from(height)
        {
            return Err(CoreError::validation(
                "font size plus bottom safe margin exceeds source height",
            )
            .with_stage(SUBTITLE_STAGE));
        }
        let duration_ms = source.duration_ms;
        for cue in &request.cues {
            if cue.end_ms > duration_ms {
                return Err(
                    CoreError::validation("subtitle cue exceeds source duration")
                        .with_stage(SUBTITLE_STAGE),
                );
            }
        }
        let output_path = PathBuf::from(&request.output_path);
        let output_name = output_path.file_name().ok_or_else(|| {
            CoreError::validation("output_path must name a file").with_stage(SUBTITLE_STAGE)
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
            .with_stage(SUBTITLE_STAGE)
        })?;
        let absolute_output = fs::canonicalize(parent)
            .map_err(|error| {
                CoreError::new(
                    ErrorCode::Io,
                    format!("could not resolve output directory: {error}"),
                )
                .with_stage(SUBTITLE_STAGE)
            })?
            .join(output_name);
        let mut temp_name = OsString::from(".autov-partial-subtitle-");
        temp_name.push(output_name);
        temp_name.push(format!("-{}.mp4", std::process::id()));
        let temp_path = absolute_output
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(temp_name);
        let font_path = request.font_path.replace('\\', "/").replace(':', "\\:");
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        let text_dir =
            std::env::temp_dir().join(format!("autov-subtitle-{}-{unique}", std::process::id()));
        fs::create_dir_all(&text_dir).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!("could not create subtitle text staging directory: {error}"),
            )
            .with_stage(SUBTITLE_STAGE)
        })?;
        let mut text_files = Vec::with_capacity(request.cues.len());
        for (index, cue) in request.cues.iter().enumerate() {
            let path = text_dir.join(format!("cue-{index}.txt"));
            if let Err(error) = fs::write(&path, &cue.text) {
                let _ = fs::remove_dir_all(&text_dir);
                return Err(CoreError::new(
                    ErrorCode::Io,
                    format!("could not write subtitle cue text: {error}"),
                )
                .with_stage(SUBTITLE_STAGE));
            }
            text_files.push(path);
        }
        let filters = request
            .cues
            .iter()
            .zip(text_files.iter())
            .map(|(cue, text_file)| {
                let text_path = text_file
                    .to_string_lossy()
                    .replace('\\', "/")
                    .replace(':', "\\:");
                format!(
                    "drawtext=fontfile='{font_path}':textfile='{text_path}':expansion=none:fontsize={}:fontcolor=white:borderw=2:bordercolor=black:x=(w-text_w)/2:y=h-text_h-{}:enable='between(t,{:.3},{:.3})'",
                    request.font_size_px,
                    request.safe_bottom_margin_px,
                    cue.start_ms as f64 / 1000.0,
                    cue.end_ms as f64 / 1000.0
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let fps = format!("{}/{}", request.fps.num, request.fps.den);
        let mut args = vec![
            os_arg("-nostdin"),
            os_arg("-y"),
            os_arg("-hide_banner"),
            os_arg("-loglevel"),
            os_arg("error"),
            os_arg("-i"),
            os_arg(&request.source.path),
            os_arg("-vf"),
            os_arg(filters),
        ];
        if request.preserve_audio {
            args.extend([
                os_arg("-map"),
                os_arg("0:v:0"),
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
        let process_result = run_process(&ProcessRequest {
            program: &self.ffmpeg,
            args: &args,
            capture_stdout: false,
            timeout: None,
            stdout_limit: 0,
            stderr_limit: SUBTITLE_STDERR_LIMIT,
            cancel: Some(cancel),
            stage: SUBTITLE_STAGE,
        });
        let _ = fs::remove_dir_all(&text_dir);
        let output = match process_result {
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
                    "FFmpeg failed to render subtitles (exit code {:?})",
                    output.status_code
                ),
            )
            .with_stage(SUBTITLE_STAGE)
            .with_details(serde_json::json!({
                "stderr": tail_text(&output.stderr, SUBTITLE_ERROR_TAIL_CHARS),
            })));
        }
        let metadata = fs::metadata(&temp_path).map_err(|error| {
            CoreError::new(
                ErrorCode::WorkerFailed,
                format!("FFmpeg reported success but produced no subtitle output: {error}"),
            )
            .with_stage(SUBTITLE_STAGE)
        })?;
        if !metadata.is_file() || metadata.len() == 0 {
            let _ = fs::remove_file(&temp_path);
            return Err(CoreError::new(
                ErrorCode::WorkerFailed,
                "FFmpeg produced an empty subtitle output",
            )
            .with_stage(SUBTITLE_STAGE));
        }
        if absolute_output.exists() {
            fs::remove_file(&absolute_output).map_err(|error| {
                CoreError::new(ErrorCode::Io, format!("could not replace output: {error}"))
                    .with_stage(SUBTITLE_STAGE)
            })?;
        }
        fs::rename(&temp_path, &absolute_output).map_err(|error| {
            let _ = fs::remove_file(&temp_path);
            CoreError::new(
                ErrorCode::Io,
                format!("could not move subtitle output: {error}"),
            )
            .with_stage(SUBTITLE_STAGE)
        })?;
        Ok(MediaSubtitleResult {
            output_path: request.output_path.clone(),
            media_type: "video/mp4".to_owned(),
            cue_count: request.cues.len() as u32,
        })
    }
}

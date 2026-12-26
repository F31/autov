use super::{
    os_arg, probe,
    process::{cancelled, run_process, tail_text, ProcessRequest},
    FfmpegMediaProvider, APPROVED_VIDEO_ENCODER,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::media_transition::{
    MediaTransitionKind, MediaTransitionRequest, MediaTransitionResult,
};
use autov_contracts::ports::{CancelToken, MediaTransitionProvider};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

const TRANSITION_STAGE: &str = "media.transition";
const TRANSITION_STDERR_LIMIT: usize = 64 * 1024;
const TRANSITION_ERROR_TAIL_CHARS: usize = 4096;
const VIDEO_BITRATE: &str = "2M";

impl MediaTransitionProvider for FfmpegMediaProvider {
    fn transition_videos(
        &self,
        request: &MediaTransitionRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaTransitionResult> {
        if cancel.is_cancelled() {
            return Err(cancelled(TRANSITION_STAGE));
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
            .with_stage(TRANSITION_STAGE));
        }
        if request.output_path.trim().is_empty() {
            return Err(
                CoreError::validation("output_path must not be empty").with_stage(TRANSITION_STAGE)
            );
        }
        let duration_seconds = request.duration.seconds_f64();
        if duration_seconds <= 0.0 {
            return Err(
                CoreError::validation("transition duration must be positive")
                    .with_stage(TRANSITION_STAGE),
            );
        }
        let first = probe::probe(&self.ffprobe, &request.first, cancel)?;
        let second = probe::probe(&self.ffprobe, &request.second, cancel)?;
        if !first.has_video || !second.has_video {
            return Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                "transition requires both sources to contain a video stream",
            )
            .with_stage(TRANSITION_STAGE));
        }
        if first.width != second.width || first.height != second.height {
            return Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                "transition sources must share dimensions",
            )
            .with_stage(TRANSITION_STAGE));
        }
        if first.frame_rate != Some(request.fps) || second.frame_rate != Some(request.fps) {
            return Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                "transition sources must match the target frame rate",
            )
            .with_stage(TRANSITION_STAGE));
        }
        let mut expected_sample_rate = None;
        if request.preserve_audio {
            for source in [&first, &second] {
                if !source.has_audio {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedOperation,
                        "audio transition requires both sources to contain an audio stream",
                    )
                    .with_stage(TRANSITION_STAGE));
                }
            }
            let first_rate = first.sample_rate.ok_or_else(|| {
                CoreError::new(
                    ErrorCode::UnsupportedOperation,
                    "first transition source sample_rate is unknown",
                )
                .with_stage(TRANSITION_STAGE)
            })?;
            let second_rate = second.sample_rate.ok_or_else(|| {
                CoreError::new(
                    ErrorCode::UnsupportedOperation,
                    "second transition source sample_rate is unknown",
                )
                .with_stage(TRANSITION_STAGE)
            })?;
            if first_rate != second_rate {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedOperation,
                    "audio transition sources must share a sample rate",
                )
                .with_stage(TRANSITION_STAGE));
            }
            expected_sample_rate = Some(first_rate);
        }
        let first_ms = first.duration_ms;
        let second_ms = second.duration_ms;
        if duration_seconds * 1000.0 >= first_ms as f64
            || duration_seconds * 1000.0 >= second_ms as f64
        {
            return Err(CoreError::validation(
                "transition duration must be shorter than both source durations",
            )
            .with_stage(TRANSITION_STAGE));
        }
        let offset_seconds = first_ms as f64 / 1000.0 - duration_seconds;
        if offset_seconds < 0.0 {
            return Err(
                CoreError::validation("transition offset is negative").with_stage(TRANSITION_STAGE)
            );
        }
        let output_path = PathBuf::from(&request.output_path);
        let output_name = output_path.file_name().ok_or_else(|| {
            CoreError::validation("output_path must name a file").with_stage(TRANSITION_STAGE)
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
            .with_stage(TRANSITION_STAGE)
        })?;
        let absolute_output = fs::canonicalize(parent)
            .map_err(|error| {
                CoreError::new(
                    ErrorCode::Io,
                    format!("could not resolve output directory: {error}"),
                )
                .with_stage(TRANSITION_STAGE)
            })?
            .join(output_name);
        let mut temp_name = OsString::from(".autov-partial-transition-");
        temp_name.push(output_name);
        temp_name.push(format!("-{}.mp4", std::process::id()));
        let temp_path = absolute_output
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(temp_name);
        let transition_name = match request.kind {
            MediaTransitionKind::Fade => "fade",
            MediaTransitionKind::Dissolve => "dissolve",
            MediaTransitionKind::WipeLeft => "wipeleft",
            MediaTransitionKind::SlideLeft => "slideleft",
        };
        let mut graph = format!(
            "[0:v:0][1:v:0]xfade=transition={transition_name}:duration={duration_seconds:.9}:offset={offset_seconds:.9}[vout]"
        );
        if request.preserve_audio {
            graph.push_str(&format!(
                ";[0:a:0][1:a:0]acrossfade=d={duration_seconds:.9}:c1=tri:c2=tri[aout]"
            ));
        }
        let fps = format!("{}/{}", request.fps.num, request.fps.den);
        let mut args = vec![
            os_arg("-nostdin"),
            os_arg("-y"),
            os_arg("-hide_banner"),
            os_arg("-loglevel"),
            os_arg("error"),
            os_arg("-i"),
            os_arg(&request.first.path),
            os_arg("-i"),
            os_arg(&request.second.path),
            os_arg("-filter_complex"),
            os_arg(graph),
            os_arg("-map"),
            os_arg("[vout]"),
        ];
        if request.preserve_audio {
            args.extend([
                os_arg("-map"),
                os_arg("[aout]"),
                os_arg("-c:a"),
                os_arg("aac"),
                os_arg("-b:a"),
                os_arg("192k"),
                os_arg("-ar"),
                os_arg(
                    expected_sample_rate
                        .unwrap_or_default()
                        .to_string()
                        .as_str(),
                ),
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
            stderr_limit: TRANSITION_STDERR_LIMIT,
            cancel: Some(cancel),
            stage: TRANSITION_STAGE,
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
                    "FFmpeg failed to render the transition (exit code {:?})",
                    output.status_code
                ),
            )
            .with_stage(TRANSITION_STAGE)
            .with_details(serde_json::json!({
                "stderr": tail_text(&output.stderr, TRANSITION_ERROR_TAIL_CHARS),
            })));
        }
        let metadata = fs::metadata(&temp_path).map_err(|error| {
            CoreError::new(
                ErrorCode::WorkerFailed,
                format!("FFmpeg reported success but produced no transition output: {error}"),
            )
            .with_stage(TRANSITION_STAGE)
        })?;
        if !metadata.is_file() || metadata.len() == 0 {
            let _ = fs::remove_file(&temp_path);
            return Err(CoreError::new(
                ErrorCode::WorkerFailed,
                "FFmpeg produced an empty transition output",
            )
            .with_stage(TRANSITION_STAGE));
        }
        if absolute_output.exists() {
            fs::remove_file(&absolute_output).map_err(|error| {
                CoreError::new(ErrorCode::Io, format!("could not replace output: {error}"))
                    .with_stage(TRANSITION_STAGE)
            })?;
        }
        fs::rename(&temp_path, &absolute_output).map_err(|error| {
            let _ = fs::remove_file(&temp_path);
            CoreError::new(
                ErrorCode::Io,
                format!("could not move transition output: {error}"),
            )
            .with_stage(TRANSITION_STAGE)
        })?;
        Ok(MediaTransitionResult {
            output_path: request.output_path.clone(),
            media_type: "video/mp4".to_owned(),
            kind: request.kind,
            duration: request.duration,
        })
    }
}

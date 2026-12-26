use super::{
    os_arg, probe,
    process::{cancelled, run_process, tail_text, ProcessRequest},
    FfmpegMediaProvider, APPROVED_VIDEO_ENCODER,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::media_cut::{MediaCutMode, MediaCutRequest, MediaCutResult};
use autov_contracts::ports::{CancelToken, MediaCutProvider};
use autov_contracts::time::TimeInterval;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

const CUT_STAGE: &str = "media.cut";
const CUT_STDERR_LIMIT: usize = 64 * 1024;
const CUT_ERROR_TAIL_CHARS: usize = 4096;
const VIDEO_BITRATE: &str = "2M";

impl MediaCutProvider for FfmpegMediaProvider {
    fn cut_video(
        &self,
        request: &MediaCutRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaCutResult> {
        if cancel.is_cancelled() {
            return Err(cancelled(CUT_STAGE));
        }
        let interval = TimeInterval::new(request.interval.start, request.interval.end)?;
        request.fps.validate()?;
        if request.output_path.trim().is_empty() {
            return Err(
                CoreError::validation("output_path must not be empty").with_stage(CUT_STAGE)
            );
        }
        if request.video_codec != APPROVED_VIDEO_ENCODER {
            return Err(CoreError::new(
                ErrorCode::UnsupportedCapability,
                format!(
                    "video_codec {:?} is not an approved encoder; only {:?} is supported",
                    request.video_codec, APPROVED_VIDEO_ENCODER
                ),
            )
            .with_stage(CUT_STAGE));
        }
        let source_probe = probe::probe(&self.ffprobe, &request.source, cancel)?;
        if !source_probe.has_video {
            return Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                "media cut requires a video stream",
            )
            .with_stage(CUT_STAGE));
        }
        if request.preserve_audio && !source_probe.has_audio {
            return Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                "preserve_audio requested but the cut source has no audio stream",
            )
            .with_stage(CUT_STAGE));
        }
        let mut boundary = source_probe.stream_copy_boundary_report(
            interval,
            request.mode == MediaCutMode::StreamCopyApproximate,
        )?;
        if request.mode == MediaCutMode::StreamCopyExact
            && boundary.mode != MediaCutMode::StreamCopyExact
        {
            return Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                "requested stream-copy boundary is not keyframe exact",
            )
            .with_stage(CUT_STAGE)
            .with_details(serde_json::json!({
                "start_is_keyframe": boundary.start_is_keyframe,
                "end_is_keyframe": boundary.end_is_keyframe,
            })));
        }
        if request.mode == MediaCutMode::ReencodeExact {
            boundary.mode = MediaCutMode::ReencodeExact;
            boundary.exact = true;
            boundary.reason = "explicit exact re-encode requested".to_owned();
        }
        let output_path = PathBuf::from(&request.output_path);
        let output_name = output_path.file_name().ok_or_else(|| {
            CoreError::validation("output_path must name a file").with_stage(CUT_STAGE)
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
            .with_stage(CUT_STAGE)
        })?;
        let absolute_output = fs::canonicalize(parent)
            .map_err(|error| {
                CoreError::new(
                    ErrorCode::Io,
                    format!("could not resolve output directory: {error}"),
                )
                .with_stage(CUT_STAGE)
            })?
            .join(output_name);
        let mut temp_name = OsString::from(".autov-partial-cut-");
        temp_name.push(output_name);
        temp_name.push(format!("-{}.mp4", std::process::id()));
        let temp_path = absolute_output
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(temp_name);
        let duration = interval.duration()?;
        let start_seconds = format!("{:.9}", interval.start.seconds_f64());
        let duration_seconds = format!("{:.9}", duration.seconds_f64());
        let fps = format!("{}/{}", request.fps.num, request.fps.den);
        let mut args = vec![
            os_arg("-nostdin"),
            os_arg("-y"),
            os_arg("-hide_banner"),
            os_arg("-loglevel"),
            os_arg("error"),
        ];
        if request.mode == MediaCutMode::ReencodeExact {
            args.extend([
                os_arg("-i"),
                os_arg(&request.source.path),
                os_arg("-ss"),
                os_arg(&start_seconds),
                os_arg("-t"),
                os_arg(&duration_seconds),
                os_arg("-map"),
                os_arg("0:v:0"),
                os_arg("-vf"),
                os_arg("setpts=PTS-STARTPTS"),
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
            ]);
            if request.preserve_audio {
                args.extend([
                    os_arg("-map"),
                    os_arg("0:a:0?"),
                    os_arg("-c:a"),
                    os_arg("aac"),
                    os_arg("-b:a"),
                    os_arg("192k"),
                ]);
            } else {
                args.push(os_arg("-an"));
            }
        } else {
            args.extend([
                os_arg("-ss"),
                os_arg(&start_seconds),
                os_arg("-i"),
                os_arg(&request.source.path),
                os_arg("-t"),
                os_arg(&duration_seconds),
                os_arg("-map"),
                os_arg("0:v:0"),
                os_arg("-c:v"),
                os_arg("copy"),
                os_arg("-avoid_negative_ts"),
                os_arg("make_zero"),
            ]);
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
        }
        args.extend([os_arg("-f"), os_arg("mp4"), os_arg(temp_path.as_os_str())]);
        let output = match run_process(&ProcessRequest {
            program: &self.ffmpeg,
            args: &args,
            capture_stdout: false,
            timeout: None,
            stdout_limit: 0,
            stderr_limit: CUT_STDERR_LIMIT,
            cancel: Some(cancel),
            stage: CUT_STAGE,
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
                    "FFmpeg failed to cut the video (exit code {:?})",
                    output.status_code
                ),
            )
            .with_stage(CUT_STAGE)
            .with_details(serde_json::json!({
                "stderr": tail_text(&output.stderr, CUT_ERROR_TAIL_CHARS),
            })));
        }
        let metadata = fs::metadata(&temp_path).map_err(|error| {
            CoreError::new(
                ErrorCode::WorkerFailed,
                format!("FFmpeg reported success but produced no cut output: {error}"),
            )
            .with_stage(CUT_STAGE)
        })?;
        if !metadata.is_file() || metadata.len() == 0 {
            let _ = fs::remove_file(&temp_path);
            return Err(CoreError::new(
                ErrorCode::WorkerFailed,
                "FFmpeg produced an empty cut output",
            )
            .with_stage(CUT_STAGE));
        }
        if absolute_output.exists() {
            fs::remove_file(&absolute_output).map_err(|error| {
                CoreError::new(ErrorCode::Io, format!("could not replace output: {error}"))
                    .with_stage(CUT_STAGE)
            })?;
        }
        fs::rename(&temp_path, &absolute_output).map_err(|error| {
            let _ = fs::remove_file(&temp_path);
            CoreError::new(ErrorCode::Io, format!("could not move cut output: {error}"))
                .with_stage(CUT_STAGE)
        })?;
        Ok(MediaCutResult {
            output_path: request.output_path.clone(),
            media_type: "video/mp4".to_owned(),
            boundary,
        })
    }
}

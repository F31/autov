use super::{
    os_arg,
    probe,
    process::{cancelled, run_process, tail_text, ProcessRequest},
    FfmpegMediaProvider, APPROVED_VIDEO_ENCODER,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::media_concat::{MediaConcatRequest, MediaConcatResult};
use autov_contracts::ports::{CancelToken, MediaConcatProvider};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

const CONCAT_STAGE: &str = "media.concat";
const CONCAT_STDERR_LIMIT: usize = 64 * 1024;
const CONCAT_ERROR_TAIL_CHARS: usize = 4096;
const VIDEO_BITRATE: &str = "2M";

impl MediaConcatProvider for FfmpegMediaProvider {
    fn concat_videos(
        &self,
        request: &MediaConcatRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaConcatResult> {
        if cancel.is_cancelled() {
            return Err(cancelled(CONCAT_STAGE));
        }
        if request.sources.len() < 2 {
            return Err(CoreError::validation(
                "concat requires at least two source videos",
            )
            .with_stage(CONCAT_STAGE));
        }
        request.fps.validate()?;
        if request.output_path.trim().is_empty() {
            return Err(CoreError::validation("output_path must not be empty")
                .with_stage(CONCAT_STAGE));
        }
        if request.video_codec != APPROVED_VIDEO_ENCODER {
            return Err(CoreError::new(
                ErrorCode::UnsupportedCapability,
                format!(
                    "video_codec {:?} is not an approved encoder; only {:?} is supported",
                    request.video_codec, APPROVED_VIDEO_ENCODER
                ),
            )
            .with_stage(CONCAT_STAGE));
        }
        let mut expected_size = None;
        let mut expected_sample_rate = None;
        for source in &request.sources {
            let probed = probe::probe(&self.ffprobe, source, cancel)?;
            if !probed.has_video {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedOperation,
                    "concat requires every source to contain a video stream",
                )
                .with_stage(CONCAT_STAGE));
            }
            let width = probed.width.ok_or_else(|| {
                CoreError::new(ErrorCode::UnsupportedOperation, "concat source width is unknown")
                    .with_stage(CONCAT_STAGE)
            })?;
            let height = probed.height.ok_or_else(|| {
                CoreError::new(
                    ErrorCode::UnsupportedOperation,
                    "concat source height is unknown",
                )
                .with_stage(CONCAT_STAGE)
            })?;
            if let Some((expected_width, expected_height)) = expected_size {
                if (width, height) != (expected_width, expected_height) {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedOperation,
                        format!(
                            "concat sources must share dimensions; got {width}x{height} and {expected_width}x{expected_height}"
                        ),
                    )
                    .with_stage(CONCAT_STAGE));
                }
            } else {
                expected_size = Some((width, height));
            }
            if probed.frame_rate != Some(request.fps) {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedOperation,
                    format!(
                        "concat source frame_rate {:?} must match target {:?}",
                        probed.frame_rate, request.fps
                    ),
                )
                .with_stage(CONCAT_STAGE));
            }
            if request.preserve_audio {
                if !probed.has_audio {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedOperation,
                        "audio concat requires every source to contain an audio stream",
                    )
                    .with_stage(CONCAT_STAGE));
                }
                let sample_rate = probed.sample_rate.ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::UnsupportedOperation,
                        "audio concat source sample_rate is unknown",
                    )
                    .with_stage(CONCAT_STAGE)
                })?;
                if let Some(expected) = expected_sample_rate {
                    if sample_rate != expected {
                        return Err(CoreError::new(
                            ErrorCode::UnsupportedOperation,
                            "audio concat sources must share a sample rate",
                        )
                        .with_stage(CONCAT_STAGE));
                    }
                } else {
                    expected_sample_rate = Some(sample_rate);
                }
            }
        }
        let output_path = PathBuf::from(&request.output_path);
        let output_name = output_path.file_name().ok_or_else(|| {
            CoreError::validation("output_path must name a file").with_stage(CONCAT_STAGE)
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
            .with_stage(CONCAT_STAGE)
        })?;
        let absolute_output = fs::canonicalize(parent)
            .map_err(|error| {
                CoreError::new(
                    ErrorCode::Io,
                    format!("could not resolve output directory: {error}"),
                )
                .with_stage(CONCAT_STAGE)
            })?
            .join(output_name);
        let mut temp_name = OsString::from(".autov-partial-concat-");
        temp_name.push(output_name);
        temp_name.push(format!("-{}.mp4", std::process::id()));
        let temp_path = absolute_output
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(temp_name);
        let mut args = vec![
            os_arg("-nostdin"),
            os_arg("-y"),
            os_arg("-hide_banner"),
            os_arg("-loglevel"),
            os_arg("error"),
        ];
        for source in &request.sources {
            args.extend([os_arg("-i"), os_arg(&source.path)]);
        }
        let mut graph = String::new();
        for index in 0..request.sources.len() {
            graph.push_str(&format!("[{index}:v:0]"));
        }
        graph.push_str(&format!("concat=n={}:v=1:a=0[vout]", request.sources.len()));
        if request.preserve_audio {
            graph.push(';');
            for index in 0..request.sources.len() {
                graph.push_str(&format!("[{index}:a:0]"));
            }
            graph.push_str(&format!(
                "concat=n={}:v=0:a=1[aout]",
                request.sources.len()
            ));
        }
        let fps = format!("{}/{}", request.fps.num, request.fps.den);
        args.extend([
            os_arg("-filter_complex"),
            os_arg(graph),
            os_arg("-map"),
            os_arg("[vout]"),
        ]);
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
            stderr_limit: CONCAT_STDERR_LIMIT,
            cancel: Some(cancel),
            stage: CONCAT_STAGE,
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
                    "FFmpeg failed to concatenate videos (exit code {:?})",
                    output.status_code
                ),
            )
            .with_stage(CONCAT_STAGE)
            .with_details(serde_json::json!({
                "stderr": tail_text(&output.stderr, CONCAT_ERROR_TAIL_CHARS),
            })));
        }
        let metadata = fs::metadata(&temp_path).map_err(|error| {
            CoreError::new(
                ErrorCode::WorkerFailed,
                format!("FFmpeg reported success but produced no concat output: {error}"),
            )
            .with_stage(CONCAT_STAGE)
        })?;
        if !metadata.is_file() || metadata.len() == 0 {
            let _ = fs::remove_file(&temp_path);
            return Err(CoreError::new(
                ErrorCode::WorkerFailed,
                "FFmpeg produced an empty concat output",
            )
            .with_stage(CONCAT_STAGE));
        }
        if absolute_output.exists() {
            fs::remove_file(&absolute_output).map_err(|error| {
                CoreError::new(
                    ErrorCode::Io,
                    format!("could not replace output: {error}"),
                )
                .with_stage(CONCAT_STAGE)
            })?;
        }
        fs::rename(&temp_path, &absolute_output).map_err(|error| {
            let _ = fs::remove_file(&temp_path);
            CoreError::new(
                ErrorCode::Io,
                format!("could not move concat output: {error}"),
            )
            .with_stage(CONCAT_STAGE)
        })?;
        Ok(MediaConcatResult {
            output_path: request.output_path.clone(),
            media_type: "video/mp4".to_owned(),
            input_count: request.sources.len() as u32,
        })
    }
}

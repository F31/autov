//! FFmpeg/ffprobe media provider.
//!
//! The provider invokes executables with explicit argument vectors (never a
//! shell), verifies input hashes and frame sets before work begins, and maps
//! failures to structured [`CoreError`] values.

mod concat;
mod cut;
mod decode;
mod encoder_probe;
mod frames;
mod ops;
mod overlay;
pub(crate) mod probe;
pub(crate) mod process;
mod subtitle;
mod transition;

use autov_contracts::capability::{
    MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::{CancelToken, MediaComposeProvider, MediaProbeProvider};
use frames::FramePattern;
use process::{cancelled, run_process, tail_text, ProcessRequest};
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The only approved software H.264 encoder for M0. No other encoder name is
/// silently substituted when unavailable.
pub const APPROVED_VIDEO_ENCODER: &str = "libopenh264";
pub const APPROVED_AUDIO_ENCODER: &str = "aac";

const TOOLS_STAGE: &str = "media.tools";
const COMPOSE_STAGE: &str = "media.compose";
const COMPOSE_MEDIA_TYPE: &str = "video/mp4";
const VIDEO_BITRATE: &str = "2M";
const MAX_MEDIA_DIMENSION: u32 = 16_384;
const ENCODER_PROBE_TIMEOUT: Duration = Duration::from_secs(30);
const ENCODER_LIST_STDOUT_LIMIT: usize = 1024 * 1024;
const COMPOSE_STDERR_LIMIT: usize = 64 * 1024;
const COMPOSE_ERROR_TAIL_CHARS: usize = 4096;

pub(crate) fn os_arg(value: impl AsRef<OsStr>) -> OsString {
    value.as_ref().to_os_string()
}

/// FFmpeg and ffprobe adapter implementing the media probe and compose ports.
pub struct FfmpegMediaProvider {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
}

impl FfmpegMediaProvider {
    /// Creates a provider from explicit executable paths. Paths are never
    /// searched on `PATH`; each must point at an executable file.
    pub fn new(ffmpeg: impl Into<PathBuf>, ffprobe: impl Into<PathBuf>) -> Self {
        Self {
            ffmpeg: ffmpeg.into(),
            ffprobe: ffprobe.into(),
        }
    }

    /// Reads `AUTOV_FFMPEG` and `AUTOV_FFPROBE`. When `AUTOV_FFPROBE` is not set,
    /// a sibling `ffprobe`/`ffprobe.exe` next to the configured FFmpeg binary
    /// is used if it exists.
    pub fn from_env() -> CoreResult<Self> {
        let ffmpeg = env::var_os("AUTOV_FFMPEG")
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::UnsupportedCapability,
                    "AUTOV_FFMPEG is not set",
                )
                .with_stage(TOOLS_STAGE)
                .with_suggestion(
                    "set AUTOV_FFMPEG to the FFmpeg executable or construct FfmpegMediaProvider::new with explicit paths",
                )
            })?;
        let ffmpeg_path = PathBuf::from(ffmpeg);
        let ffprobe_path = match env::var_os("AUTOV_FFPROBE").filter(|value| !value.is_empty()) {
            Some(value) => PathBuf::from(value),
            None => sibling_ffprobe(&ffmpeg_path).ok_or_else(|| {
                CoreError::new(
                    ErrorCode::UnsupportedCapability,
                    format!(
                        "AUTOV_FFPROBE is not set and no sibling ffprobe executable exists next to {:?}",
                        ffmpeg_path
                    ),
                )
                .with_stage(TOOLS_STAGE)
                .with_suggestion("set AUTOV_FFPROBE to the ffprobe executable")
            })?,
        };
        Ok(Self {
            ffmpeg: ffmpeg_path,
            ffprobe: ffprobe_path,
        })
    }

    pub fn ffmpeg_path(&self) -> &Path {
        &self.ffmpeg
    }

    pub fn ffprobe_path(&self) -> &Path {
        &self.ffprobe
    }
}

impl MediaProbeProvider for FfmpegMediaProvider {
    fn probe(
        &self,
        request: &MediaProbeRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaProbeResult> {
        probe::probe(&self.ffprobe, &request.source, cancel)
    }
}

impl MediaComposeProvider for FfmpegMediaProvider {
    fn compose_frames(
        &self,
        request: &MediaComposeRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaComposeResult> {
        if cancel.is_cancelled() {
            return Err(cancelled(COMPOSE_STAGE));
        }
        validate_compose_request(request)?;
        let pattern = FramePattern::parse(&request.frame_pattern)?;
        let pattern_path = frames::verify_frame_set(
            Path::new(&request.frames_dir),
            &pattern,
            request.first_frame,
            request.frame_count,
            request.width,
            request.height,
        )?;
        if cancel.is_cancelled() {
            return Err(cancelled(COMPOSE_STAGE));
        }
        verify_approved_encoder(&self.ffmpeg, request.audio_input_path.is_some(), cancel)?;
        if cancel.is_cancelled() {
            return Err(cancelled(COMPOSE_STAGE));
        }

        let output_path = PathBuf::from(&request.output_path);
        let output_name = output_path.file_name().ok_or_else(|| {
            CoreError::validation("output_path must name a file").with_stage(COMPOSE_STAGE)
        })?;
        let parent = output_path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!("could not create output directory {:?}: {error}", parent),
            )
            .with_stage(COMPOSE_STAGE)
        })?;
        let canonical_parent = fs::canonicalize(parent).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!("could not resolve output directory {:?}: {error}", parent),
            )
            .with_stage(COMPOSE_STAGE)
        })?;
        let absolute_output = canonical_parent.join(output_name);
        if absolute_output.is_dir() {
            return Err(CoreError::validation("output_path points at a directory")
                .with_stage(COMPOSE_STAGE));
        }
        let mut temp_name = OsString::from(".autov-partial-");
        temp_name.push(output_name);
        temp_name.push(format!("-{}.mp4", std::process::id()));
        let temp_path = canonical_parent.join(temp_name);

        let fps = format!("{}/{}", request.fps.num, request.fps.den);
        let mut args = vec![
            os_arg("-nostdin"),
            os_arg("-y"),
            os_arg("-hide_banner"),
            os_arg("-loglevel"),
            os_arg("error"),
            os_arg("-framerate"),
            os_arg(&fps),
            os_arg("-start_number"),
            os_arg(request.first_frame.to_string()),
            os_arg("-i"),
            os_arg(pattern_path.as_os_str()),
        ];
        let audio_input_count = if request.audio_input_path.is_some() {
            1 + request.audio_mix_inputs.len()
        } else {
            0
        };
        let video_input_base = 1 + audio_input_count;
        let mut audio_single_filter: Option<String> = None;
        let mut audio_multi_graph = String::new();
        let mut audio_sample_rate: Option<u32> = None;
        if let Some(audio_input_path) = request.audio_input_path.as_deref() {
            let timing = request.mux_timing.as_ref().ok_or_else(|| {
                CoreError::validation("audio input requires an explicit mux timing plan")
                    .with_stage(COMPOSE_STAGE)
            })?;
            audio_sample_rate = Some(timing.sample_rate);
            let gain_filter = request
                .audio_gain_db
                .map(|gain| format!(",volume={gain}dB"))
                .unwrap_or_default();
            let loudness_filter = audio_loudness_filter(request, timing.sample_rate);
            let fade_filters =
                audio_fade_filters(request, timing.audio_timing.presentation.sample_count);
            let audio_filter = format!(
                "atrim=start_sample={}:end_sample={},asetpts=PTS-STARTPTS{gain_filter}{loudness_filter}{fade_filters}",
                timing.audio_timing.presentation.first_sample,
                timing.audio_timing.presentation.end_sample_exclusive
            );
            let mut audio_inputs: Vec<(&str, i32, Option<u64>, Option<u64>)> = vec![(
                audio_input_path,
                request.audio_gain_db.unwrap_or(0),
                None,
                None,
            )];
            for extra in &request.audio_mix_inputs {
                audio_inputs.push((
                    extra.path.as_str(),
                    extra.gain_db,
                    extra.source_first_sample,
                    extra.output_delay_samples,
                ));
            }
            for (path, _, _, _) in &audio_inputs {
                args.extend([os_arg("-i"), os_arg(path)]);
            }
            if audio_inputs.len() == 1 {
                audio_single_filter = Some(audio_filter);
            } else {
                let mut graph = String::new();
                let mut labels = Vec::new();
                for (index, (_, gain, source_first, output_delay)) in
                    audio_inputs.iter().enumerate()
                {
                    let start =
                        source_first.unwrap_or(timing.audio_timing.presentation.first_sample);
                    let end = start
                        .checked_add(timing.audio_timing.presentation.sample_count)
                        .ok_or_else(|| {
                            CoreError::validation("audio mix source sample range overflows")
                                .with_stage(COMPOSE_STAGE)
                        })?;
                    graph.push_str(&format!(
                        "[{}:a:0]atrim=start_sample={}:end_sample={},asetpts=PTS-STARTPTS,volume={gain}dB[a{index}];",
                        index + 1,
                        start,
                        end
                    ));
                    if let Some(delay) = output_delay {
                        graph.push_str(&format!("[a{index}]adelay={delay}S:all=1[ad{index}];"));
                        labels.push(format!("[ad{index}]"));
                    } else {
                        labels.push(format!("[a{index}]"));
                    }
                }
                graph.push_str(&format!(
                    "{}amix=inputs={}:duration=first:normalize=0{loudness_filter}{fade_filters}[aout]",
                    labels.concat(),
                    audio_inputs.len()
                ));
                audio_multi_graph = graph;
            }
        }
        let mut video_filter = String::new();
        if !request.video_inputs.is_empty() {
            for video in &request.video_inputs {
                args.extend([os_arg("-i"), os_arg(&video.path)]);
            }
            let mut parts = vec!["[0:v:0]format=yuv420p[base0]".to_owned()];
            let mut previous = "base0".to_owned();
            for (index, video) in request.video_inputs.iter().enumerate() {
                let input_index = video_input_base + index;
                let start_seconds = format!(
                    "{:.9}",
                    video.start_frame as f64 * request.fps.den as f64 / request.fps.num as f64
                );
                let end_seconds = format!(
                    "{:.9}",
                    (video.start_frame + video.frame_count) as f64 * request.fps.den as f64
                        / request.fps.num as f64
                );
                let source_end = video.source_start_frame + video.frame_count;
                parts.push(format!(
                    "[{input_index}:v:0]trim=start_frame={}:end_frame={},setpts=PTS-STARTPTS+{start_seconds}/TB,format=yuv420p[clip{index}]",
                    video.source_start_frame, source_end
                ));
                parts.push(format!(
                    "[{previous}][clip{index}]overlay=0:0:eof_action=pass:enable='gte(t,{start_seconds})*lt(t,{end_seconds})'[v{index}]"
                ));
                previous = format!("v{index}");
            }
            parts.push(format!("[{previous}]null[vout]"));
            video_filter = parts.join(";");
        }
        if !video_filter.is_empty() {
            if audio_multi_graph.is_empty() {
                args.extend([os_arg("-filter_complex"), os_arg(&video_filter)]);
                args.extend([os_arg("-map"), os_arg("[vout]")]);
                if let Some(filter) = &audio_single_filter {
                    args.extend([
                        os_arg("-map"),
                        os_arg("1:a:0"),
                        os_arg("-af"),
                        os_arg(filter),
                    ]);
                } else if request.audio_input_path.is_none() {
                    args.push(os_arg("-an"));
                }
            } else {
                let graph = format!("{video_filter};{audio_multi_graph}");
                args.extend([os_arg("-filter_complex"), os_arg(&graph)]);
                args.extend([
                    os_arg("-map"),
                    os_arg("[vout]"),
                    os_arg("-map"),
                    os_arg("[aout]"),
                ]);
            }
        } else if let Some(filter) = &audio_single_filter {
            args.extend([
                os_arg("-map"),
                os_arg("0:v:0"),
                os_arg("-map"),
                os_arg("1:a:0"),
                os_arg("-af"),
                os_arg(filter),
            ]);
        } else if !audio_multi_graph.is_empty() {
            args.extend([os_arg("-filter_complex"), os_arg(&audio_multi_graph)]);
            args.extend([
                os_arg("-map"),
                os_arg("0:v:0"),
                os_arg("-map"),
                os_arg("[aout]"),
            ]);
        } else {
            args.push(os_arg("-an"));
        }
        if let Some(sample_rate) = audio_sample_rate {
            args.extend([
                os_arg("-c:a"),
                os_arg(APPROVED_AUDIO_ENCODER),
                os_arg("-b:a"),
                os_arg("192k"),
                os_arg("-ar"),
                os_arg(sample_rate.to_string()),
                os_arg("-movie_timescale"),
                os_arg(sample_rate.to_string()),
            ]);
        }
        args.extend([
            os_arg("-frames:v"),
            os_arg(request.frame_count.to_string()),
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
            stderr_limit: COMPOSE_STDERR_LIMIT,
            cancel: Some(cancel),
            stage: COMPOSE_STAGE,
        }) {
            Ok(output) => output,
            Err(error) => {
                let _ = fs::remove_file(&temp_path);
                return Err(error);
            }
        };
        if !output.success {
            let stderr = tail_text(&output.stderr, COMPOSE_ERROR_TAIL_CHARS);
            let _ = fs::remove_file(&temp_path);
            return Err(CoreError::new(
                ErrorCode::WorkerFailed,
                format!(
                    "FFmpeg failed to compose the frame sequence (exit code {:?})",
                    output.status_code
                ),
            )
            .with_stage(COMPOSE_STAGE)
            .with_details(serde_json::json!({
                "exit_code": output.status_code,
                "stderr": stderr,
                "stderr_truncated": output.stderr_truncated,
            }))
            .with_suggestion(
                "check that the configured FFmpeg build supports the approved encoder and the input frames",
            ));
        }
        let temp_metadata = match fs::metadata(&temp_path) {
            Ok(metadata) => metadata,
            Err(error) => {
                return Err(CoreError::new(
                    ErrorCode::WorkerFailed,
                    format!(
                        "FFmpeg reported success but produced no output at the staging path: {error}"
                    ),
                )
                .with_stage(COMPOSE_STAGE));
            }
        };
        if !temp_metadata.is_file() || temp_metadata.len() == 0 {
            let _ = fs::remove_file(&temp_path);
            return Err(CoreError::new(
                ErrorCode::WorkerFailed,
                "FFmpeg produced an empty output file",
            )
            .with_stage(COMPOSE_STAGE));
        }
        if cancel.is_cancelled() {
            let _ = fs::remove_file(&temp_path);
            return Err(cancelled(COMPOSE_STAGE));
        }
        let mut actual_audio_timing = None;
        if request.audio_input_path.is_some() {
            let timing = request.mux_timing.as_ref().ok_or_else(|| {
                CoreError::validation("audio input requires an explicit mux timing plan")
                    .with_stage(COMPOSE_STAGE)
            })?;
            actual_audio_timing =
                match verify_composed_audio_timing(&self.ffprobe, &temp_path, timing, cancel) {
                    Ok(timing) => Some(timing),
                    Err(error) => {
                        let _ = fs::remove_file(&temp_path);
                        return Err(error);
                    }
                };
        }
        if absolute_output.exists() {
            fs::remove_file(&absolute_output).map_err(|error| {
                let _ = fs::remove_file(&temp_path);
                CoreError::new(
                    ErrorCode::Io,
                    format!(
                        "could not replace existing output {:?}: {error}",
                        absolute_output
                    ),
                )
                .with_stage(COMPOSE_STAGE)
            })?;
        }
        fs::rename(&temp_path, &absolute_output).map_err(|error| {
            let _ = fs::remove_file(&temp_path);
            CoreError::new(
                ErrorCode::Io,
                format!(
                    "could not move composed media into {:?}: {error}",
                    absolute_output
                ),
            )
            .with_stage(COMPOSE_STAGE)
        })?;

        Ok(MediaComposeResult {
            output_path: request.output_path.clone(),
            media_type: COMPOSE_MEDIA_TYPE.to_owned(),
            frame_count: request.frame_count,
            width: request.width,
            height: request.height,
            audio_timing: actual_audio_timing,
        })
    }
}

fn verify_composed_audio_timing(
    ffprobe: &Path,
    media: &Path,
    timing: &autov_contracts::media_time::MuxTimestampPlan,
    cancel: &CancelToken,
) -> CoreResult<autov_contracts::media_time::AudioDelayCompensation> {
    let args = vec![
        os_arg("-v"),
        os_arg("error"),
        os_arg("-select_streams"),
        os_arg("a:0"),
        os_arg("-show_entries"),
        os_arg("stream=sample_rate,duration_ts,start_time,time_base:packet=pts,duration"),
        os_arg("-of"),
        os_arg("json"),
        os_arg(media.as_os_str()),
    ];
    let output = run_process(&ProcessRequest {
        program: ffprobe,
        args: &args,
        capture_stdout: true,
        timeout: Some(ENCODER_PROBE_TIMEOUT),
        stdout_limit: 1024 * 1024,
        stderr_limit: COMPOSE_STDERR_LIMIT,
        cancel: Some(cancel),
        stage: COMPOSE_STAGE,
    })?;
    if !output.success {
        return Err(CoreError::new(
            ErrorCode::WorkerFailed,
            format!(
                "ffprobe could not verify composed audio timing (exit code {:?})",
                output.status_code
            ),
        )
        .with_stage(COMPOSE_STAGE)
        .with_details(serde_json::json!({
            "stderr": tail_text(&output.stderr, COMPOSE_ERROR_TAIL_CHARS),
        })));
    }
    let document: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|error| {
        CoreError::new(
            ErrorCode::WorkerFailed,
            format!("ffprobe returned invalid audio timing JSON: {error}"),
        )
        .with_stage(COMPOSE_STAGE)
    })?;
    let stream = document
        .get("streams")
        .and_then(|value| value.get(0))
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::WorkerFailed,
                "ffprobe did not report the composed audio stream",
            )
            .with_stage(COMPOSE_STAGE)
        })?;
    let json_u64 = |value: &serde_json::Value| {
        value
            .as_u64()
            .or_else(|| value.as_str().and_then(|text| text.parse::<u64>().ok()))
    };
    let json_i64 = |value: &serde_json::Value| {
        value
            .as_i64()
            .or_else(|| value.as_str().and_then(|text| text.parse::<i64>().ok()))
    };
    let sample_rate = json_u64(&stream["sample_rate"]);
    let duration_ts = json_u64(&stream["duration_ts"]);
    let start_time = stream["start_time"]
        .as_str()
        .and_then(|text| text.parse::<f64>().ok())
        .unwrap_or_default();
    if sample_rate != Some(u64::from(timing.sample_rate))
        || duration_ts != Some(timing.audio_timing.presentation.sample_count)
        || start_time.abs() > 1e-6
    {
        return Err(CoreError::new(
            ErrorCode::WorkerFailed,
            "composed audio timing does not match the approved mux timing plan",
        )
        .with_stage(COMPOSE_STAGE)
        .with_details(serde_json::json!({
            "expected_sample_rate": timing.sample_rate,
            "expected_duration_ts": timing.audio_timing.presentation.sample_count,
            "actual_sample_rate": stream["sample_rate"],
            "actual_duration_ts": stream["duration_ts"],
            "actual_start_time": stream["start_time"],
        })));
    }
    let time_base = stream["time_base"].as_str().unwrap_or_default();
    if time_base != format!("1/{}", timing.sample_rate) {
        return Err(CoreError::new(
            ErrorCode::WorkerFailed,
            "composed audio stream time_base does not match its sample rate",
        )
        .with_stage(COMPOSE_STAGE)
        .with_details(serde_json::json!({ "actual_time_base": time_base })));
    }
    let packets = document
        .get("packets")
        .and_then(|value| value.as_array())
        .filter(|packets| !packets.is_empty())
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::WorkerFailed,
                "ffprobe did not report composed audio packets",
            )
            .with_stage(COMPOSE_STAGE)
        })?;
    let first_pts = json_i64(&packets[0]["pts"]).ok_or_else(|| {
        CoreError::new(
            ErrorCode::WorkerFailed,
            "ffprobe audio packet is missing pts",
        )
        .with_stage(COMPOSE_STAGE)
    })?;
    let mut packet_duration_sum = 0_u64;
    for packet in packets {
        let duration = json_u64(&packet["duration"]).ok_or_else(|| {
            CoreError::new(
                ErrorCode::WorkerFailed,
                "ffprobe audio packet is missing duration",
            )
            .with_stage(COMPOSE_STAGE)
        })?;
        packet_duration_sum = packet_duration_sum.checked_add(duration).ok_or_else(|| {
            CoreError::new(
                ErrorCode::WorkerFailed,
                "composed audio packet duration sum overflowed",
            )
            .with_stage(COMPOSE_STAGE)
        })?;
    }
    let encoder_delay_samples = first_pts
        .checked_neg()
        .filter(|value| *value >= 0)
        .and_then(|value| u64::try_from(value).ok())
        .unwrap_or(0);
    let presentation = timing.audio_timing.presentation;
    let accounted = encoder_delay_samples
        .checked_add(presentation.sample_count)
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::WorkerFailed,
                "composed audio sample accounting overflowed",
            )
            .with_stage(COMPOSE_STAGE)
        })?;
    if packet_duration_sum < accounted {
        return Err(CoreError::new(
            ErrorCode::WorkerFailed,
            "composed audio packets are shorter than the mux timing plan",
        )
        .with_stage(COMPOSE_STAGE));
    }
    let encoder_padding_samples = packet_duration_sum - accounted;
    let actual = autov_contracts::media_time::audio_delay_compensation(
        presentation,
        encoder_delay_samples,
        encoder_padding_samples,
    )?;
    if actual.encoded_sample_count != packet_duration_sum {
        return Err(CoreError::new(
            ErrorCode::WorkerFailed,
            "composed audio packet sum does not match delay compensation",
        )
        .with_stage(COMPOSE_STAGE));
    }
    Ok(actual)
}

fn audio_fade_filters(request: &MediaComposeRequest, presentation_samples: u64) -> String {
    let mut filters = String::new();
    if let Some(fade_in) = request.audio_fade_in_samples {
        filters.push_str(&format!(",afade=t=in:start_sample=0:nb_samples={fade_in}"));
    }
    if let Some(fade_out) = request.audio_fade_out_samples {
        filters.push_str(&format!(
            ",afade=t=out:start_sample={}:nb_samples={fade_out}",
            presentation_samples - fade_out
        ));
    }
    filters
}

fn audio_loudness_filter(request: &MediaComposeRequest, sample_rate: u32) -> String {
    request
        .audio_loudness_target_lufs
        .map(|target| {
            let true_peak = request
                .audio_true_peak_db
                .map(|value| value.to_string())
                .unwrap_or_else(|| "-1.5".to_owned());
            let lra = request.audio_lra_lu.unwrap_or(11);
            format!(",loudnorm=I={target}:TP={true_peak}:LRA={lra},aresample={sample_rate}")
        })
        .unwrap_or_default()
}

fn validate_compose_request(request: &MediaComposeRequest) -> CoreResult<()> {
    if request.frames_dir.trim().is_empty() {
        return Err(CoreError::validation("frames_dir must not be empty").with_stage(COMPOSE_STAGE));
    }
    if request.frame_pattern.trim().is_empty() {
        return Err(
            CoreError::validation("frame_pattern must not be empty").with_stage(COMPOSE_STAGE)
        );
    }
    if request.output_path.trim().is_empty() {
        return Err(
            CoreError::validation("output_path must not be empty").with_stage(COMPOSE_STAGE)
        );
    }
    request.fps.validate()?;
    if request.width == 0 || request.height == 0 {
        return Err(
            CoreError::validation("compose dimensions must be positive").with_stage(COMPOSE_STAGE)
        );
    }
    if request.width > MAX_MEDIA_DIMENSION || request.height > MAX_MEDIA_DIMENSION {
        return Err(CoreError::validation(format!(
            "compose dimensions must not exceed {MAX_MEDIA_DIMENSION}"
        ))
        .with_stage(COMPOSE_STAGE));
    }
    if request.frame_count == 0 {
        return Err(CoreError::validation("frame_count must be positive").with_stage(COMPOSE_STAGE));
    }
    if let Some(audio_input_path) = &request.audio_input_path {
        if audio_input_path.trim().is_empty() {
            return Err(CoreError::validation("audio_input_path must not be empty")
                .with_stage(COMPOSE_STAGE));
        }
        if request.mux_timing.is_none() {
            return Err(
                CoreError::validation("audio input requires an explicit mux timing plan")
                    .with_stage(COMPOSE_STAGE),
            );
        }
        if let Some(target) = request.audio_loudness_target_lufs {
            if !(-70..=-5).contains(&target) {
                return Err(CoreError::validation(
                    "audio_loudness_target_lufs must be between -70 and -5 LUFS",
                )
                .with_stage(COMPOSE_STAGE));
            }
        }
        if let Some(true_peak) = request.audio_true_peak_db {
            if !(-9..=0).contains(&true_peak) {
                return Err(CoreError::validation(
                    "audio_true_peak_db must be between -9 and 0 dBTP",
                )
                .with_stage(COMPOSE_STAGE));
            }
            if request.audio_loudness_target_lufs.is_none() {
                return Err(CoreError::validation(
                    "audio_true_peak_db requires audio_loudness_target_lufs",
                )
                .with_stage(COMPOSE_STAGE));
            }
        }
        if let Some(lra) = request.audio_lra_lu {
            if !(1..=50).contains(&lra) {
                return Err(
                    CoreError::validation("audio_lra_lu must be between 1 and 50 LU")
                        .with_stage(COMPOSE_STAGE),
                );
            }
            if request.audio_loudness_target_lufs.is_none() {
                return Err(CoreError::validation(
                    "audio_lra_lu requires audio_loudness_target_lufs",
                )
                .with_stage(COMPOSE_STAGE));
            }
        }
        if let (Some(fade_in), Some(fade_out)) = (
            request.audio_fade_in_samples,
            request.audio_fade_out_samples,
        ) {
            if fade_in == 0 || fade_out == 0 {
                return Err(
                    CoreError::validation("audio fade sample counts must be positive")
                        .with_stage(COMPOSE_STAGE),
                );
            }
            let count = request
                .mux_timing
                .as_ref()
                .map(|timing| timing.audio_timing.presentation.sample_count)
                .unwrap_or(0);
            if fade_in
                .checked_add(fade_out)
                .is_none_or(|total| total > count)
            {
                return Err(CoreError::validation(
                    "audio fade samples exceed the audio presentation sample count",
                )
                .with_stage(COMPOSE_STAGE));
            }
        } else if let Some(fade) = request
            .audio_fade_in_samples
            .or(request.audio_fade_out_samples)
        {
            if fade == 0 {
                return Err(
                    CoreError::validation("audio fade sample counts must be positive")
                        .with_stage(COMPOSE_STAGE),
                );
            }
            let count = request
                .mux_timing
                .as_ref()
                .map(|timing| timing.audio_timing.presentation.sample_count)
                .unwrap_or(0);
            if fade > count {
                return Err(CoreError::validation(
                    "audio fade samples exceed the audio presentation sample count",
                )
                .with_stage(COMPOSE_STAGE));
            }
        }
        if let Some(gain_db) = request.audio_gain_db {
            if !(-96..=24).contains(&gain_db) {
                return Err(CoreError::validation(
                    "audio_gain_db must be finite and between -96 and 24 dB",
                )
                .with_stage(COMPOSE_STAGE));
            }
        }
        for input in &request.audio_mix_inputs {
            if input.path.trim().is_empty() {
                return Err(
                    CoreError::validation("audio_mix_inputs contains an empty path")
                        .with_stage(COMPOSE_STAGE),
                );
            }
            if !(-96..=24).contains(&input.gain_db) {
                return Err(CoreError::validation(
                    "audio_mix_inputs gain_db must be between -96 and 24 dB",
                )
                .with_stage(COMPOSE_STAGE));
            }
            if let Some(source_first) = input.source_first_sample {
                let count = request
                    .mux_timing
                    .as_ref()
                    .map(|timing| timing.audio_timing.presentation.sample_count)
                    .unwrap_or(0);
                if source_first.checked_add(count).is_none() {
                    return Err(
                        CoreError::validation("audio mix source sample range overflows")
                            .with_stage(COMPOSE_STAGE),
                    );
                }
            }
            if let Some(delay) = input.output_delay_samples {
                let count = request
                    .mux_timing
                    .as_ref()
                    .map(|timing| timing.audio_timing.presentation.sample_count)
                    .unwrap_or(0);
                if delay >= count {
                    return Err(CoreError::validation(
                        "audio mix output delay must be shorter than the presentation sample count",
                    )
                    .with_stage(COMPOSE_STAGE));
                }
            }
        }
    } else if request.audio_gain_db.is_some()
        || !request.audio_mix_inputs.is_empty()
        || request.audio_fade_in_samples.is_some()
        || request.audio_fade_out_samples.is_some()
        || request.audio_loudness_target_lufs.is_some()
        || request.audio_true_peak_db.is_some()
        || request.audio_lra_lu.is_some()
    {
        return Err(CoreError::validation(
            "audio gain and mix inputs require a primary audio input",
        )
        .with_stage(COMPOSE_STAGE));
    }
    request
        .first_frame
        .checked_add(request.frame_count)
        .ok_or_else(|| {
            CoreError::validation("compose frame range overflows").with_stage(COMPOSE_STAGE)
        })?;
    if request.video_codec != APPROVED_VIDEO_ENCODER {
        return Err(CoreError::new(
            ErrorCode::UnsupportedCapability,
            format!(
                "video_codec {:?} is not an approved encoder; only {:?} is supported and no substitute encoder is used",
                request.video_codec, APPROVED_VIDEO_ENCODER
            ),
        )
        .with_stage(COMPOSE_STAGE)
        .with_suggestion(format!(
            "request the approved software encoder {:?} or install an approved build that provides it",
            APPROVED_VIDEO_ENCODER
        )));
    }
    if let Some(timing) = &request.mux_timing {
        let frame_end = request
            .first_frame
            .checked_add(request.frame_count)
            .ok_or_else(|| {
                CoreError::validation("compose frame range overflows").with_stage(COMPOSE_STAGE)
            })?;
        let expected = autov_contracts::media_time::mux_timestamp_plan(
            autov_contracts::time::FrameRange {
                first_frame: request.first_frame,
                end_frame_exclusive: frame_end,
                frame_count: request.frame_count,
            },
            timing.audio_timing.presentation,
            timing.fps,
            timing.sample_rate,
            timing.audio_timing.encoder_delay_samples,
            timing.audio_timing.encoder_padding_samples,
        )?;
        if timing.fps != request.fps || expected != *timing {
            return Err(CoreError::validation(
                "mux timing does not match the compose frame contract",
            )
            .with_stage(COMPOSE_STAGE));
        }
    }
    let mut clip_intervals = Vec::new();
    for video in &request.video_inputs {
        if video.path.trim().is_empty() {
            return Err(CoreError::validation("video input path must not be empty")
                .with_stage(COMPOSE_STAGE));
        }
        if video.frame_count == 0 {
            return Err(
                CoreError::validation("video input frame count must be positive")
                    .with_stage(COMPOSE_STAGE),
            );
        }
        let end = video
            .start_frame
            .checked_add(video.frame_count)
            .ok_or_else(|| {
                CoreError::validation("video input frame range overflows").with_stage(COMPOSE_STAGE)
            })?;
        if end > request.frame_count {
            return Err(CoreError::validation(
                "video input must lie within the composed frame range",
            )
            .with_stage(COMPOSE_STAGE));
        }
        video
            .source_start_frame
            .checked_add(video.frame_count)
            .ok_or_else(|| {
                CoreError::validation("video input source range overflows")
                    .with_stage(COMPOSE_STAGE)
            })?;
        clip_intervals.push((video.start_frame, end));
    }
    clip_intervals.sort_unstable();
    for pair in clip_intervals.windows(2) {
        if pair[0].1 > pair[1].0 {
            return Err(
                CoreError::validation("compose video inputs must not overlap")
                    .with_stage(COMPOSE_STAGE),
            );
        }
    }
    Ok(())
}

fn verify_approved_encoder(
    ffmpeg: &Path,
    audio_required: bool,
    cancel: &CancelToken,
) -> CoreResult<()> {
    let args = vec![
        os_arg("-nostdin"),
        os_arg("-hide_banner"),
        os_arg("-encoders"),
    ];
    let output = run_process(&ProcessRequest {
        program: ffmpeg,
        args: &args,
        capture_stdout: true,
        timeout: Some(ENCODER_PROBE_TIMEOUT),
        stdout_limit: ENCODER_LIST_STDOUT_LIMIT,
        stderr_limit: COMPOSE_STDERR_LIMIT,
        cancel: Some(cancel),
        stage: COMPOSE_STAGE,
    })?;
    if !output.success {
        let stderr = tail_text(&output.stderr, COMPOSE_ERROR_TAIL_CHARS);
        return Err(CoreError::new(
            ErrorCode::UnsupportedCapability,
            format!(
                "FFmpeg could not list its encoders (exit code {:?})",
                output.status_code
            ),
        )
        .with_stage(COMPOSE_STAGE)
        .with_details(serde_json::json!({
            "exit_code": output.status_code,
            "stderr": stderr,
        })));
    }
    let listing = String::from_utf8_lossy(&output.stdout);
    let available = listing
        .lines()
        .any(|line| line.split_whitespace().nth(1) == Some(APPROVED_VIDEO_ENCODER));
    if !available {
        return Err(CoreError::new(
            ErrorCode::UnsupportedCapability,
            format!(
                "the configured FFmpeg build does not provide the approved video encoder {APPROVED_VIDEO_ENCODER}; no substitute encoder is used"
            ),
        )
        .with_stage(COMPOSE_STAGE)
        .with_suggestion(
            "install an approved FFmpeg build that includes libopenh264 or update the plan's approved capability",
        ));
    }
    if audio_required
        && !listing
            .lines()
            .any(|line| line.split_whitespace().nth(1) == Some(APPROVED_AUDIO_ENCODER))
    {
        return Err(CoreError::new(
            ErrorCode::UnsupportedCapability,
            format!(
                "the configured FFmpeg build does not provide the approved audio encoder {APPROVED_AUDIO_ENCODER}; no substitute encoder is used"
            ),
        )
        .with_stage(COMPOSE_STAGE)
        .with_suggestion("install an approved FFmpeg build that includes AAC or update the plan's approved capability"));
    }
    Ok(())
}

fn sibling_ffprobe(ffmpeg: &Path) -> Option<PathBuf> {
    if !ffmpeg.is_file() {
        return None;
    }
    let file_name = ffmpeg.file_name()?.to_string_lossy();
    let executable_name = if file_name.to_ascii_lowercase().ends_with(".exe") {
        "ffprobe.exe"
    } else {
        "ffprobe"
    };
    let candidate = ffmpeg.with_file_name(executable_name);
    candidate.is_file().then_some(candidate)
}

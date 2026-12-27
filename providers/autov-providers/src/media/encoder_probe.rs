use super::{
    os_arg, probe,
    process::{cancelled, run_process, tail_text, ProcessRequest},
    FfmpegMediaProvider, APPROVED_VIDEO_ENCODER,
};
use autov_contracts::capability::FileSource;
use autov_contracts::content::ContentHash;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::media_encoder::{
    VideoEncoderCapabilityReport, VideoEncoderKind, VideoEncoderProbe,
};
use autov_contracts::ports::CancelToken;
use autov_contracts::time::{compare_time, Fps, RationalTime};
use std::cmp::Ordering;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PROBE_STAGE: &str = "media.encoder_probe";
const LIST_STDERR_LIMIT: usize = 64 * 1024;
const PROBE_STDERR_LIMIT: usize = 64 * 1024;
const ERROR_TAIL_CHARS: usize = 1024;
const PROBE_TIMEOUT: Duration = Duration::from_secs(20);

const CANDIDATES: [(&str, VideoEncoderKind); 7] = [
    ("h264_nvenc", VideoEncoderKind::HardwareCandidate),
    ("h264_qsv", VideoEncoderKind::HardwareCandidate),
    ("h264_amf", VideoEncoderKind::HardwareCandidate),
    ("h264_d3d12va", VideoEncoderKind::HardwareCandidate),
    ("h264_vaapi", VideoEncoderKind::HardwareCandidate),
    ("h264_vulkan", VideoEncoderKind::HardwareCandidate),
    ("h264_mf", VideoEncoderKind::Platform),
];

impl FfmpegMediaProvider {
    pub fn probe_video_encoders(
        &self,
        cancel: &CancelToken,
    ) -> CoreResult<VideoEncoderCapabilityReport> {
        if cancel.is_cancelled() {
            return Err(cancelled(PROBE_STAGE));
        }
        let listing = run_process(&ProcessRequest {
            program: &self.ffmpeg,
            args: &[os_arg("-hide_banner"), os_arg("-encoders")],
            capture_stdout: true,
            timeout: Some(PROBE_TIMEOUT),
            stdout_limit: 1024 * 1024,
            stderr_limit: LIST_STDERR_LIMIT,
            cancel: Some(cancel),
            stage: PROBE_STAGE,
        })?;
        if !listing.success {
            return Err(CoreError::new(
                ErrorCode::UnsupportedCapability,
                "FFmpeg could not list its encoders",
            )
            .with_stage(PROBE_STAGE)
            .with_details(serde_json::json!({
                "stderr": tail_text(&listing.stderr, ERROR_TAIL_CHARS),
            })));
        }
        let listing = String::from_utf8_lossy(&listing.stdout);
        let listed = |name: &str| {
            listing
                .lines()
                .any(|line| line.split_whitespace().nth(1) == Some(name))
        };
        let mut encoders = Vec::new();
        let software_listed = listed(APPROVED_VIDEO_ENCODER);
        let mut software_probe_ok = false;
        let software_candidate = (APPROVED_VIDEO_ENCODER, VideoEncoderKind::Software);
        for (name, kind) in std::iter::once(software_candidate).chain(CANDIDATES) {
            let is_listed = listed(name);
            let (probe_ok, detail) = if is_listed {
                let result = self.probe_one_encoder(name, cancel)?;
                if name == APPROVED_VIDEO_ENCODER {
                    software_probe_ok = result.0;
                }
                (Some(result.0), result.1)
            } else {
                (None, None)
            };
            encoders.push(VideoEncoderProbe {
                encoder: name.to_owned(),
                kind,
                listed: is_listed,
                encode_probe_ok: probe_ok,
                detail,
            });
        }
        Ok(VideoEncoderCapabilityReport {
            software_default: APPROVED_VIDEO_ENCODER.to_owned(),
            software_listed,
            software_probe_ok,
            encoders,
        })
    }

    fn probe_one_encoder(
        &self,
        encoder: &str,
        cancel: &CancelToken,
    ) -> CoreResult<(bool, Option<String>)> {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        let probe_path = std::env::temp_dir().join(format!(
            "autov-encoder-probe-{}-{encoder}-{unique}.mp4",
            std::process::id()
        ));
        let output = match run_process(&ProcessRequest {
            program: &self.ffmpeg,
            args: &[
                os_arg("-nostdin"),
                os_arg("-y"),
                os_arg("-hide_banner"),
                os_arg("-loglevel"),
                os_arg("error"),
                os_arg("-f"),
                os_arg("lavfi"),
                os_arg("-i"),
                os_arg("color=c=black:s=256x256:r=30:d=0.1"),
                os_arg("-frames:v"),
                os_arg("2"),
                os_arg("-pix_fmt"),
                os_arg("yuv420p"),
                os_arg("-c:v"),
                os_arg(encoder),
                os_arg("-f"),
                os_arg("mp4"),
                os_arg(probe_path.as_os_str()),
            ],
            capture_stdout: false,
            timeout: Some(PROBE_TIMEOUT),
            stdout_limit: 0,
            stderr_limit: PROBE_STDERR_LIMIT,
            cancel: Some(cancel),
            stage: PROBE_STAGE,
        }) {
            Ok(output) => output,
            Err(error) if cancel.is_cancelled() => return Err(error),
            Err(error) => {
                let _ = std::fs::remove_file(&probe_path);
                return Ok((
                    false,
                    Some(format!("{error}").chars().take(ERROR_TAIL_CHARS).collect()),
                ));
            }
        };
        if !output.success {
            let _ = std::fs::remove_file(&probe_path);
            return Ok((
                false,
                Some(tail_text(&output.stderr, ERROR_TAIL_CHARS).to_owned()),
            ));
        }
        let verified = (|| -> CoreResult<()> {
            let bytes = std::fs::read(&probe_path).map_err(|error| {
                CoreError::new(
                    ErrorCode::WorkerFailed,
                    format!("could not read encoder probe output: {error}"),
                )
            })?;
            let probed = probe::probe(
                &self.ffprobe,
                &FileSource {
                    path: probe_path.to_string_lossy().into_owned(),
                    content_hash: ContentHash::from_bytes(&bytes),
                    byte_len: bytes.len() as u64,
                },
                cancel,
            )?;
            if !probed.has_video || probed.width != Some(256) || probed.height != Some(256) {
                return Err(CoreError::new(
                    ErrorCode::WorkerFailed,
                    format!(
                        "encoder probe output contract mismatch: has_video={} width={:?} height={:?}",
                        probed.has_video, probed.width, probed.height
                    ),
                ));
            }
            if probed.video_pts.len() != 2 {
                return Err(CoreError::new(
                    ErrorCode::WorkerFailed,
                    format!(
                        "encoder probe output should contain 2 frames, got {}",
                        probed.video_pts.len()
                    ),
                ));
            }
            let fps = Fps::new(30, 1)?;
            if probed.frame_rate != Some(fps) {
                return Err(CoreError::new(
                    ErrorCode::WorkerFailed,
                    format!(
                        "encoder probe output frame_rate should be 30/1, got {:?}",
                        probed.frame_rate
                    ),
                ));
            }
            let time_base = probed.video_time_base.ok_or_else(|| {
                CoreError::new(
                    ErrorCode::WorkerFailed,
                    "encoder probe output video_time_base is missing",
                )
            })?;
            let delta_ticks = probed.video_pts[1] - probed.video_pts[0];
            let delta = RationalTime::new(delta_ticks, time_base.num, time_base.den)?;
            let expected = RationalTime::new(1, 1, 30)?;
            if compare_time(delta, expected)? != Ordering::Equal {
                return Err(CoreError::new(
                    ErrorCode::WorkerFailed,
                    format!("encoder probe output PTS delta should equal 1/30s, got {delta:?}"),
                ));
            }
            Ok(())
        })();
        let _ = std::fs::remove_file(&probe_path);
        match verified {
            Ok(()) => Ok((true, None)),
            Err(error) => Ok((false, Some(format!("{error}")))),
        }
    }
}

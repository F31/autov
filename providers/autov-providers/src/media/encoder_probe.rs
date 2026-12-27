use super::{
    os_arg,
    process::{cancelled, run_process, tail_text, ProcessRequest},
    FfmpegMediaProvider, APPROVED_VIDEO_ENCODER,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::media_encoder::{
    VideoEncoderCapabilityReport, VideoEncoderKind, VideoEncoderProbe,
};
use autov_contracts::ports::CancelToken;
use std::time::Duration;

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
                os_arg("null"),
                os_arg("-"),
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
                return Ok((
                    false,
                    Some(format!("{error}").chars().take(ERROR_TAIL_CHARS).collect()),
                ))
            }
        };
        if output.success {
            Ok((true, None))
        } else {
            Ok((
                false,
                Some(tail_text(&output.stderr, ERROR_TAIL_CHARS).to_owned()),
            ))
        }
    }
}

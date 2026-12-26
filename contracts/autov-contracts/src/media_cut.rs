use crate::capability::{FileSource, MediaProbeResult};
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::time::{compare_time, Fps, FrameRange, RationalTime, TimeInterval};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MediaCutMode {
    StreamCopyExact,
    StreamCopyApproximate,
    ReencodeExact,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct StreamCopyBoundaryReport {
    pub requested: TimeInterval,
    pub mode: MediaCutMode,
    pub exact: bool,
    pub start_is_keyframe: bool,
    pub end_is_keyframe: bool,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaCutRequest {
    pub source: FileSource,
    pub output_path: String,
    pub interval: TimeInterval,
    pub fps: Fps,
    pub video_codec: String,
    pub mode: MediaCutMode,
    #[serde(default)]
    pub preserve_audio: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaCutResult {
    pub output_path: String,
    pub media_type: String,
    pub boundary: StreamCopyBoundaryReport,
}

impl MediaProbeResult {
    pub fn stream_copy_boundary_report(
        &self,
        requested: TimeInterval,
        allow_approximate: bool,
    ) -> CoreResult<StreamCopyBoundaryReport> {
        let time_base = self.video_time_base.ok_or_else(|| {
            CoreError::new(
                ErrorCode::UnsupportedOperation,
                "stream-copy boundary requires a video time_base",
            )
            .with_stage("media.cut")
        })?;
        if !self.has_video || self.video_keyframe_pts.is_empty() {
            return Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                "stream-copy boundary requires a probed video keyframe list",
            )
            .with_stage("media.cut"));
        }
        let keyframe_matches = |target: RationalTime| -> CoreResult<bool> {
            for pts in &self.video_keyframe_pts {
                let time = RationalTime::new(*pts, time_base.num, time_base.den)?;
                if compare_time(time, target)? == Ordering::Equal {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        let start_is_keyframe = keyframe_matches(requested.start)?;
        let end_is_keyframe = keyframe_matches(requested.end)?;
        let mode = if start_is_keyframe && end_is_keyframe {
            MediaCutMode::StreamCopyExact
        } else if allow_approximate {
            MediaCutMode::StreamCopyApproximate
        } else {
            MediaCutMode::ReencodeExact
        };
        let exact = !matches!(mode, MediaCutMode::StreamCopyApproximate);
        let reason = match mode {
            MediaCutMode::StreamCopyExact => "both boundaries are keyframes".to_owned(),
            MediaCutMode::StreamCopyApproximate => {
                "boundary differs from keyframes; approximate stream copy explicitly requested"
                    .to_owned()
            }
            MediaCutMode::ReencodeExact => {
                "boundary differs from keyframes; exact re-encode selected".to_owned()
            }
        };
        Ok(StreamCopyBoundaryReport {
            requested,
            mode,
            exact,
            start_is_keyframe,
            end_is_keyframe,
            reason,
        })
    }
}

pub fn frame_range_matches_stream_copy(
    report: &StreamCopyBoundaryReport,
    expected: FrameRange,
    fps: crate::time::Fps,
) -> CoreResult<bool> {
    let computed = crate::time::frame_range(report.requested, fps)?;
    Ok(report.exact && computed == expected)
}

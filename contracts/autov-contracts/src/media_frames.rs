use crate::capability::MediaProbeResult;
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::time::{
    compare_time, map_sample_time_to_vfr_frame, DisplayFrame, Fps, RationalTime, TimeError,
    TimeInterval,
};
use std::cmp::Ordering;

pub fn display_frames_from_pts(
    pts: &[i64],
    time_base: Fps,
    last_frame_duration: Option<Fps>,
) -> Result<Vec<DisplayFrame>, TimeError> {
    if pts.is_empty() {
        return Ok(Vec::new());
    }
    let time_of = |value: i64| RationalTime::new(value, time_base.num, time_base.den);
    let mut frames = Vec::with_capacity(pts.len());
    for (index, value) in pts.iter().enumerate() {
        let start = time_of(*value)?;
        let end = if let Some(next) = pts.get(index + 1) {
            time_of(*next)?
        } else if let Some(rate) = last_frame_duration {
            start.checked_add(RationalTime::new(1, rate.den, rate.num)?)?
        } else {
            return Err(TimeError::InvalidDisplayInterval);
        };
        frames.push(DisplayFrame {
            pts: start,
            display_end: end,
        });
    }
    Ok(frames)
}

impl MediaProbeResult {
    pub fn vfr_display_frames(&self) -> CoreResult<Vec<DisplayFrame>> {
        if !self.has_video || self.video_pts.is_empty() {
            return Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                "video display frame mapping requires probed video pts",
            )
            .with_stage("media.vfr"));
        }
        if self.video_pts_truncated {
            return Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                "video pts list was truncated and cannot define a complete display schedule",
            )
            .with_stage("media.vfr"));
        }
        let time_base = self.video_time_base.ok_or_else(|| {
            CoreError::new(
                ErrorCode::UnsupportedOperation,
                "video display frame mapping requires a video time_base",
            )
            .with_stage("media.vfr")
        })?;
        let last_rate = self.avg_frame_rate.or(self.nominal_frame_rate);
        let frames = display_frames_from_pts(&self.video_pts, time_base, last_rate)?;
        if let Some(first) = frames.first() {
            map_sample_time_to_vfr_frame(&frames, first.pts)?;
        }
        Ok(frames)
    }

    pub fn map_time_to_vfr_frame(&self, target: RationalTime) -> CoreResult<usize> {
        let frames = self.vfr_display_frames()?;
        map_sample_time_to_vfr_frame(&frames, target).map_err(CoreError::from)
    }

    pub fn vfr_interval_available(&self, interval: TimeInterval) -> CoreResult<bool> {
        let frames = self.vfr_display_frames()?;
        let Some(first) = frames.first() else {
            return Ok(false);
        };
        let Some(last) = frames.last() else {
            return Ok(false);
        };
        Ok(compare_time(interval.start, first.pts)? != Ordering::Less
            && compare_time(interval.end, last.display_end)? != Ordering::Greater)
    }
}

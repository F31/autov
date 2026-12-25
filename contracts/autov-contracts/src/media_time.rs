use crate::ids::SceneId;
use crate::time::{
    frame_range, sample_range, Fps, FrameRange, RationalTime, SampleRange, TimeError, TimeInterval,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SegmentTimeGrid {
    pub frames: FrameRange,
    pub samples: SampleRange,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TimedSegment {
    pub placement_index: usize,
    pub scene_id: SceneId,
    pub grid: SegmentTimeGrid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AudioDelayCompensation {
    pub presentation: SampleRange,
    pub encoder_delay_samples: u64,
    pub encoder_padding_samples: u64,
    pub encoded_sample_count: u64,
    pub trim_start_samples: u64,
    pub trim_end_samples: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MuxTimestampPlan {
    pub fps: Fps,
    pub sample_rate: u32,
    pub video_first_pts: RationalTime,
    pub audio_first_pts: RationalTime,
    pub audio_timing: AudioDelayCompensation,
}

/// Computes both grids from the same absolute interval, never from independently
/// accumulated segment rounding.
pub fn segment_time_grid(
    interval: TimeInterval,
    fps: Fps,
    sample_rate: u32,
) -> Result<SegmentTimeGrid, TimeError> {
    Ok(SegmentTimeGrid {
        frames: frame_range(interval, fps)?,
        samples: sample_range(interval, sample_rate)?,
    })
}

pub fn audio_delay_compensation(
    presentation: SampleRange,
    encoder_delay_samples: u64,
    encoder_padding_samples: u64,
) -> Result<AudioDelayCompensation, TimeError> {
    if presentation.end_sample_exclusive < presentation.first_sample
        || presentation
            .end_sample_exclusive
            .checked_sub(presentation.first_sample)
            != Some(presentation.sample_count)
    {
        return Err(TimeError::Overflow);
    }
    let encoded_sample_count = presentation
        .sample_count
        .checked_add(encoder_delay_samples)
        .and_then(|value| value.checked_add(encoder_padding_samples))
        .ok_or(TimeError::Overflow)?;
    Ok(AudioDelayCompensation {
        presentation,
        encoder_delay_samples,
        encoder_padding_samples,
        encoded_sample_count,
        trim_start_samples: encoder_delay_samples,
        trim_end_samples: encoder_padding_samples,
    })
}

pub fn mux_timestamp_plan(
    frames: FrameRange,
    presentation: SampleRange,
    fps: Fps,
    sample_rate: u32,
    encoder_delay_samples: u64,
    encoder_padding_samples: u64,
) -> Result<MuxTimestampPlan, TimeError> {
    if sample_rate == 0 {
        return Err(TimeError::InvalidSampleRate);
    }
    fps.validate()?;
    let video_first_pts = RationalTime::new(
        i64::try_from(frames.first_frame).map_err(|_| TimeError::Overflow)?,
        fps.den,
        fps.num,
    )?;
    let audio_first_pts = RationalTime::new(
        i64::try_from(presentation.first_sample).map_err(|_| TimeError::Overflow)?,
        1,
        u64::from(sample_rate),
    )?;
    let audio_timing =
        audio_delay_compensation(presentation, encoder_delay_samples, encoder_padding_samples)?;
    Ok(MuxTimestampPlan {
        fps,
        sample_rate,
        video_first_pts,
        audio_first_pts,
        audio_timing,
    })
}

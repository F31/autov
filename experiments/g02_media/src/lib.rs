//! G02 timing and audio-sample oracle.
//!
//! This crate is an isolated S0 experiment. It owns exact rational time
//! reasoning for frame/sample boundaries and small deterministic fixtures. It
//! is not the production Composition clock and must not be referenced by
//! production crates before the C01/C05 contracts are frozen.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt;

pub mod ffmpeg_support;
pub mod fixtures;
pub mod frame_pattern;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fps {
    pub num: u64,
    pub den: u64,
}

impl Fps {
    pub fn new(num: u64, den: u64) -> Result<Self, TimeError> {
        let fps = Self { num, den };
        fps.validate()?;
        Ok(fps)
    }

    fn validate(&self) -> Result<(), TimeError> {
        if self.num == 0 || self.den == 0 {
            return Err(TimeError::InvalidFps);
        }
        Ok(())
    }

    fn frame_index_ceil(&self, time: RationalTime) -> Result<u64, TimeError> {
        self.validate()?;
        validate_time(time)?;

        let fps_numerator = i128::from(self.num);
        let numerator = i128::from(time.ticks)
            .checked_mul(i128::from(time.timebase_num))
            .and_then(|value| value.checked_mul(fps_numerator))
            .ok_or(TimeError::Overflow)?;
        let denominator = i128::from(time.timebase_den)
            .checked_mul(i128::from(self.den))
            .ok_or(TimeError::Overflow)?;

        ceil_div_nonnegative(numerator, denominator)
    }
}

/// A time value in `ticks * timebase_num / timebase_den` seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RationalTime {
    pub ticks: i64,
    pub timebase_num: u64,
    pub timebase_den: u64,
}

impl RationalTime {
    pub fn new(ticks: i64, timebase_num: u64, timebase_den: u64) -> Result<Self, TimeError> {
        let time = Self {
            ticks,
            timebase_num,
            timebase_den,
        };
        validate_timebase(time)?;
        Ok(time)
    }

    pub fn zero() -> Self {
        Self {
            ticks: 0,
            timebase_num: 1,
            timebase_den: 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeInterval {
    pub start: RationalTime,
    pub end: RationalTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameRange {
    pub first_frame: u64,
    pub end_frame_exclusive: u64,
    pub frame_count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SampleRange {
    pub first_sample: u64,
    pub end_sample_exclusive: u64,
    pub sample_count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayFrame {
    pub pts: RationalTime,
    pub display_end: RationalTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioPulse {
    pub start_sample: u64,
    pub length_samples: u32,
}

pub const PULSE_AMPLITUDE: i16 = 28_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeError {
    InvalidFps,
    InvalidTimebase,
    NegativeTime,
    EmptyInterval,
    ReversedInterval,
    Overflow,
    NonIncreasingPts,
    InvalidDisplayInterval,
    OverlappingFrames,
    NoCoveringFrame,
    InvalidSampleRate,
    UnsortedPulses,
    OverlappingPulses,
    PulseOutOfRange,
}

impl fmt::Display for TimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidFps => "fps numerator and denominator must be positive",
            Self::InvalidTimebase => "timebase numerator and denominator must be positive",
            Self::NegativeTime => "negative time is not accepted",
            Self::EmptyInterval => "time interval is empty",
            Self::ReversedInterval => "time interval end precedes start",
            Self::Overflow => "time arithmetic overflowed",
            Self::NonIncreasingPts => "VFR presentation timestamps must strictly increase",
            Self::InvalidDisplayInterval => "VFR display interval is empty or reversed",
            Self::OverlappingFrames => "VFR display frames overlap",
            Self::NoCoveringFrame => "no VFR display frame covers the target time",
            Self::InvalidSampleRate => "audio sample rate must be positive",
            Self::UnsortedPulses => "audio pulses must be sorted by start sample",
            Self::OverlappingPulses => "audio pulses overlap",
            Self::PulseOutOfRange => "audio pulse exceeds the sample buffer",
        };
        f.write_str(message)
    }
}

impl std::error::Error for TimeError {}

/// Returns the first CFR frame index whose sample time is at or after `time`.
///
/// For a non-negative time `t` this is `ceil(t * fps)` using exact integer
/// arithmetic, matching the half-open interval contract in V0.9.2 §10.3.1.
pub fn frame_index_ceil(time: RationalTime, fps: Fps) -> Result<u64, TimeError> {
    fps.frame_index_ceil(time)
}

/// Selects the CFR frames sampled inside the half-open interval `[start, end)`.
///
/// The result always derives both boundaries from absolute times. It never
/// accumulates independently rounded durations of previous segments.
pub fn frame_range(interval: TimeInterval, fps: Fps) -> Result<FrameRange, TimeError> {
    fps.validate()?;
    validate_time(interval.start)?;
    validate_time(interval.end)?;
    match compare_time(interval.start, interval.end)? {
        Ordering::Equal => return Err(TimeError::EmptyInterval),
        Ordering::Greater => return Err(TimeError::ReversedInterval),
        Ordering::Less => {}
    }

    let first_frame = fps.frame_index_ceil(interval.start)?;
    let end_frame_exclusive = fps.frame_index_ceil(interval.end)?;
    let frame_count = end_frame_exclusive
        .checked_sub(first_frame)
        .ok_or(TimeError::Overflow)?;

    Ok(FrameRange {
        first_frame,
        end_frame_exclusive,
        frame_count,
    })
}

/// Selects audio samples whose sample time falls inside `[start, end)`.
pub fn sample_range(interval: TimeInterval, sample_rate: u32) -> Result<SampleRange, TimeError> {
    if sample_rate == 0 {
        return Err(TimeError::InvalidSampleRate);
    }
    validate_time(interval.start)?;
    validate_time(interval.end)?;
    match compare_time(interval.start, interval.end)? {
        Ordering::Equal => return Err(TimeError::EmptyInterval),
        Ordering::Greater => return Err(TimeError::ReversedInterval),
        Ordering::Less => {}
    }

    let first_sample = ceil_scaled(interval.start, u64::from(sample_rate), 1)?;
    let end_sample_exclusive = ceil_scaled(interval.end, u64::from(sample_rate), 1)?;
    let sample_count = end_sample_exclusive
        .checked_sub(first_sample)
        .ok_or(TimeError::Overflow)?;

    Ok(SampleRange {
        first_sample,
        end_sample_exclusive,
        sample_count,
    })
}

/// Maps a target sample time to the VFR display frame covering it.
///
/// Display frames may have gaps, but must be sorted, non-overlapping and have
/// a positive duration. Duplicate PTS, missing duration and overlaps are
/// rejected instead of guessed.
pub fn map_sample_time_to_vfr_frame(
    frames: &[DisplayFrame],
    target: RationalTime,
) -> Result<usize, TimeError> {
    validate_time(target)?;
    validate_display_frames(frames)?;

    for (index, frame) in frames.iter().enumerate() {
        if compare_time(target, frame.pts)? == Ordering::Less {
            return Err(TimeError::NoCoveringFrame);
        }
        if compare_time(target, frame.display_end)? == Ordering::Less {
            return Ok(index);
        }
    }

    Err(TimeError::NoCoveringFrame)
}

/// Renders deterministic mono 16-bit PCM WAV bytes with fixed-amplitude pulses.
pub fn render_pulse_audio(
    total_samples: u64,
    sample_rate: u32,
    pulses: &[AudioPulse],
) -> Result<Vec<u8>, TimeError> {
    if sample_rate == 0 {
        return Err(TimeError::InvalidSampleRate);
    }

    let sample_count = usize::try_from(total_samples).map_err(|_| TimeError::Overflow)?;
    let mut samples = vec![0_i16; sample_count];
    let mut previous_start = 0_u64;
    let mut previous_end = 0_u64;
    let mut first = true;

    for pulse in pulses {
        let pulse_end = pulse
            .start_sample
            .checked_add(u64::from(pulse.length_samples))
            .ok_or(TimeError::Overflow)?;
        if !first && pulse.start_sample < previous_start {
            return Err(TimeError::UnsortedPulses);
        }
        if !first && pulse.start_sample < previous_end {
            return Err(TimeError::OverlappingPulses);
        }
        if pulse_end > total_samples {
            return Err(TimeError::PulseOutOfRange);
        }

        let start = usize::try_from(pulse.start_sample).map_err(|_| TimeError::Overflow)?;
        let length = usize::try_from(pulse.length_samples).map_err(|_| TimeError::Overflow)?;
        for sample in &mut samples[start..start + length] {
            *sample = PULSE_AMPLITUDE;
        }

        previous_start = pulse.start_sample;
        previous_end = pulse_end;
        first = false;
    }

    encode_pcm16_mono_wav(&samples, sample_rate)
}

pub fn encode_pcm16_mono_wav(samples: &[i16], sample_rate: u32) -> Result<Vec<u8>, TimeError> {
    if sample_rate == 0 {
        return Err(TimeError::InvalidSampleRate);
    }

    let data_length_bytes = samples
        .len()
        .checked_mul(2)
        .and_then(|value| u32::try_from(value).ok())
        .ok_or(TimeError::Overflow)?;
    let riff_size = 36_u32
        .checked_add(data_length_bytes)
        .ok_or(TimeError::Overflow)?;
    let byte_rate = sample_rate.checked_mul(2).ok_or(TimeError::Overflow)?;

    let capacity = usize::try_from(riff_size)
        .ok()
        .and_then(|value| value.checked_add(8))
        .ok_or(TimeError::Overflow)?;
    let mut output = Vec::with_capacity(capacity);
    output.extend_from_slice(b"RIFF");
    push_u32(&mut output, riff_size);
    output.extend_from_slice(b"WAVE");
    output.extend_from_slice(b"fmt ");
    push_u32(&mut output, 16);
    push_u16(&mut output, 1);
    push_u16(&mut output, 1);
    push_u32(&mut output, sample_rate);
    push_u32(&mut output, byte_rate);
    push_u16(&mut output, 2);
    push_u16(&mut output, 16);
    output.extend_from_slice(b"data");
    push_u32(&mut output, data_length_bytes);
    for sample in samples {
        output.extend_from_slice(&sample.to_le_bytes());
    }

    Ok(output)
}

fn validate_display_frames(frames: &[DisplayFrame]) -> Result<(), TimeError> {
    for frame in frames {
        validate_time(frame.pts)?;
        validate_time(frame.display_end)?;
        if compare_time(frame.pts, frame.display_end)? != Ordering::Less {
            return Err(TimeError::InvalidDisplayInterval);
        }
    }

    for pair in frames.windows(2) {
        let previous = pair[0];
        let next = pair[1];
        if compare_time(previous.pts, next.pts)? != Ordering::Less {
            return Err(TimeError::NonIncreasingPts);
        }
        if compare_time(next.pts, previous.display_end)? == Ordering::Less {
            return Err(TimeError::OverlappingFrames);
        }
    }

    Ok(())
}

fn validate_time(time: RationalTime) -> Result<(), TimeError> {
    validate_timebase(time)?;
    if time.ticks < 0 {
        return Err(TimeError::NegativeTime);
    }
    Ok(())
}

fn validate_timebase(time: RationalTime) -> Result<(), TimeError> {
    if time.timebase_num == 0 || time.timebase_den == 0 {
        return Err(TimeError::InvalidTimebase);
    }
    Ok(())
}

fn compare_time(left: RationalTime, right: RationalTime) -> Result<Ordering, TimeError> {
    validate_time(left)?;
    validate_time(right)?;

    let right_denominator = i128::from(right.timebase_den);
    let left_scaled = i128::from(left.ticks)
        .checked_mul(i128::from(left.timebase_num))
        .and_then(|value| value.checked_mul(right_denominator))
        .ok_or(TimeError::Overflow)?;
    let left_denominator = i128::from(left.timebase_den);
    let right_scaled = i128::from(right.ticks)
        .checked_mul(i128::from(right.timebase_num))
        .and_then(|value| value.checked_mul(left_denominator))
        .ok_or(TimeError::Overflow)?;
    Ok(left_scaled.cmp(&right_scaled))
}

fn ceil_scaled(time: RationalTime, numerator: u64, denominator: u64) -> Result<u64, TimeError> {
    validate_time(time)?;
    if numerator == 0 || denominator == 0 {
        return Err(TimeError::InvalidTimebase);
    }
    let numerator_scaled = i128::from(numerator);
    let upper = i128::from(time.ticks)
        .checked_mul(i128::from(time.timebase_num))
        .and_then(|value| value.checked_mul(numerator_scaled))
        .ok_or(TimeError::Overflow)?;
    let lower = i128::from(time.timebase_den)
        .checked_mul(i128::from(denominator))
        .ok_or(TimeError::Overflow)?;
    ceil_div_nonnegative(upper, lower)
}

fn ceil_div_nonnegative(numerator: i128, denominator: i128) -> Result<u64, TimeError> {
    if denominator <= 0 {
        return Err(TimeError::InvalidTimebase);
    }
    if numerator < 0 {
        return Err(TimeError::NegativeTime);
    }
    let quotient = numerator / denominator;
    let remainder = numerator % denominator;
    let result = if remainder == 0 {
        quotient
    } else {
        quotient.checked_add(1).ok_or(TimeError::Overflow)?
    };
    u64::try_from(result).map_err(|_| TimeError::Overflow)
}

fn push_u16(output: &mut Vec<u8>, value: u16) {
    output.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(output: &mut Vec<u8>, value: u32) {
    output.extend_from_slice(&value.to_le_bytes());
}

use crate::error::{CoreError, ErrorCode};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt;

/// Rational frame rate. Frame times are never accumulated as floats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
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

    pub fn validate(&self) -> Result<(), TimeError> {
        if self.num == 0 || self.den == 0 {
            return Err(TimeError::InvalidFps);
        }
        Ok(())
    }

    pub fn frame_index_ceil(&self, time: RationalTime) -> Result<u64, TimeError> {
        self.validate()?;
        validate_time(time)?;
        let numerator = i128::from(time.ticks)
            .checked_mul(i128::from(time.timebase_num))
            .and_then(|value| value.checked_mul(i128::from(self.num)))
            .ok_or(TimeError::Overflow)?;
        let denominator = i128::from(time.timebase_den)
            .checked_mul(i128::from(self.den))
            .ok_or(TimeError::Overflow)?;
        ceil_div_nonnegative(numerator, denominator)
    }

    /// Exact seconds per frame as a rational.
    pub fn frame_duration(&self) -> RationalTime {
        RationalTime {
            ticks: self.den as i64,
            timebase_num: 1,
            timebase_den: self.num.max(1),
        }
    }
}

/// A time value in `ticks * timebase_num / timebase_den` seconds. Times in
/// Base are non-negative; negative source PTS are rejected rather than
/// silently clamped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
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
        validate_time(time)?;
        Ok(time)
    }

    pub fn zero() -> Self {
        Self {
            ticks: 0,
            timebase_num: 1,
            timebase_den: 1,
        }
    }

    pub fn from_seconds(seconds: i64) -> Self {
        Self {
            ticks: seconds,
            timebase_num: 1,
            timebase_den: 1,
        }
    }

    pub fn from_millis(millis: i64) -> Result<Self, TimeError> {
        Self::new(millis, 1, 1_000)
    }

    pub fn validate(&self) -> Result<(), TimeError> {
        validate_time(*self)
    }

    /// Exact sum. The result may use a larger common timebase so that no
    /// fraction is lost.
    pub fn checked_add(self, other: Self) -> Result<Self, TimeError> {
        validate_time(self)?;
        validate_time(other)?;
        let common_den = lcm(self.timebase_den, other.timebase_den).ok_or(TimeError::Overflow)?;
        let left_scale = i128::from(self.timebase_num)
            .checked_mul(i128::from(common_den / self.timebase_den))
            .ok_or(TimeError::Overflow)?;
        let right_scale = i128::from(other.timebase_num)
            .checked_mul(i128::from(common_den / other.timebase_den))
            .ok_or(TimeError::Overflow)?;
        let total = i128::from(self.ticks)
            .checked_mul(left_scale)
            .and_then(|value| {
                i128::from(other.ticks)
                    .checked_mul(right_scale)
                    .and_then(|right| value.checked_add(right))
            })
            .ok_or(TimeError::Overflow)?;
        let ticks = i64::try_from(total).map_err(|_| TimeError::Overflow)?;
        Self::new(ticks, 1, common_den)
    }

    /// Exact subtraction, used for local scene time. Negative results are
    /// rejected.
    pub fn checked_sub(self, other: Self) -> Result<Self, TimeError> {
        validate_time(self)?;
        validate_time(other)?;
        let common_den = lcm(self.timebase_den, other.timebase_den).ok_or(TimeError::Overflow)?;
        let left = i128::from(self.ticks)
            .checked_mul(i128::from(self.timebase_num))
            .and_then(|value| value.checked_mul(i128::from(common_den / self.timebase_den)))
            .ok_or(TimeError::Overflow)?;
        let right = i128::from(other.ticks)
            .checked_mul(i128::from(other.timebase_num))
            .and_then(|value| value.checked_mul(i128::from(common_den / other.timebase_den)))
            .ok_or(TimeError::Overflow)?;
        let total = left.checked_sub(right).ok_or(TimeError::Overflow)?;
        let ticks = i64::try_from(total).map_err(|_| TimeError::Overflow)?;
        Self::new(ticks, 1, common_den)
    }

    pub fn seconds_f64(self) -> f64 {
        self.ticks as f64 * self.timebase_num as f64 / self.timebase_den as f64
    }

    pub fn compare_exact(self, other: Self) -> Result<Ordering, TimeError> {
        compare_time(self, other)
    }

    pub fn checked_mul_ratio(self, numerator: u64, denominator: u64) -> Result<Self, TimeError> {
        validate_time(self)?;
        if denominator == 0 {
            return Err(TimeError::InvalidTimebase);
        }
        if numerator == 0 || self.ticks == 0 {
            return Ok(Self::zero());
        }
        let mut numerator_value = i128::from(self.ticks)
            .checked_mul(i128::from(self.timebase_num))
            .and_then(|value| value.checked_mul(i128::from(numerator)))
            .ok_or(TimeError::Overflow)?;
        let mut denominator_value = i128::from(self.timebase_den)
            .checked_mul(i128::from(denominator))
            .ok_or(TimeError::Overflow)?;
        let divisor = gcd_i128(numerator_value, denominator_value);
        numerator_value /= divisor;
        denominator_value /= divisor;
        Ok(Self::new(
            i64::try_from(numerator_value).map_err(|_| TimeError::Overflow)?,
            1,
            u64::try_from(denominator_value).map_err(|_| TimeError::Overflow)?,
        )?)
    }
}

impl Default for RationalTime {
    fn default() -> Self {
        Self::zero()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlaybackSpeed {
    pub numerator: u32,
    pub denominator: u32,
}

impl Default for PlaybackSpeed {
    fn default() -> Self {
        Self {
            numerator: 1,
            denominator: 1,
        }
    }
}

impl PlaybackSpeed {
    pub fn new(numerator: u32, denominator: u32) -> Result<Self, TimeError> {
        let speed = Self {
            numerator,
            denominator,
        };
        speed.validate()?;
        Ok(speed)
    }

    pub fn validate(&self) -> Result<(), TimeError> {
        if self.numerator == 0 || self.denominator == 0 {
            return Err(TimeError::InvalidSpeed);
        }
        Ok(())
    }

    /// A source interval of this length occupies this much timeline time.
    pub fn timeline_duration(&self, source: TimeInterval) -> Result<RationalTime, TimeError> {
        self.validate()?;
        source
            .duration()?
            .checked_mul_ratio(u64::from(self.denominator), u64::from(self.numerator))
    }

    pub fn source_elapsed_to_timeline(
        &self,
        elapsed: RationalTime,
    ) -> Result<RationalTime, TimeError> {
        self.validate()?;
        elapsed.checked_mul_ratio(u64::from(self.denominator), u64::from(self.numerator))
    }

    pub fn timeline_elapsed_to_source(
        &self,
        elapsed: RationalTime,
    ) -> Result<RationalTime, TimeError> {
        self.validate()?;
        elapsed.checked_mul_ratio(u64::from(self.numerator), u64::from(self.denominator))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TimeInterval {
    pub start: RationalTime,
    pub end: RationalTime,
}

impl TimeInterval {
    pub fn new(start: RationalTime, end: RationalTime) -> Result<Self, TimeError> {
        validate_time(start)?;
        validate_time(end)?;
        if compare_time(start, end)? != Ordering::Less {
            return Err(TimeError::EmptyInterval);
        }
        Ok(Self { start, end })
    }

    pub fn duration(&self) -> Result<RationalTime, TimeError> {
        self.end.checked_sub(self.start)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FrameRange {
    pub first_frame: u64,
    pub end_frame_exclusive: u64,
    pub frame_count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SampleRange {
    pub first_sample: u64,
    pub end_sample_exclusive: u64,
    pub sample_count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DisplayFrame {
    pub pts: RationalTime,
    pub display_end: RationalTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AudioPulse {
    pub start_sample: u64,
    pub length_samples: u32,
}

pub const PULSE_AMPLITUDE: i16 = 28_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, schemars::JsonSchema)]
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
    InvalidSpeed,
    UnsortedPulses,
    OverlappingPulses,
    PulseOutOfRange,
}

impl fmt::Display for TimeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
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
            Self::InvalidSpeed => "playback speed numerator and denominator must be positive",
            Self::UnsortedPulses => "audio pulses must be sorted by start sample",
            Self::OverlappingPulses => "audio pulses overlap",
            Self::PulseOutOfRange => "audio pulse exceeds the sample buffer",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for TimeError {}

impl From<TimeError> for CoreError {
    fn from(error: TimeError) -> Self {
        CoreError::new(ErrorCode::ValidationFailed, error.to_string()).with_stage("time")
    }
}

pub fn frame_index_ceil(time: RationalTime, fps: Fps) -> Result<u64, TimeError> {
    fps.frame_index_ceil(time)
}

/// Selects CFR frames sampled inside the half-open interval `[start, end)`.
/// Both boundaries derive from absolute time, never from accumulated segment
/// rounding.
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

/// Maps a target time to the sorted, non-overlapping VFR display frame that
/// covers it. Gaps and malformed display timestamps are rejected.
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

pub fn compare_time(left: RationalTime, right: RationalTime) -> Result<Ordering, TimeError> {
    validate_time(left)?;
    validate_time(right)?;
    let left_scaled = i128::from(left.ticks)
        .checked_mul(i128::from(left.timebase_num))
        .and_then(|value| value.checked_mul(i128::from(right.timebase_den)))
        .ok_or(TimeError::Overflow)?;
    let right_scaled = i128::from(right.ticks)
        .checked_mul(i128::from(right.timebase_num))
        .and_then(|value| value.checked_mul(i128::from(left.timebase_den)))
        .ok_or(TimeError::Overflow)?;
    Ok(left_scaled.cmp(&right_scaled))
}

fn ceil_scaled(time: RationalTime, numerator: u64, denominator: u64) -> Result<u64, TimeError> {
    validate_time(time)?;
    if numerator == 0 || denominator == 0 {
        return Err(TimeError::InvalidTimebase);
    }
    let upper = i128::from(time.ticks)
        .checked_mul(i128::from(time.timebase_num))
        .and_then(|value| value.checked_mul(i128::from(numerator)))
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

fn gcd(mut left: u64, mut right: u64) -> u64 {
    while right != 0 {
        let remainder = left % right;
        left = right;
        right = remainder;
    }
    left
}

fn gcd_i128(mut left: i128, mut right: i128) -> i128 {
    left = left.abs();
    right = right.abs();
    while right != 0 {
        let remainder = left % right;
        left = right;
        right = remainder;
    }
    left.max(1)
}

fn lcm(left: u64, right: u64) -> Option<u64> {
    if left == 0 || right == 0 {
        return Some(0);
    }
    let gcd = gcd(left, right);
    (left / gcd).checked_mul(right)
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
        if compare_time(pair[0].pts, pair[1].pts)? != Ordering::Less {
            return Err(TimeError::NonIncreasingPts);
        }
        if compare_time(pair[1].pts, pair[0].display_end)? == Ordering::Less {
            return Err(TimeError::OverlappingFrames);
        }
    }
    Ok(())
}

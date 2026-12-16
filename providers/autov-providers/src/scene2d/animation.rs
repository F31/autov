//! Exact frame-time keyframe evaluation for the supported 2D properties.

use autov_contracts::composition::{AnimationProperty, Keyframe};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::time::{compare_time, RationalTime};
use std::cmp::Ordering;

/// Keyframes must be non-empty, finite and strictly ordered in local time.
/// The contract already rejects unordered keyframes during validation; this is
/// a defensive re-check so a malformed `RenderSpec` fails with a clear error.
pub(crate) fn validate_keyframes(
    keyframes: &[Keyframe],
    layer_id: &str,
    property: AnimationProperty,
) -> CoreResult<()> {
    if keyframes.is_empty() {
        return Err(CoreError::validation(format!(
            "animation on layer {layer_id} property {property:?} has no keyframes"
        ))
        .with_stage("scene2d.animation"));
    }
    for keyframe in keyframes {
        keyframe.time.validate()?;
        if !keyframe.value.is_finite() {
            return Err(CoreError::validation(format!(
                "animation on layer {layer_id} property {property:?} has a non-finite keyframe value"
            ))
            .with_stage("scene2d.animation"));
        }
    }
    for pair in keyframes.windows(2) {
        if compare_time(pair[0].time, pair[1].time)? != Ordering::Less {
            return Err(CoreError::validation(format!(
                "animation on layer {layer_id} property {property:?} keyframes must be strictly ordered in local time"
            ))
            .with_stage("scene2d.animation"));
        }
    }
    Ok(())
}

/// Samples the animation at the exact scene-local time. Values before the
/// first keyframe and after the last keyframe hold the boundary value.
/// Between two keyframes the interpolation is linear; the contract has no
/// easing field, so any other easing cannot be represented or silently
/// approximated.
pub(crate) fn sample(keyframes: &[Keyframe], local_time: RationalTime) -> CoreResult<f32> {
    let first = keyframes.first().ok_or_else(|| {
        CoreError::new(ErrorCode::ValidationFailed, "animation has no keyframes")
            .with_stage("scene2d.animation")
    })?;
    if compare_time(local_time, first.time)? != Ordering::Greater {
        return Ok(first.value);
    }
    let last = keyframes.last().ok_or_else(|| {
        CoreError::new(ErrorCode::ValidationFailed, "animation has no keyframes")
            .with_stage("scene2d.animation")
    })?;
    if compare_time(local_time, last.time)? != Ordering::Less {
        return Ok(last.value);
    }

    for pair in keyframes.windows(2) {
        let left = &pair[0];
        let right = &pair[1];
        if compare_time(local_time, right.time)? == Ordering::Less {
            let elapsed = local_time.checked_sub(left.time)?;
            let span = right.time.checked_sub(left.time)?;
            let progress = exact_progress(elapsed, span)?;
            let value =
                f64::from(left.value) + (f64::from(right.value) - f64::from(left.value)) * progress;
            return Ok(value as f32);
        }
    }

    Ok(last.value)
}

/// Returns `elapsed / span` as an f64 derived from exact integer arithmetic.
fn exact_progress(elapsed: RationalTime, span: RationalTime) -> CoreResult<f64> {
    let numerator = i128::from(elapsed.ticks)
        .checked_mul(i128::from(elapsed.timebase_num))
        .and_then(|value| value.checked_mul(i128::from(span.timebase_den)))
        .ok_or_else(|| {
            CoreError::validation("keyframe interpolation ratio overflowed")
                .with_stage("scene2d.animation")
        })?;
    let denominator = i128::from(elapsed.timebase_den)
        .checked_mul(i128::from(span.ticks))
        .and_then(|value| value.checked_mul(i128::from(span.timebase_num)))
        .ok_or_else(|| {
            CoreError::validation("keyframe interpolation ratio overflowed")
                .with_stage("scene2d.animation")
        })?;
    if denominator <= 0 {
        return Err(
            CoreError::validation("keyframe interpolation span must be positive")
                .with_stage("scene2d.animation"),
        );
    }
    Ok(numerator as f64 / denominator as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keyframe(ticks: i64, denominator: u64, value: f32) -> Keyframe {
        Keyframe {
            time: RationalTime::new(ticks, 1, denominator).expect("valid keyframe time"),
            value,
        }
    }

    #[test]
    fn linear_sampling_uses_exact_local_time() {
        let frames = vec![keyframe(0, 10, 0.0), keyframe(10, 10, 100.0)];
        let sample_at = |ticks: i64| {
            sample(
                &frames,
                RationalTime::new(ticks, 1, 10).expect("valid time"),
            )
            .expect("sample succeeds")
        };
        assert_eq!(sample_at(0), 0.0);
        assert_eq!(sample_at(5), 50.0);
        assert_eq!(sample_at(10), 100.0);
    }

    #[test]
    fn sampling_holds_boundary_values_outside_the_keyframes() {
        let frames = vec![keyframe(2, 10, 7.0), keyframe(4, 10, 9.0)];
        let before = sample(&frames, RationalTime::new(0, 1, 10).expect("valid time"))
            .expect("sample succeeds");
        let after = sample(&frames, RationalTime::new(100, 1, 10).expect("valid time"))
            .expect("sample succeeds");
        assert_eq!(before, 7.0);
        assert_eq!(after, 9.0);
    }

    #[test]
    fn single_keyframe_is_constant() {
        let frames = vec![keyframe(3, 10, -4.5)];
        let value = sample(&frames, RationalTime::new(3, 1, 10).expect("valid time"))
            .expect("sample succeeds");
        assert_eq!(value, -4.5);
    }

    #[test]
    fn unordered_keyframes_and_non_finite_values_are_rejected() {
        let unordered = vec![keyframe(5, 10, 0.0), keyframe(5, 10, 1.0)];
        assert!(validate_keyframes(&unordered, "layer", AnimationProperty::X).is_err());
        let mut keyframes = vec![keyframe(0, 10, 0.0)];
        keyframes[0].value = f32::NAN;
        assert!(validate_keyframes(&keyframes, "layer", AnimationProperty::Opacity).is_err());
    }
}

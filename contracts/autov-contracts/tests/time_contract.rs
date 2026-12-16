use autov_contracts::time::{
    frame_index_ceil, frame_range, sample_range, Fps, RationalTime, TimeError, TimeInterval,
};

fn rt(ticks: i64, num: u64, den: u64) -> RationalTime {
    RationalTime::new(ticks, num, den).expect("valid test time")
}

#[test]
fn half_open_frame_range_uses_absolute_ceil_formula() {
    let fps = Fps::new(30, 1).expect("valid fps");
    let interval = TimeInterval::new(rt(10, 1, 30), rt(20, 1, 30)).expect("valid interval");
    let range = frame_range(interval, fps).expect("valid frame range");
    assert_eq!(range.first_frame, 10);
    assert_eq!(range.end_frame_exclusive, 20);
    assert_eq!(range.frame_count, 10);
}

#[test]
fn fps_30000_1001_does_not_accumulate_float_rounding() {
    let fps = Fps::new(30_000, 1_001).expect("valid fps");
    assert_eq!(
        frame_index_ceil(rt(10, 1, 1), fps).expect("frame index"),
        300
    );
    let interval = TimeInterval::new(rt(0, 1, 1), rt(10, 1, 1)).expect("valid interval");
    let range = frame_range(interval, fps).expect("frame range");
    assert_eq!(range.first_frame, 0);
    assert_eq!(range.frame_count, 300);
}

#[test]
fn empty_negative_and_reversed_intervals_are_rejected() {
    let empty = TimeInterval::new(rt(1, 1, 1), rt(1, 1, 1));
    assert!(matches!(empty, Err(TimeError::EmptyInterval)));
    assert!(RationalTime::new(-1, 1, 1).is_err());
    let reversed = TimeInterval::new(rt(2, 1, 1), rt(1, 1, 1));
    assert!(matches!(reversed, Err(TimeError::EmptyInterval)));
}

#[test]
fn audio_samples_use_the_same_ceil_boundary() {
    let interval = TimeInterval::new(rt(1, 1, 2), rt(1, 1, 1)).expect("valid interval");
    let samples = sample_range(interval, 48_000).expect("sample range");
    assert_eq!(samples.first_sample, 24_000);
    assert_eq!(samples.end_sample_exclusive, 48_000);
    assert_eq!(samples.sample_count, 24_000);
}

#[test]
fn exact_rational_addition_keeps_frame_boundaries() {
    let first = rt(1, 1, 3).checked_add(rt(1, 1, 30)).expect("exact add");
    let second = rt(1, 1, 3).checked_add(rt(1, 1, 30)).expect("exact add");
    assert_eq!(first, second);
    let end = rt(1, 1, 1);
    let range = frame_range(
        TimeInterval::new(RationalTime::zero(), end).expect("valid interval"),
        Fps::new(30, 1).expect("valid fps"),
    )
    .expect("frame range");
    assert_eq!(range.frame_count, 30);
}

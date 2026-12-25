use autov_contracts::composition::{ResolvedScenePlacement, ResolvedTimeline};
use autov_contracts::ids::SceneId;
use autov_contracts::media_time::{
    audio_delay_compensation, mux_timestamp_plan, segment_time_grid,
};
use autov_contracts::time::{
    compare_time, map_sample_time_to_vfr_frame, sample_range, DisplayFrame, Fps, FrameRange,
    RationalTime, SampleRange, TimeError, TimeInterval,
};
use std::cmp::Ordering;

fn rt(ticks: i64, num: u64, den: u64) -> RationalTime {
    RationalTime::new(ticks, num, den).expect("time")
}

#[test]
fn resolved_timeline_segments_use_absolute_frame_and_sample_grids() {
    let fps = Fps::new(30_000, 1001).expect("fps");
    let mid = rt(1, 1, 3);
    let end = rt(2, 1, 3);
    let timeline = ResolvedTimeline {
        placements: vec![
            ResolvedScenePlacement {
                scene_id: SceneId::new("scene-a").expect("id"),
                start: RationalTime::zero(),
                end: mid,
                duration: mid,
                placement_index: 0,
            },
            ResolvedScenePlacement {
                scene_id: SceneId::new("scene-b").expect("id"),
                start: mid,
                end,
                duration: end.checked_sub(mid).expect("duration"),
                placement_index: 1,
            },
        ],
        total_duration: end,
    };
    let grids = timeline.segment_time_grids(fps, 48_000).expect("grids");
    assert_eq!(grids.len(), 2);
    assert_eq!(grids[0].placement_index, 0);
    assert_eq!(
        grids[0].grid.frames,
        FrameRange {
            first_frame: 0,
            end_frame_exclusive: 10,
            frame_count: 10,
        }
    );
    assert_eq!(
        grids[1].grid.frames,
        FrameRange {
            first_frame: 10,
            end_frame_exclusive: 20,
            frame_count: 10,
        }
    );
    assert_eq!(
        grids[0].grid.samples,
        SampleRange {
            first_sample: 0,
            end_sample_exclusive: 16_000,
            sample_count: 16_000,
        }
    );
    assert_eq!(
        grids[1].grid.samples,
        SampleRange {
            first_sample: 16_000,
            end_sample_exclusive: 32_000,
            sample_count: 16_000,
        }
    );
}

#[test]
fn audio_encoder_delay_and_padding_are_trimmed_and_recorded() {
    let samples = sample_range(
        TimeInterval::new(rt(0, 1, 1), rt(1, 1, 3)).expect("interval"),
        48_000,
    )
    .expect("samples");
    let compensated = audio_delay_compensation(samples, 1024, 288).expect("compensation");
    assert_eq!(compensated.presentation, samples);
    assert_eq!(
        compensated.encoded_sample_count,
        samples.sample_count + 1024 + 288
    );
    assert_eq!(compensated.trim_start_samples, 1024);
    assert_eq!(compensated.trim_end_samples, 288);
    assert_eq!(compensated.presentation.first_sample, 0);
}

#[test]
fn mux_timestamp_plan_records_exact_first_pts_for_both_streams() {
    let fps = Fps::new(30_000, 1001).expect("fps");
    let frames = FrameRange {
        first_frame: 10,
        end_frame_exclusive: 20,
        frame_count: 10,
    };
    let samples = SampleRange {
        first_sample: 16_000,
        end_sample_exclusive: 32_000,
        sample_count: 16_000,
    };
    let plan = mux_timestamp_plan(frames, samples, fps, 48_000, 1024, 288).expect("timestamp plan");
    assert!(compare_time(plan.video_first_pts, rt(10, 1001, 30_000)).unwrap() == Ordering::Equal);
    assert!(compare_time(plan.audio_first_pts, rt(16_000, 1, 48_000)).unwrap() == Ordering::Equal);
    assert_eq!(plan.audio_timing.encoded_sample_count, 17_312);
    assert_eq!(plan.audio_timing.trim_start_samples, 1024);
    assert_eq!(plan.audio_timing.trim_end_samples, 288);
}

#[test]
fn empty_segments_negative_times_and_timestamp_overflow_are_rejected() {
    let fps = Fps::new(30, 1).expect("fps");
    let empty = TimeInterval {
        start: RationalTime::zero(),
        end: RationalTime::zero(),
    };
    assert_eq!(
        segment_time_grid(empty, fps, 48_000),
        Err(TimeError::EmptyInterval)
    );
    let negative = RationalTime {
        ticks: -1,
        timebase_num: 1,
        timebase_den: 1,
    };
    assert_eq!(
        segment_time_grid(
            TimeInterval {
                start: negative,
                end: RationalTime::zero(),
            },
            fps,
            48_000,
        ),
        Err(TimeError::NegativeTime)
    );
    let maximal = SampleRange {
        first_sample: 0,
        end_sample_exclusive: u64::MAX,
        sample_count: u64::MAX,
    };
    assert_eq!(
        audio_delay_compensation(maximal, 1, 0),
        Err(TimeError::Overflow)
    );
    assert_eq!(
        mux_timestamp_plan(
            FrameRange {
                first_frame: u64::MAX,
                end_frame_exclusive: u64::MAX,
                frame_count: 0,
            },
            SampleRange {
                first_sample: 0,
                end_sample_exclusive: 1,
                sample_count: 1,
            },
            fps,
            48_000,
            0,
            0,
        ),
        Err(TimeError::Overflow)
    );
}

#[test]
fn vfr_display_intervals_map_to_the_g02_30000_fps_target_sequence() {
    let pts_ticks = [
        0_i64, 1000, 2000, 4000, 5000, 6000, 8000, 9000, 10000, 12000, 13000, 14000, 16000,
    ];
    let frames: Vec<DisplayFrame> = pts_ticks
        .iter()
        .enumerate()
        .map(|(index, ticks)| DisplayFrame {
            pts: rt(*ticks, 1, 30_000),
            display_end: rt(
                pts_ticks.get(index + 1).copied().unwrap_or(17_000),
                1,
                30_000,
            ),
        })
        .collect();
    let expected = [0_usize, 1, 2, 2, 3, 4, 5, 5, 6, 7, 8, 8, 9, 10, 11, 11];
    for (index, expected_source) in expected.iter().enumerate() {
        let target = rt(i64::try_from(index).expect("index") * 1000, 1, 30_000);
        assert_eq!(
            map_sample_time_to_vfr_frame(&frames, target).expect("VFR mapping"),
            *expected_source
        );
    }
}

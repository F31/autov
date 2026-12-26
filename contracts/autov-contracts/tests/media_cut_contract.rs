use autov_contracts::capability::MediaProbeResult;
use autov_contracts::media_cut::{frame_range_matches_stream_copy, MediaCutMode};
use autov_contracts::time::{Fps, FrameRange, RationalTime, TimeInterval};

fn rt(seconds: i64) -> RationalTime {
    RationalTime::new(seconds, 1, 1).expect("time")
}

fn probe(keyframes: Vec<i64>) -> MediaProbeResult {
    MediaProbeResult {
        has_video: true,
        has_audio: false,
        duration_ms: 60_000,
        width: Some(1920),
        height: Some(1080),
        frame_rate: Some(Fps::new(30, 1).expect("fps")),
        video_codec: Some("h264".to_owned()),
        audio_codec: None,
        sample_rate: None,
        avg_frame_rate: Some(Fps::new(30, 1).expect("fps")),
        video_time_base: Some(Fps::new(1, 15_360).expect("timebase")),
        audio_time_base: None,
        video_keyframe_pts: keyframes,
        video_keyframe_pts_truncated: false,
        video_pts: vec![0, 15_360, 30_720],
        video_pts_truncated: false,
        nominal_frame_rate: Some(Fps::new(30, 1).expect("fps")),
        frame_rate_is_variable: false,
    }
}

#[test]
fn keyframe_aligned_boundaries_allow_exact_stream_copy() {
    let result = probe(vec![0, 15_360, 30_720]);
    let report = result
        .stream_copy_boundary_report(TimeInterval::new(rt(0), rt(2)).expect("interval"), false)
        .expect("report");
    assert_eq!(report.mode, MediaCutMode::StreamCopyExact);
    assert!(report.exact);
    assert!(report.start_is_keyframe);
    assert!(report.end_is_keyframe);
}

#[test]
fn non_keyframe_boundary_is_marked_approximate_or_reencoded() {
    let result = probe(vec![0, 15_360, 30_720]);
    let interval = TimeInterval::new(rt(0), rt(3)).expect("interval");
    let reencode = result
        .stream_copy_boundary_report(interval, false)
        .expect("report");
    assert_eq!(reencode.mode, MediaCutMode::ReencodeExact);
    assert!(reencode.exact);
    assert!(!reencode.end_is_keyframe);
    let approximate = result
        .stream_copy_boundary_report(interval, true)
        .expect("report");
    assert_eq!(approximate.mode, MediaCutMode::StreamCopyApproximate);
    assert!(!approximate.exact);
}

#[test]
fn stream_copy_report_rejects_missing_keyframes_and_checks_frame_range() {
    let no_keyframes = probe(Vec::new());
    assert!(no_keyframes
        .stream_copy_boundary_report(TimeInterval::new(rt(0), rt(2)).expect("interval"), false,)
        .is_err());
    let report = probe(vec![0, 15_360, 30_720])
        .stream_copy_boundary_report(TimeInterval::new(rt(0), rt(2)).expect("interval"), false)
        .expect("report");
    assert!(frame_range_matches_stream_copy(
        &report,
        FrameRange {
            first_frame: 0,
            end_frame_exclusive: 60,
            frame_count: 60,
        },
        Fps::new(30, 1).expect("fps"),
    )
    .expect("match"));
}

#[test]
fn probed_vfr_pts_drive_the_g02_display_frame_mapping() {
    let pts_ticks = [
        0_i64, 1000, 2000, 4000, 5000, 6000, 8000, 9000, 10000, 12000, 13000, 14000, 16000,
    ];
    let mut probed = probe(vec![0, 5000, 15000]);
    probed.video_pts = pts_ticks.to_vec();
    probed.video_time_base = Some(Fps::new(1, 30_000).expect("timebase"));
    probed.avg_frame_rate = Some(Fps::new(30, 1).expect("avg fps"));
    probed.nominal_frame_rate = Some(Fps::new(30_000, 1001).expect("nominal fps"));
    probed.frame_rate_is_variable = true;
    let frames = probed.vfr_display_frames().expect("display frames");
    assert_eq!(frames.len(), 13);
    let expected = [0_usize, 1, 2, 2, 3, 4, 5, 5, 6, 7, 8, 8, 9, 10, 11, 11];
    for (index, source) in expected.iter().enumerate() {
        let target = RationalTime::new(index as i64 * 1000, 1, 30_000).expect("target");
        assert_eq!(
            probed.map_time_to_vfr_frame(target).expect("mapping"),
            *source
        );
    }
    let whole = TimeInterval::new(
        RationalTime::zero(),
        RationalTime::new(17_000, 1, 30_000).expect("end"),
    )
    .expect("interval");
    assert!(probed.vfr_interval_available(whole).expect("coverage"));
}

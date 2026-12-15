use autov_g02_media::{
    encode_pcm16_mono_wav, frame_index_ceil, frame_range, map_sample_time_to_vfr_frame,
    render_pulse_audio, sample_range, AudioPulse, DisplayFrame, Fps, FrameRange, RationalTime,
    SampleRange, TimeError, TimeInterval, PULSE_AMPLITUDE,
};

fn time(ticks: i64, timebase_num: u64, timebase_den: u64) -> RationalTime {
    RationalTime::new(ticks, timebase_num, timebase_den).expect("valid time")
}

fn interval(start: RationalTime, end: RationalTime) -> TimeInterval {
    TimeInterval { start, end }
}

#[test]
fn half_open_interval_uses_exact_ceil_at_both_boundaries() {
    let fps = Fps::new(30, 1).expect("valid fps");
    let range = frame_range(interval(time(1, 1, 3), time(2, 1, 3)), fps).expect("valid interval");

    assert_eq!(
        range,
        FrameRange {
            first_frame: 10,
            end_frame_exclusive: 20,
            frame_count: 10,
        }
    );
}

#[test]
fn ntsc_rate_uses_rational_arithmetic_without_float_accumulation() {
    let fps = Fps::new(30_000, 1_001).expect("valid fps");
    let full_second = frame_range(
        interval(time(0, 1, 1_000_000), time(1_000_000, 1, 1_000_000)),
        fps,
    )
    .expect("valid interval");
    assert_eq!(
        full_second,
        FrameRange {
            first_frame: 0,
            end_frame_exclusive: 30,
            frame_count: 30,
        }
    );

    let next_second = frame_range(
        interval(time(1_000_000, 1, 1_000_000), time(2_000_000, 1, 1_000_000)),
        fps,
    )
    .expect("valid interval");
    assert_eq!(
        next_second,
        FrameRange {
            first_frame: 30,
            end_frame_exclusive: 60,
            frame_count: 30,
        }
    );
}

#[test]
fn interval_shorter_than_one_frame_selects_zero_frames() {
    let fps = Fps::new(30, 1).expect("valid fps");
    let range =
        frame_range(interval(time(1, 1, 100), time(2, 1, 100)), fps).expect("valid interval");

    assert_eq!(range.first_frame, 1);
    assert_eq!(range.end_frame_exclusive, 1);
    assert_eq!(range.frame_count, 0);
}

#[test]
fn different_timebases_compare_exactly() {
    let fps = Fps::new(30, 1).expect("valid fps");
    let range =
        frame_range(interval(time(0, 1, 1_000), time(1, 1, 1)), fps).expect("valid interval");

    assert_eq!(range.frame_count, 30);
}

#[test]
fn frame_index_ceil_matches_the_half_open_contract() {
    let fps = Fps::new(30, 1).expect("valid fps");
    assert_eq!(frame_index_ceil(time(0, 1, 1), fps).unwrap(), 0);
    assert_eq!(frame_index_ceil(time(1, 1, 30), fps).unwrap(), 1);
    assert_eq!(frame_index_ceil(time(1, 1, 3), fps).unwrap(), 10);
}

#[test]
fn negative_empty_and_reversed_intervals_are_rejected() {
    let fps = Fps::new(30, 1).expect("valid fps");

    let negative = frame_range(interval(time(-1, 1, 1), time(1, 1, 1)), fps)
        .expect_err("negative time must fail");
    assert_eq!(negative, TimeError::NegativeTime);

    let empty = frame_range(interval(time(1, 1, 1), time(1, 1, 1)), fps)
        .expect_err("empty interval must fail");
    assert_eq!(empty, TimeError::EmptyInterval);

    let reversed = frame_range(interval(time(2, 1, 1), time(1, 1, 1)), fps)
        .expect_err("reversed interval must fail");
    assert_eq!(reversed, TimeError::ReversedInterval);
}

#[test]
fn audio_sample_grid_uses_absolute_time_and_ceiling() {
    let range =
        sample_range(interval(time(1, 1, 3), time(2, 1, 3)), 48_000).expect("valid audio interval");

    assert_eq!(
        range,
        SampleRange {
            first_sample: 16_000,
            end_sample_exclusive: 32_000,
            sample_count: 16_000,
        }
    );
}

#[test]
fn audio_sample_interval_shorter_than_a_sample_selects_zero_samples() {
    let range = sample_range(interval(time(1, 1, 100_000), time(2, 1, 100_000)), 48_000)
        .expect("valid audio interval");

    assert_eq!(range.first_sample, 1);
    assert_eq!(range.end_sample_exclusive, 1);
    assert_eq!(range.sample_count, 0);
}

#[test]
fn vfr_gap_has_no_covering_frame() {
    let frames = vec![
        DisplayFrame {
            pts: time(0, 1, 1_000),
            display_end: time(40, 1, 1_000),
        },
        DisplayFrame {
            pts: time(40, 1, 1_000),
            display_end: time(80, 1, 1_000),
        },
        DisplayFrame {
            pts: time(100, 1, 1_000),
            display_end: time(140, 1, 1_000),
        },
    ];

    assert_eq!(
        map_sample_time_to_vfr_frame(&frames, time(10, 1, 1_000)).unwrap(),
        0
    );
    assert_eq!(
        map_sample_time_to_vfr_frame(&frames, time(80, 1, 1_000)).unwrap_err(),
        TimeError::NoCoveringFrame
    );
    assert_eq!(
        map_sample_time_to_vfr_frame(&frames, time(100, 1, 1_000)).unwrap(),
        2
    );
    assert_eq!(
        map_sample_time_to_vfr_frame(&frames, time(140, 1, 1_000)).unwrap_err(),
        TimeError::NoCoveringFrame
    );
}

#[test]
fn invalid_vfr_frames_are_rejected_instead_of_guessed() {
    let duplicate_pts = vec![
        DisplayFrame {
            pts: time(0, 1, 1_000),
            display_end: time(10, 1, 1_000),
        },
        DisplayFrame {
            pts: time(0, 1, 1_000),
            display_end: time(20, 1, 1_000),
        },
    ];
    assert_eq!(
        map_sample_time_to_vfr_frame(&duplicate_pts, time(5, 1, 1_000)).unwrap_err(),
        TimeError::NonIncreasingPts
    );

    let overlap = vec![
        DisplayFrame {
            pts: time(0, 1, 1_000),
            display_end: time(20, 1, 1_000),
        },
        DisplayFrame {
            pts: time(10, 1, 1_000),
            display_end: time(30, 1, 1_000),
        },
    ];
    assert_eq!(
        map_sample_time_to_vfr_frame(&overlap, time(5, 1, 1_000)).unwrap_err(),
        TimeError::OverlappingFrames
    );

    let no_duration = vec![DisplayFrame {
        pts: time(0, 1, 1_000),
        display_end: time(0, 1, 1_000),
    }];
    assert_eq!(
        map_sample_time_to_vfr_frame(&no_duration, time(5, 1, 1_000)).unwrap_err(),
        TimeError::InvalidDisplayInterval
    );
}

#[test]
fn pulse_wav_has_expected_header_and_sample_positions() {
    let total_samples = 48_000_u64;
    let pulses = vec![
        AudioPulse {
            start_sample: 12_000,
            length_samples: 48,
        },
        AudioPulse {
            start_sample: 24_000,
            length_samples: 96,
        },
    ];
    let wav = render_pulse_audio(total_samples, 48_000, &pulses).expect("render wav");

    assert_eq!(wav.len(), 44 + usize::try_from(total_samples).unwrap() * 2);
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(&wav[12..16], b"fmt ");
    assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 48_000);
    assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
    assert_eq!(&wav[36..40], b"data");

    let first_pulse = 44 + 12_000 * 2;
    assert_eq!(
        i16::from_le_bytes(wav[first_pulse..first_pulse + 2].try_into().unwrap()),
        PULSE_AMPLITUDE
    );
    let before_first = 44 + 11_999 * 2;
    assert_eq!(
        i16::from_le_bytes(wav[before_first..before_first + 2].try_into().unwrap()),
        0
    );
    let after_second = 44 + 24_096 * 2;
    assert_eq!(
        i16::from_le_bytes(wav[after_second..after_second + 2].try_into().unwrap()),
        0
    );
}

#[test]
fn pulse_wav_rejects_invalid_inputs() {
    let too_long = render_pulse_audio(
        100,
        48_000,
        &[AudioPulse {
            start_sample: 90,
            length_samples: 20,
        }],
    )
    .expect_err("pulse exceeds buffer");
    assert_eq!(too_long, TimeError::PulseOutOfRange);

    let overlapping = render_pulse_audio(
        1_000,
        48_000,
        &[
            AudioPulse {
                start_sample: 100,
                length_samples: 20,
            },
            AudioPulse {
                start_sample: 110,
                length_samples: 20,
            },
        ],
    )
    .expect_err("overlapping pulses");
    assert_eq!(overlapping, TimeError::OverlappingPulses);

    let unsorted = render_pulse_audio(
        1_000,
        48_000,
        &[
            AudioPulse {
                start_sample: 500,
                length_samples: 10,
            },
            AudioPulse {
                start_sample: 100,
                length_samples: 10,
            },
        ],
    )
    .expect_err("unsorted pulses");
    assert_eq!(unsorted, TimeError::UnsortedPulses);

    let zero_rate = render_pulse_audio(0, 0, &[]).expect_err("invalid sample rate");
    assert_eq!(zero_rate, TimeError::InvalidSampleRate);
}

#[test]
fn fixture_types_round_trip_as_json() {
    let value = FrameRange {
        first_frame: 10,
        end_frame_exclusive: 20,
        frame_count: 10,
    };
    let serialized = serde_json::to_string(&value).expect("serialize fixture type");
    let deserialized: FrameRange =
        serde_json::from_str(&serialized).expect("deserialize fixture type");
    assert_eq!(value, deserialized);
}

#[test]
fn pcm16_encoder_preserves_little_endian_samples() {
    let wav = encode_pcm16_mono_wav(&[-1_i16, 256_i16], 8_000).expect("encode wav");
    assert_eq!(&wav[44..46], &(-1_i16).to_le_bytes());
    assert_eq!(&wav[46..48], &256_i16.to_le_bytes());
}

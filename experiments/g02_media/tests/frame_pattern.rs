use autov_g02_media::frame_pattern::{
    decode_indexed_rgb_frame, render_indexed_rgb_frames, FramePatternError,
};

const WIDTH: u32 = 64;
const HEIGHT: u32 = 64;
const FRAME_LEN: usize = 64 * 64 * 3;

#[test]
fn every_frame_index_round_trips_through_the_pattern() {
    let frames = render_indexed_rgb_frames(256, WIDTH, HEIGHT).expect("render all frame indices");
    assert_eq!(frames.len(), FRAME_LEN * 256);

    for (expected, frame) in frames.chunks(FRAME_LEN).enumerate() {
        let actual = decode_indexed_rgb_frame(frame, WIDTH, HEIGHT).expect("decode frame");
        assert_eq!(u16::from(actual), expected as u16);
    }
}

#[test]
fn invalid_pattern_inputs_are_rejected() {
    assert_eq!(
        render_indexed_rgb_frames(1, 15, HEIGHT).unwrap_err(),
        FramePatternError::InvalidDimensions
    );
    assert_eq!(
        render_indexed_rgb_frames(1, WIDTH, 7).unwrap_err(),
        FramePatternError::InvalidDimensions
    );
    assert_eq!(
        render_indexed_rgb_frames(257, WIDTH, HEIGHT).unwrap_err(),
        FramePatternError::FrameCountTooLarge
    );

    let short_frame = vec![0_u8; FRAME_LEN - 1];
    assert_eq!(
        decode_indexed_rgb_frame(&short_frame, WIDTH, HEIGHT).unwrap_err(),
        FramePatternError::BufferSizeMismatch {
            expected: FRAME_LEN,
            actual: FRAME_LEN - 1,
        }
    );
}

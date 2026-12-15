//! G02 probe: crossfade two 30-frame indexed clips with an exact 3-frame
//! overlap and verify the output count and the non-transition frame identities.
//!
//! Run with `AUTOV_FFMPEG`. This is an isolated S0 experiment, not a
//! production media worker.

use autov_g02_media::ffmpeg_support::{decode_video_rgb, ffmpeg_program, os, run, TempDir};
use autov_g02_media::frame_pattern::{decode_indexed_rgb_frame, render_indexed_rgb_frames};
use std::fs;

const WIDTH: u32 = 64;
const HEIGHT: u32 = 64;
const FPS: u64 = 30;
const CLIP_FRAMES: u32 = 30;
const FADE_DURATION_SECONDS: &str = "0.1";
const FADE_OFFSET_SECONDS: &str = "0.9";
const EXPECTED_OUTPUT_FRAMES: usize = 57;
const EXPECTED_A_PREFIX_FRAMES: usize = 27;
const SOFTWARE_H264_ENCODER: &str = "libopenh264";

fn frame_byte_len() -> usize {
    (WIDTH as usize) * (HEIGHT as usize) * 3
}

fn encode_transition(
    ffmpeg: &std::ffi::OsStr,
    first: &std::path::Path,
    second: &std::path::Path,
    output: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let filter = format!(
        "[0:v]format=yuv420p[first];[1:v]format=yuv420p[second];[first][second]xfade=transition=fade:duration={FADE_DURATION_SECONDS}:offset={FADE_OFFSET_SECONDS},format=yuv420p"
    );
    let args = vec![
        os("-y"),
        os("-hide_banner"),
        os("-loglevel"),
        os("error"),
        os("-f"),
        os("rawvideo"),
        os("-pix_fmt"),
        os("rgb24"),
        os("-s"),
        os(format!("{WIDTH}x{HEIGHT}")),
        os("-framerate"),
        os(FPS.to_string()),
        os("-i"),
        os(first),
        os("-f"),
        os("rawvideo"),
        os("-pix_fmt"),
        os("rgb24"),
        os("-s"),
        os(format!("{WIDTH}x{HEIGHT}")),
        os("-framerate"),
        os(FPS.to_string()),
        os("-i"),
        os(second),
        os("-filter_complex"),
        os(filter),
        os("-an"),
        os("-c:v"),
        os(SOFTWARE_H264_ENCODER),
        os("-b:v"),
        os("2M"),
        os("-g"),
        os("30"),
        os("-pix_fmt"),
        os("yuv420p"),
        os("-fps_mode"),
        os("cfr"),
        os("-r"),
        os(FPS.to_string()),
        os("-video_track_timescale"),
        os("30000"),
        os(output),
    ];
    run(ffmpeg, &args)?;
    Ok(())
}

fn verify_frame_identity(
    frame: &[u8],
    expected_index: u8,
    label: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let actual_index = decode_indexed_rgb_frame(frame, WIDTH, HEIGHT)?;
    if actual_index != expected_index {
        return Err(format!(
            "{label}: expected source index {expected_index}, decoded {actual_index}"
        )
        .into());
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let ffmpeg = ffmpeg_program();
    let temp = TempDir::new("transition-probe")?;
    let first_path = temp.path().join("first.rgb");
    let second_path = temp.path().join("second.rgb");
    let output_path = temp.path().join("transition.mp4");

    let frames = render_indexed_rgb_frames(CLIP_FRAMES, WIDTH, HEIGHT)?;
    fs::write(&first_path, &frames)?;
    fs::write(&second_path, &frames)?;
    encode_transition(&ffmpeg, &first_path, &second_path, &output_path)?;
    let decoded = decode_video_rgb(&ffmpeg, &output_path)?;

    let frame_len = frame_byte_len();
    if !decoded.len().is_multiple_of(frame_len) {
        return Err("decoded transition output is not a whole number of frames".into());
    }
    let frames = decoded.chunks_exact(frame_len);
    if frames.len() != EXPECTED_OUTPUT_FRAMES {
        return Err(format!(
            "expected {EXPECTED_OUTPUT_FRAMES} transition frames, decoded {}",
            frames.len()
        )
        .into());
    }

    for (position, frame) in frames.enumerate() {
        let expected_index = if position < EXPECTED_A_PREFIX_FRAMES {
            Some(u8::try_from(position)?)
        } else if position >= EXPECTED_A_PREFIX_FRAMES + 3 {
            let second_index = position - (EXPECTED_A_PREFIX_FRAMES + 3) + 3;
            Some(u8::try_from(second_index)?)
        } else {
            None
        };

        if let Some(expected_index) = expected_index {
            verify_frame_identity(frame, expected_index, &format!("frame {position}"))?;
        }
    }

    println!("ffmpeg: {}", ffmpeg.to_string_lossy());
    println!(
        "transition: fade duration={FADE_DURATION_SECONDS}s, offset={FADE_OFFSET_SECONDS}s, output_frames={EXPECTED_OUTPUT_FRAMES}, prefix=27, overlap=3, suffix=27, result=pass"
    );
    println!(
        "identity: first-clip frames 0..=26 and second-clip frames 3..=29 match; transition frames 27..=29 are timing-only"
    );
    Ok(())
}

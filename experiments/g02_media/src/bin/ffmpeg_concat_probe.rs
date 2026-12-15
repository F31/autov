//! G02 probe: concatenate two indexed clips and verify the output frame
//! sequence/count remains exact.
//!
//! Run with `AUTOV_FFMPEG`. This is an isolated S0 experiment, not a production
//! media worker.

use autov_g02_media::ffmpeg_support::{decode_video_rgb, ffmpeg_program, os, run, TempDir};
use autov_g02_media::fixtures::{self, HEIGHT, WIDTH};
use autov_g02_media::frame_pattern::decode_indexed_rgb_frame;
use std::fs;

const FPS: u64 = 30;
const CLIP_FRAMES: usize = 30;
const EXPECTED_FRAMES: usize = CLIP_FRAMES * 2;
const SOFTWARE_H264_ENCODER: &str = "libopenh264";

fn encode_concat(
    ffmpeg: &std::ffi::OsStr,
    first: &std::path::Path,
    second: &std::path::Path,
    output: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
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
        os("[0:v][1:v]concat=n=2:v=1:a=0,format=yuv420p"),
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let ffmpeg = ffmpeg_program();
    let temp = TempDir::new("concat-probe")?;
    let first_path = temp.path().join("first.rgb");
    let second_path = temp.path().join("second.rgb");
    let output_path = temp.path().join("concat.mp4");
    let input_fixture = fixtures::fixture_path(fixtures::CFR_INDEXED_FILE);

    let source = fs::read(&input_fixture)?;
    let frame_len = fixtures::frame_rgb_len();
    let half = frame_len * CLIP_FRAMES;
    let required = frame_len * EXPECTED_FRAMES;
    if source.len() < required {
        return Err(format!(
            "CFR fixture has {} bytes, need at least {required}",
            source.len()
        )
        .into());
    }
    fs::write(&first_path, &source[..half])?;
    fs::write(&second_path, &source[half..required])?;

    encode_concat(&ffmpeg, &first_path, &second_path, &output_path)?;
    let decoded = decode_video_rgb(&ffmpeg, &output_path)?;
    if decoded.len() != required {
        return Err(format!(
            "expected {EXPECTED_FRAMES} concat frames ({} bytes), decoded {} bytes",
            required,
            decoded.len()
        )
        .into());
    }

    for (position, frame) in decoded.chunks_exact(frame_len).enumerate() {
        let expected = u8::try_from(position)?;
        let actual = decode_indexed_rgb_frame(frame, WIDTH, HEIGHT)?;
        if actual != expected {
            return Err(format!(
                "concat frame {position}: expected source index {expected}, decoded {actual}"
            )
            .into());
        }
    }

    println!("ffmpeg: {}", ffmpeg.to_string_lossy());
    println!(
        "concat: input_frames={CLIP_FRAMES}+{CLIP_FRAMES}, output_frames={EXPECTED_FRAMES}, sequence=0..={}, result=pass",
        EXPECTED_FRAMES - 1
    );
    Ok(())
}

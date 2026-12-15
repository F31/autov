//! G02 probe: corrupted, truncated, empty and non-media inputs must never be
//! accepted as a complete valid video.
//!
//! Run with `AUTOV_FFMPEG`. This is an isolated S0 experiment, not a production
//! media worker.

use autov_g02_media::ffmpeg_support::{decode_video_rgb, ffmpeg_program, os, run, TempDir};
use autov_g02_media::fixtures::{self, CFR_FRAME_COUNT, HEIGHT, WIDTH};
use std::fs;
use std::path::Path;

const FPS: u64 = 30;
const SOFTWARE_H264_ENCODER: &str = "libopenh264";

fn encode_valid_source(
    ffmpeg: &std::ffi::OsStr,
    raw_path: &Path,
    output: &Path,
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
        os(raw_path),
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
        os(output),
    ];
    run(ffmpeg, &args)?;
    Ok(())
}

fn rejected_by_decode(
    ffmpeg: &std::ffi::OsStr,
    path: &Path,
    expected_complete_frames: usize,
) -> Result<bool, Box<dyn std::error::Error>> {
    match decode_video_rgb(ffmpeg, path) {
        Err(_) => Ok(true),
        Ok(raw) => {
            let frame_len = fixtures::frame_rgb_len();
            let complete = raw.len() == expected_complete_frames * frame_len;
            Ok(!complete)
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let ffmpeg = ffmpeg_program();
    let temp = TempDir::new("corrupt-input-probe")?;
    let source_path = temp.path().join("valid.h264.mp4");
    let input_fixture = fixtures::fixture_path(fixtures::CFR_INDEXED_FILE);

    encode_valid_source(&ffmpeg, &input_fixture, &source_path)?;
    let valid = fs::read(&source_path)?;
    let expected_frames = usize::try_from(CFR_FRAME_COUNT)?;

    let truncated_path = temp.path().join("truncated.h264.mp4");
    fs::write(&truncated_path, &valid[..valid.len() / 2])?;

    let garbage_path = temp.path().join("garbage.bin");
    fs::write(
        &garbage_path,
        (0..4096_u32)
            .map(|value| (value.wrapping_mul(37).wrapping_add(11)) as u8)
            .collect::<Vec<_>>(),
    )?;

    let empty_path = temp.path().join("empty.bin");
    fs::write(&empty_path, [])?;

    for (label, path) in [
        ("truncated", &truncated_path),
        ("garbage", &garbage_path),
        ("empty", &empty_path),
    ] {
        if !rejected_by_decode(&ffmpeg, path, expected_frames)? {
            return Err(format!(
                "{label} input was decoded as a complete valid {expected_frames}-frame video"
            )
            .into());
        }
        println!("{label}: rejected-or-incomplete, result=pass");
    }

    println!("ffmpeg: {}", ffmpeg.to_string_lossy());
    println!(
        "valid source was encoded for corruption fixtures; no corrupt input accepted as complete"
    );
    Ok(())
}

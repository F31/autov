//! G02 probe: verify timed frame selection for 2x and 0.5x playback speed
//! against the expected source-frame oracle.
//!
//! Run with `AUTOV_FFMPEG`. This is an isolated S0 experiment, not a
//! production media worker.

use autov_g02_media::ffmpeg_support::{decode_video_rgb, ffmpeg_program, os, run, TempDir};
use autov_g02_media::frame_pattern::{decode_indexed_rgb_frame, render_indexed_rgb_frames};
use std::fs;
use std::path::{Path, PathBuf};

const WIDTH: u32 = 64;
const HEIGHT: u32 = 64;
const FPS: u64 = 30;
const SOURCE_FRAMES: u32 = 60;
const VIDEO_TIMESCALE: u64 = 30_000;
const SOFTWARE_H264_ENCODER: &str = "libopenh264";
const SPEED_CASES: [(u64, u64); 2] = [(2, 1), (1, 2)];

fn frame_byte_len() -> usize {
    (WIDTH as usize) * (HEIGHT as usize) * 3
}

fn encode_source(
    ffmpeg: &std::ffi::OsStr,
    raw_path: &Path,
    output_path: &Path,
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
        os("-video_track_timescale"),
        os(VIDEO_TIMESCALE.to_string()),
        os(output_path),
    ];
    run(ffmpeg, &args)?;
    Ok(())
}

fn expected_speed_indices(speed_num: u64, speed_den: u64) -> Vec<u8> {
    // Source and output rates are both 30fps in this fixture, so the
    // coverage-mapping formula simplifies to floor(output_index * speed).
    let mut indices = Vec::new();
    let mut output_index = 0_u64;
    loop {
        let source_index = (output_index * speed_num) / speed_den;
        if source_index >= u64::from(SOURCE_FRAMES) {
            break;
        }
        indices.push(source_index as u8);
        output_index += 1;
    }
    indices
}

fn encode_speed(
    ffmpeg: &std::ffi::OsStr,
    input: &Path,
    output: &Path,
    speed_num: u64,
    speed_den: u64,
    output_frames: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    let filter = format!("setpts=PTS*{speed_den}/{speed_num},fps=fps=30:round=near");
    let args = vec![
        os("-y"),
        os("-hide_banner"),
        os("-loglevel"),
        os("error"),
        os("-i"),
        os(input),
        os("-an"),
        os("-vf"),
        os(filter),
        os("-frames:v"),
        os(output_frames.to_string()),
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
        os(VIDEO_TIMESCALE.to_string()),
        os(output),
    ];
    run(ffmpeg, &args)?;
    Ok(())
}

fn verify_identity(raw: &[u8], expected: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    let frame_len = frame_byte_len();
    if !raw.len().is_multiple_of(frame_len) {
        return Err("decoded speed output is not a whole number of frames".into());
    }
    let frames = raw.chunks_exact(frame_len);
    let actual_indices = frames
        .clone()
        .map(|frame| decode_indexed_rgb_frame(frame, WIDTH, HEIGHT))
        .collect::<Result<Vec<_>, _>>()?;
    if frames.len() != expected.len() {
        return Err(format!(
            "expected {} output frames, decoded {} (indices={actual_indices:?})",
            expected.len(),
            frames.len()
        )
        .into());
    }
    for (position, (actual_index, expected_index)) in
        actual_indices.iter().zip(expected).enumerate()
    {
        if actual_index != expected_index {
            return Err(format!(
                "frame {position}: expected source index {expected_index}, decoded {actual_index}; actual={actual_indices:?}"
            )
            .into());
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let ffmpeg = ffmpeg_program();
    let temp = TempDir::new("speed-probe")?;
    let raw_path: PathBuf = temp.path().join("source.rgb");
    let source_path = temp.path().join("source.mp4");

    let frames = render_indexed_rgb_frames(SOURCE_FRAMES, WIDTH, HEIGHT)?;
    fs::write(&raw_path, frames)?;
    encode_source(&ffmpeg, &raw_path, &source_path)?;

    println!("ffmpeg: {}", ffmpeg.to_string_lossy());
    for (speed_num, speed_den) in SPEED_CASES {
        let expected = expected_speed_indices(speed_num, speed_den);
        let output_path = temp
            .path()
            .join(format!("speed-{speed_num}-{speed_den}.mp4"));
        encode_speed(
            &ffmpeg,
            &source_path,
            &output_path,
            speed_num,
            speed_den,
            expected.len(),
        )?;
        let decoded = decode_video_rgb(&ffmpeg, &output_path)?;
        verify_identity(&decoded, &expected)?;
        println!(
            "speed {speed_num}/{speed_den}: output_frames={}, source_indices={expected:?}, result=pass",
            expected.len()
        );
    }
    Ok(())
}

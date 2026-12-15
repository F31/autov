//! G02 probe: software and (when available) hardware H.264 encoders must
//! preserve the same frame count and frame sequence contract.
//!
//! Run with `AUTOV_FFMPEG`. This is an isolated S0 experiment, not a production
//! media worker.

use autov_g02_media::ffmpeg_support::{decode_video_rgb, ffmpeg_program, os, run, TempDir};
use autov_g02_media::fixtures::{self, CFR_FRAME_COUNT, HEIGHT, WIDTH};
use autov_g02_media::frame_pattern::decode_indexed_rgb_frame;
use std::path::Path;

const FPS: u64 = 30;
const TIMESCALE: u64 = 30_000;
const SOFTWARE_ENCODER: &str = "libopenh264";
const HARDWARE_ENCODERS: [&str; 2] = ["h264_nvenc", "h264_mf"];

fn encode_fixture(
    ffmpeg: &std::ffi::OsStr,
    input: &Path,
    output: &Path,
    encoder: &str,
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
        os(input),
        os("-an"),
        os("-c:v"),
        os(encoder),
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
        os(TIMESCALE.to_string()),
        os(output),
    ];
    run(ffmpeg, &args)?;
    Ok(())
}

fn verify_video(
    ffmpeg: &std::ffi::OsStr,
    path: &Path,
) -> Result<usize, Box<dyn std::error::Error>> {
    let decoded = decode_video_rgb(ffmpeg, path)?;
    let frame_len = fixtures::frame_rgb_len();
    if !decoded.len().is_multiple_of(frame_len) {
        return Err("decoded encoder output is not a whole number of frames".into());
    }
    let frames = decoded.chunks_exact(frame_len);
    let frame_count = frames.len();
    if frame_count != usize::try_from(CFR_FRAME_COUNT)? {
        return Err(format!("expected {CFR_FRAME_COUNT} frames, decoded {frame_count}").into());
    }
    for (position, frame) in frames.enumerate() {
        let actual = decode_indexed_rgb_frame(frame, WIDTH, HEIGHT)?;
        let expected = u8::try_from(position)?;
        if actual != expected {
            return Err(format!(
                "frame {position}: expected source index {expected}, decoded {actual}"
            )
            .into());
        }
    }
    Ok(frame_count)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let ffmpeg = ffmpeg_program();
    let temp = TempDir::new("encoder-equivalence-probe")?;
    let input = fixtures::fixture_path(fixtures::CFR_INDEXED_FILE);
    let software_output = temp.path().join("software.h264.mp4");

    encode_fixture(&ffmpeg, &input, &software_output, SOFTWARE_ENCODER)?;
    let software_frames = verify_video(&ffmpeg, &software_output)?;

    let mut hardware_result: Option<(&str, usize)> = None;
    let mut hardware_errors = Vec::new();
    for encoder in HARDWARE_ENCODERS {
        let output = temp.path().join(format!("hardware-{encoder}.mp4"));
        match encode_fixture(&ffmpeg, &input, &output, encoder) {
            Ok(()) => match verify_video(&ffmpeg, &output) {
                Ok(frame_count) => {
                    hardware_result = Some((encoder, frame_count));
                    break;
                }
                Err(error) => {
                    hardware_errors.push(format!("{encoder}: decode verification failed: {error}"))
                }
            },
            Err(error) => hardware_errors.push(format!("{encoder}: encode failed: {error}")),
        }
    }

    println!("ffmpeg: {}", ffmpeg.to_string_lossy());
    println!("software {SOFTWARE_ENCODER}: frames={software_frames}, identity=ok");
    for error in &hardware_errors {
        println!("hardware attempt failed: {error}");
    }
    match hardware_result {
        Some((encoder, frame_count)) => {
            println!("hardware {encoder}: frames={frame_count}, identity=ok");
            println!(
                "equivalence: software_frames={software_frames}, hardware_frames={frame_count}, temporal_contract=pass"
            );
        }
        None => println!(
            "equivalence: software path passes; hardware path not_run (no successful hardware encoder)"
        ),
    }
    Ok(())
}

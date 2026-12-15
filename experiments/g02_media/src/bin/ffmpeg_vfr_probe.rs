//! G02 probe: create a deterministic VFR source, verify its exact PTS, then
//! select source frames for 30fps target sample times using the oracle and
//! compare the decoded CFR result with the oracle's expected frame indices.
//!
//! Run with `AUTOV_FFMPEG` and optionally `AUTOV_FFPROBE`. This is an isolated
//! S0 experiment, not a production media worker.

use autov_g02_media::ffmpeg_support::{
    decode_video_rgb, ffmpeg_program, ffprobe_program, os, run, TempDir,
};
use autov_g02_media::frame_pattern::{decode_indexed_rgb_frame, render_indexed_rgb_frames};
use autov_g02_media::{map_sample_time_to_vfr_frame, DisplayFrame, RationalTime};
use std::fs;
use std::path::Path;

const WIDTH: u32 = 64;
const HEIGHT: u32 = 64;
const FPS: u64 = 30;
const VFR_FRAME_COUNT: u32 = 13;
const TARGET_FRAME_COUNT: usize = 16;
const VIDEO_TIMESCALE: u64 = 30_000;
const SOFTWARE_H264_ENCODER: &str = "libopenh264";

fn frame_byte_len() -> usize {
    (WIDTH as usize) * (HEIGHT as usize) * 3
}

/// Frame n is timestamped at `(n + floor(n/3)) / 30` seconds.
fn vfr_pts_units(frame_index: u64) -> u64 {
    frame_index + frame_index / 3
}

fn encode_vfr(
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
        os("-vf"),
        os("setpts=N+floor(N/3)"),
        os("-fps_mode"),
        os("vfr"),
        os("-c:v"),
        os(SOFTWARE_H264_ENCODER),
        os("-b:v"),
        os("2M"),
        os("-g"),
        os("30"),
        os("-pix_fmt"),
        os("yuv420p"),
        os("-video_track_timescale"),
        os(VIDEO_TIMESCALE.to_string()),
        os(output_path),
    ];
    run(ffmpeg, &args)?;
    Ok(())
}

fn probe_time_base_denominator(
    ffprobe: &std::ffi::OsStr,
    input: &Path,
) -> Result<u64, Box<dyn std::error::Error>> {
    let args = vec![
        os("-v"),
        os("error"),
        os("-select_streams"),
        os("v:0"),
        os("-show_entries"),
        os("stream=time_base"),
        os("-of"),
        os("csv=p=0"),
        os(input),
    ];
    let output = run(ffprobe, &args)?;
    let text = String::from_utf8(output.stdout)?;
    let line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .ok_or("ffprobe returned no video time_base")?;
    let (num, den) = line.trim().split_once('/').ok_or("invalid time_base")?;
    if num.trim() != "1" {
        return Err(format!("unexpected time_base numerator: {line}").into());
    }
    let denominator = den.trim().parse::<u64>()?;
    if denominator == 0 {
        return Err("time_base denominator is zero".into());
    }
    Ok(denominator)
}

fn probe_frame_pts(
    ffprobe: &std::ffi::OsStr,
    input: &Path,
) -> Result<Vec<i64>, Box<dyn std::error::Error>> {
    let args = vec![
        os("-v"),
        os("error"),
        os("-select_streams"),
        os("v:0"),
        os("-show_entries"),
        os("frame=pts"),
        os("-of"),
        os("csv=p=0"),
        os(input),
    ];
    let output = run(ffprobe, &args)?;
    let text = String::from_utf8(output.stdout)?;
    let mut pts = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        pts.push(trimmed.parse::<i64>()?);
    }
    Ok(pts)
}

fn encode_cfr_from_vfr(
    ffmpeg: &std::ffi::OsStr,
    input: &Path,
    output: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let args = vec![
        os("-y"),
        os("-hide_banner"),
        os("-loglevel"),
        os("error"),
        os("-i"),
        os(input),
        os("-an"),
        os("-vf"),
        os("fps=fps=30:round=down"),
        os("-frames:v"),
        os(TARGET_FRAME_COUNT.to_string()),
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

fn verify_cfr_identity(raw: &[u8], expected: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    let frame_len = frame_byte_len();
    if !raw.len().is_multiple_of(frame_len) {
        return Err("decoded CFR video is not a whole number of frames".into());
    }
    let frames = raw.chunks_exact(frame_len);
    if frames.len() != expected.len() {
        return Err(format!(
            "expected {} CFR frames, decoded {}",
            expected.len(),
            frames.len()
        )
        .into());
    }
    for (position, (frame, expected_index)) in frames.zip(expected).enumerate() {
        let actual_index = decode_indexed_rgb_frame(frame, WIDTH, HEIGHT)?;
        if actual_index != *expected_index {
            return Err(format!(
                "CFR frame {position}: expected source index {expected_index}, decoded {actual_index}"
            )
            .into());
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let ffmpeg = ffmpeg_program();
    let ffprobe = ffprobe_program();
    let temp = TempDir::new("vfr-probe")?;
    let raw_path = temp.path().join("vfr-source.rgb");
    let vfr_path = temp.path().join("vfr.mp4");
    let cfr_path = temp.path().join("cfr-from-vfr.mp4");

    let frames = render_indexed_rgb_frames(VFR_FRAME_COUNT, WIDTH, HEIGHT)?;
    fs::write(&raw_path, frames)?;
    encode_vfr(&ffmpeg, &raw_path, &vfr_path)?;
    let decoded_vfr = decode_video_rgb(&ffmpeg, &vfr_path)?;
    let decoded_vfr_frames = decoded_vfr.len() / frame_byte_len();
    if decoded_vfr_frames != VFR_FRAME_COUNT as usize
        || !decoded_vfr.len().is_multiple_of(frame_byte_len())
    {
        return Err(format!(
            "expected {VFR_FRAME_COUNT} VFR source frames, decoded {decoded_vfr_frames}"
        )
        .into());
    }
    for (position, frame) in decoded_vfr.chunks_exact(frame_byte_len()).enumerate() {
        let expected_index = u8::try_from(position)?;
        let actual_index = decode_indexed_rgb_frame(frame, WIDTH, HEIGHT)?;
        if actual_index != expected_index {
            return Err(format!(
                "VFR source frame {position}: expected {expected_index}, decoded {actual_index}"
            )
            .into());
        }
    }

    let time_base_den = probe_time_base_denominator(&ffprobe, &vfr_path)?;
    if !time_base_den.is_multiple_of(FPS) {
        return Err(format!(
            "source time_base denominator {time_base_den} is not compatible with {FPS} fps"
        )
        .into());
    }
    let mut actual_pts = probe_frame_pts(&ffprobe, &vfr_path)?;
    if actual_pts.len() != VFR_FRAME_COUNT as usize {
        return Err(format!(
            "expected {VFR_FRAME_COUNT} VFR PTS entries, got {}",
            actual_pts.len()
        )
        .into());
    }
    let mut expected_pts = Vec::new();
    let ticks_per_frame_unit = time_base_den / FPS;
    for index in 0..u64::from(VFR_FRAME_COUNT) {
        let ticks = vfr_pts_units(index)
            .checked_mul(ticks_per_frame_unit)
            .and_then(|value| i64::try_from(value).ok())
            .ok_or("VFR PTS overflow")?;
        expected_pts.push(ticks);
    }
    actual_pts.sort_unstable();
    expected_pts.sort_unstable();
    if actual_pts != expected_pts {
        return Err(
            format!("VFR PTS mismatch: expected {expected_pts:?}, got {actual_pts:?}").into(),
        );
    }

    let mut source_times = Vec::new();
    for index in 0..u64::from(VFR_FRAME_COUNT) {
        source_times.push(RationalTime::new(
            i64::try_from(vfr_pts_units(index))?,
            1,
            FPS,
        )?);
    }
    let mut display_frames = Vec::with_capacity(source_times.len());
    for (index, pts) in source_times.iter().copied().enumerate() {
        let display_end = if let Some(next) = source_times.get(index + 1) {
            *next
        } else {
            let next_units = vfr_pts_units(u64::from(VFR_FRAME_COUNT));
            RationalTime::new(i64::try_from(next_units)?, 1, FPS)?
        };
        display_frames.push(DisplayFrame { pts, display_end });
    }

    let mut expected_targets = Vec::new();
    for index in 0..TARGET_FRAME_COUNT {
        let target = RationalTime::new(i64::try_from(index)?, 1, FPS)?;
        let source_index = map_sample_time_to_vfr_frame(&display_frames, target)?;
        expected_targets.push(u8::try_from(source_index)?);
    }

    encode_cfr_from_vfr(&ffmpeg, &vfr_path, &cfr_path)?;
    let decoded_cfr = decode_video_rgb(&ffmpeg, &cfr_path)?;
    verify_cfr_identity(&decoded_cfr, &expected_targets)?;

    println!("ffmpeg: {}", ffmpeg.to_string_lossy());
    println!(
        "vfr: decoded_frames={decoded_vfr_frames}, time_base=1/{time_base_den}, pts_ticks={actual_pts:?}, identity_and_pts=ok"
    );
    println!("mapping: target_frames={TARGET_FRAME_COUNT}, source_indices={expected_targets:?}");
    println!(
        "cfr: decoded_frames={}, result=pass (fps=30,round=down)",
        decoded_cfr.len() / frame_byte_len()
    );
    Ok(())
}

//! G02 probe: encode deterministic bit-coded frames through FFmpeg, trim by
//! the oracle's frame range, decode the result, and verify frame count and
//! frame identity.
//!
//! Run with the FFmpeg executable specified in `AUTOV_FFMPEG` or available as
//! `ffmpeg` on PATH. The probe is an isolated S0 experiment, not a production
//! media worker.

use autov_g02_media::frame_pattern::{decode_indexed_rgb_frame, render_indexed_rgb_frames};
use autov_g02_media::{frame_range, Fps, RationalTime, TimeInterval};
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const WIDTH: u32 = 64;
const HEIGHT: u32 = 64;
const FPS: u64 = 30;
const FRAME_COUNT: u32 = 64;
const TRIM_START_FRAME: i64 = 10;
const TRIM_END_FRAME: i64 = 20;
const SOFTWARE_H264_ENCODER: &str = "libopenh264";

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

fn frame_byte_len() -> usize {
    (WIDTH as usize) * (HEIGHT as usize) * 3
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new() -> io::Result<Self> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!(
            "autov-g02-ffmpeg-probe-{}-{id}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path)?;
        Ok(Self { path })
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn ffmpeg_program() -> OsString {
    env::var_os("AUTOV_FFMPEG").unwrap_or_else(|| OsString::from("ffmpeg"))
}

fn os(value: impl AsRef<OsStr>) -> OsString {
    value.as_ref().to_os_string()
}

fn run(program: &OsStr, args: &[OsString]) -> Result<Output, Box<dyn std::error::Error>> {
    let output = Command::new(program).args(args).output()?;
    if !output.status.success() {
        return Err(format!(
            "command failed ({program:?}): {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(output)
}

fn encode_source(
    ffmpeg: &OsStr,
    raw: &Path,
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
        os(raw.as_os_str()),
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
        os(output.as_os_str()),
    ];
    run(ffmpeg, &args)?;
    Ok(())
}

fn decode_rgb(ffmpeg: &OsStr, input: &Path) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let args = vec![
        os("-hide_banner"),
        os("-loglevel"),
        os("error"),
        os("-i"),
        os(input.as_os_str()),
        os("-an"),
        os("-fps_mode"),
        os("passthrough"),
        os("-f"),
        os("rawvideo"),
        os("-pix_fmt"),
        os("rgb24"),
        os("pipe:1"),
    ];
    Ok(run(ffmpeg, &args)?.stdout)
}

fn trim_and_encode(
    ffmpeg: &OsStr,
    input: &Path,
    output: &Path,
    first_frame: u64,
    end_frame_exclusive: u64,
) -> Result<(), Box<dyn std::error::Error>> {
    let filter = format!(
        "trim=start_frame={first_frame}:end_frame={end_frame_exclusive},setpts=PTS-STARTPTS"
    );
    let args = vec![
        os("-y"),
        os("-hide_banner"),
        os("-loglevel"),
        os("error"),
        os("-i"),
        os(input.as_os_str()),
        os("-vf"),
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
        os(output.as_os_str()),
    ];
    run(ffmpeg, &args)?;
    Ok(())
}

fn verify_frames(
    raw: &[u8],
    expected_start: u8,
    expected_count: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    let frame_len = frame_byte_len();
    if !raw.len().is_multiple_of(frame_len) {
        return Err(format!("decoded byte length {} is not a whole frame", raw.len()).into());
    }

    let actual_count = raw.len() / frame_len;
    if actual_count != expected_count {
        return Err(format!("expected {expected_count} frames, decoded {actual_count}").into());
    }

    for (position, frame) in raw.chunks_exact(frame_len).enumerate() {
        let expected_index = expected_start
            .checked_add(u8::try_from(position).map_err(|_| "frame position overflow")?)
            .ok_or("frame index overflow")?;
        let actual_index = decode_indexed_rgb_frame(frame, WIDTH, HEIGHT)?;
        if actual_index != expected_index {
            return Err(format!(
                "frame {position}: expected index {expected_index}, decoded {actual_index}"
            )
            .into());
        }
    }

    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let ffmpeg = ffmpeg_program();
    let temp = TempDir::new()?;
    let raw_path = temp.path.join("indexed.rgb");
    let source_path = temp.path.join("source.h264.mp4");
    let trimmed_path = temp.path.join("trimmed.h264.mp4");

    let frames = render_indexed_rgb_frames(FRAME_COUNT, WIDTH, HEIGHT)?;
    fs::write(&raw_path, &frames)?;

    encode_source(&ffmpeg, &raw_path, &source_path)?;
    let decoded_source = decode_rgb(&ffmpeg, &source_path)?;
    verify_frames(&decoded_source, 0, usize::try_from(FRAME_COUNT)?)?;

    let fps = Fps::new(FPS, 1)?;
    let interval = TimeInterval {
        start: RationalTime::new(TRIM_START_FRAME, 1, FPS)?,
        end: RationalTime::new(TRIM_END_FRAME, 1, FPS)?,
    };
    let range = frame_range(interval, fps)?;
    trim_and_encode(
        &ffmpeg,
        &source_path,
        &trimmed_path,
        range.first_frame,
        range.end_frame_exclusive,
    )?;
    let decoded_trimmed = decode_rgb(&ffmpeg, &trimmed_path)?;
    verify_frames(
        &decoded_trimmed,
        u8::try_from(range.first_frame)?,
        usize::try_from(range.frame_count)?,
    )?;

    let source_decoded_frames = decoded_source.len() / frame_byte_len();
    println!("ffmpeg: {}", ffmpeg.to_string_lossy());
    println!(
        "source: expected_frames={FRAME_COUNT}, decoded_frames={source_decoded_frames}, indices=0..={}, identity=ok",
        FRAME_COUNT - 1
    );
    println!(
        "trim: interval={}/{}..{}/{} s, first_frame={}, end_frame_exclusive={}, frame_count={}",
        TRIM_START_FRAME,
        FPS,
        TRIM_END_FRAME,
        FPS,
        range.first_frame,
        range.end_frame_exclusive,
        range.frame_count
    );
    println!(
        "trimmed: decoded_frames={}, indices={}..={}, identity=ok",
        range.frame_count,
        range.first_frame,
        range.end_frame_exclusive - 1
    );
    Ok(())
}

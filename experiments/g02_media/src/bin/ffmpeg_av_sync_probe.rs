//! G02 probe: mux H.264 video flashes with AAC audio pulses, decode the
//! result, and measure audio/video event alignment.
//!
//! Run with `AUTOV_FFMPEG` (required) and optionally `AUTOV_FFPROBE`. The probe
//! is an isolated S0 experiment, not a production media worker.

use autov_g02_media::ffmpeg_support::{ffmpeg_program, ffprobe_program, os, run, TempDir};
use autov_g02_media::{render_pulse_audio, AudioPulse, PULSE_AMPLITUDE};
use std::fs;
use std::path::PathBuf;

const WIDTH: u32 = 64;
const HEIGHT: u32 = 64;
const FPS: u32 = 30;
const FRAME_COUNT: u32 = 60;
const SAMPLE_RATE: u32 = 48_000;
const TOTAL_SAMPLES: usize = 96_000;
const FLASH_FRAMES: [usize; 2] = [15, 45];
const PULSE_STARTS: [u64; 2] = [24_000, 72_000];
const PULSE_LENGTH: u32 = 96;
const PULSE_THRESHOLD: i16 = 8_000;
const MAX_SYNC_OFFSET_MS: f64 = 50.0;
const SOFTWARE_H264_ENCODER: &str = "libopenh264";

fn frame_byte_len() -> usize {
    (WIDTH as usize) * (HEIGHT as usize) * 3
}

fn render_sync_video() -> Vec<u8> {
    let frame_len = frame_byte_len();
    let mut output = Vec::with_capacity(frame_len * FRAME_COUNT as usize);
    for frame in 0..FRAME_COUNT {
        let value = if FLASH_FRAMES.contains(&(frame as usize)) {
            240_u8
        } else {
            16_u8
        };
        output.extend(std::iter::repeat_n(value, frame_len));
    }
    output
}

fn encode_and_mux(
    ffmpeg: &std::ffi::OsStr,
    video_path: &std::path::Path,
    audio_path: &std::path::Path,
    output_path: &std::path::Path,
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
        os(video_path),
        os("-i"),
        os(audio_path),
        os("-map"),
        os("0:v:0"),
        os("-map"),
        os("1:a:0"),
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
        os("-c:a"),
        os("aac"),
        os("-b:a"),
        os("192k"),
        os("-shortest"),
        os(output_path),
    ];
    run(ffmpeg, &args)?;
    Ok(())
}

fn decode_video_rgb(
    ffmpeg: &std::ffi::OsStr,
    input: &std::path::Path,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let args = vec![
        os("-hide_banner"),
        os("-loglevel"),
        os("error"),
        os("-i"),
        os(input),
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

fn decode_audio_pcm(
    ffmpeg: &std::ffi::OsStr,
    input: &std::path::Path,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let args = vec![
        os("-hide_banner"),
        os("-loglevel"),
        os("error"),
        os("-i"),
        os(input),
        os("-vn"),
        os("-f"),
        os("s16le"),
        os("-ac"),
        os("1"),
        os("-ar"),
        os(SAMPLE_RATE.to_string()),
        os("-acodec"),
        os("pcm_s16le"),
        os("pipe:1"),
    ];
    Ok(run(ffmpeg, &args)?.stdout)
}

fn verify_video_frames(raw: &[u8]) -> Result<Vec<usize>, Box<dyn std::error::Error>> {
    let frame_len = frame_byte_len();
    if !raw.len().is_multiple_of(frame_len) {
        return Err(format!("decoded video length {} is not a whole frame", raw.len()).into());
    }
    let frame_count = raw.len() / frame_len;
    if frame_count != FRAME_COUNT as usize {
        return Err(format!("expected {FRAME_COUNT} video frames, decoded {frame_count}").into());
    }

    let mut flashes = Vec::new();
    for (index, frame) in raw.chunks_exact(frame_len).enumerate() {
        let average =
            frame.iter().map(|value| u32::from(*value)).sum::<u32>() / u32::try_from(frame_len)?;
        if average > 128 {
            flashes.push(index);
        }
    }
    if flashes != FLASH_FRAMES {
        return Err(format!("expected flash frames {FLASH_FRAMES:?}, got {flashes:?}").into());
    }
    Ok(flashes)
}

fn find_pulse_starts(samples: &[i16]) -> Vec<usize> {
    let quiet_gap = (SAMPLE_RATE as usize) / 4;
    let mut starts = Vec::new();
    let mut previous_high: Option<usize> = None;

    for (index, sample) in samples.iter().enumerate() {
        if sample.saturating_abs() > PULSE_THRESHOLD {
            let is_new_pulse = previous_high.is_none_or(|previous| index - previous > quiet_gap);
            if is_new_pulse {
                starts.push(index);
            }
            previous_high = Some(index);
        }
    }

    starts
}

fn decode_pcm_samples(raw: &[u8]) -> Result<Vec<i16>, Box<dyn std::error::Error>> {
    if !raw.len().is_multiple_of(2) {
        return Err("decoded PCM byte length is not a multiple of 2".into());
    }
    let mut samples = Vec::with_capacity(raw.len() / 2);
    for bytes in raw.chunks(2) {
        samples.push(i16::from_le_bytes([bytes[0], bytes[1]]));
    }
    Ok(samples)
}

fn verify_stream_metadata(
    ffprobe: &std::ffi::OsStr,
    input: &std::path::Path,
) -> Result<String, Box<dyn std::error::Error>> {
    let args = vec![
        os("-v"),
        os("error"),
        os("-show_entries"),
        os("stream=codec_name,codec_type,r_frame_rate,sample_rate"),
        os("-of"),
        os("default=noprint_wrappers=1"),
        os(input),
    ];
    let output = run(ffprobe, &args)?;
    let metadata = String::from_utf8(output.stdout)?;
    for required in [
        "codec_name=h264",
        "codec_name=aac",
        "r_frame_rate=30/1",
        "sample_rate=48000",
    ] {
        if !metadata.contains(required) {
            return Err(
                format!("ffprobe metadata does not contain {required:?}: {metadata}").into(),
            );
        }
    }
    Ok(metadata)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let ffmpeg = ffmpeg_program();
    let ffprobe = ffprobe_program();
    let temp = TempDir::new("av-sync")?;
    let raw_video_path: PathBuf = temp.path().join("sync.rgb");
    let audio_path = temp.path().join("pulses.wav");
    let output_path = temp.path().join("sync.mp4");

    let video = render_sync_video();
    fs::write(&raw_video_path, video)?;

    let pulses = PULSE_STARTS
        .iter()
        .map(|start| AudioPulse {
            start_sample: *start,
            length_samples: PULSE_LENGTH,
        })
        .collect::<Vec<_>>();
    let wav = render_pulse_audio(TOTAL_SAMPLES as u64, SAMPLE_RATE, &pulses)?;
    fs::write(&audio_path, wav)?;

    encode_and_mux(&ffmpeg, &raw_video_path, &audio_path, &output_path)?;
    let metadata = verify_stream_metadata(&ffprobe, &output_path)?;

    let decoded_video = decode_video_rgb(&ffmpeg, &output_path)?;
    let flashes = verify_video_frames(&decoded_video)?;

    let decoded_audio = decode_audio_pcm(&ffmpeg, &output_path)?;
    let samples = decode_pcm_samples(&decoded_audio)?;
    let pulse_starts = find_pulse_starts(&samples);
    if pulse_starts.len() != PULSE_STARTS.len() {
        return Err(format!(
            "expected {} audio pulses, detected {} at {pulse_starts:?}",
            PULSE_STARTS.len(),
            pulse_starts.len()
        )
        .into());
    }

    let mut offsets_ms = Vec::new();
    for (flash_frame, pulse_start) in flashes.iter().zip(pulse_starts.iter()) {
        let video_seconds = *flash_frame as f64 / f64::from(FPS);
        let audio_seconds = *pulse_start as f64 / f64::from(SAMPLE_RATE);
        offsets_ms.push((video_seconds - audio_seconds).abs() * 1000.0);
    }
    let max_offset_ms = offsets_ms.iter().copied().fold(0.0_f64, f64::max);
    if max_offset_ms > MAX_SYNC_OFFSET_MS {
        return Err(format!(
            "audio/video sync offset {max_offset_ms:.3} ms exceeds {MAX_SYNC_OFFSET_MS:.3} ms"
        )
        .into());
    }

    println!("ffmpeg: {}", ffmpeg.to_string_lossy());
    println!("ffprobe: {}", ffprobe.to_string_lossy());
    println!("stream metadata:");
    for line in metadata.lines() {
        println!("  {line}");
    }
    println!(
        "video: decoded_frames={}, flash_frames={flashes:?}",
        decoded_video.len() / frame_byte_len()
    );
    println!(
        "audio: decoded_samples={}, pulse_starts={pulse_starts:?}, pulse_amplitude={PULSE_AMPLITUDE}",
        samples.len()
    );
    println!(
        "sync: offsets_ms={offsets_ms:?}, max_abs_offset_ms={max_offset_ms:.3}, threshold_ms={MAX_SYNC_OFFSET_MS:.1}, result=pass"
    );
    Ok(())
}

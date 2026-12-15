//! Deterministic G02 fixture data and the fixed-file locator.
//!
//! Probes read these files from `experiments/g02_media/fixtures/`; the
//! generator binary writes them and the manifest records their SHA-256.

use crate::frame_pattern::{render_indexed_rgb_frames, FramePatternError};
use crate::{render_pulse_audio, AudioPulse, TimeError};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const WIDTH: u32 = 64;
pub const HEIGHT: u32 = 64;
pub const CFR_FRAME_COUNT: u32 = 64;
pub const VFR_FRAME_COUNT: u32 = 13;
pub const SPEED_SOURCE_FRAMES: u32 = 60;
pub const TRANSITION_CLIP_FRAMES: u32 = 30;
pub const AV_FRAME_COUNT: u32 = 60;
pub const AV_FLASH_FRAMES: [usize; 2] = [15, 45];
pub const SAMPLE_RATE: u32 = 48_000;
pub const AV_TOTAL_SAMPLES: u64 = 96_000;
pub const AV_PULSE_STARTS: [u64; 2] = [24_000, 72_000];
pub const AV_PULSE_LENGTH: u32 = 96;
pub const ALPHA_BLOCK_START: u32 = 16;
pub const ALPHA_BLOCK_END: u32 = 48;
pub const ALPHA_LEVEL: u8 = 128;
pub const SOLID_BARS: [[u8; 3]; 4] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [128, 128, 128]];
pub const BAR_CENTERS: [u32; 4] = [8, 24, 40, 56];
pub const GRADIENT_SAMPLES: [u32; 5] = [0, 16, 32, 48, 63];

pub const CFR_INDEXED_FILE: &str = "cfr-indexed-64f-30fps.rgb";
pub const VFR_INDEXED_FILE: &str = "vfr-indexed-13f.rgb";
pub const SPEED_SOURCE_FILE: &str = "speed-source-60f.rgb";
pub const TRANSITION_CLIP_FILE: &str = "transition-clip-30f.rgb";
pub const AV_SYNC_VIDEO_FILE: &str = "av-sync-60f.rgb";
pub const AV_SYNC_WAV_FILE: &str = "pulses-48k-2s.wav";
pub const ALPHA_FILE: &str = "alpha-64.rgba";
pub const COLOR_FILE: &str = "colors-64.rgb";
pub const MANIFEST_FILE: &str = "manifest.json";

pub fn frame_rgb_len() -> usize {
    (WIDTH as usize) * (HEIGHT as usize) * 3
}

pub fn frame_rgba_len() -> usize {
    (WIDTH as usize) * (HEIGHT as usize) * 4
}

pub fn rgb_offset(x: u32, y: u32) -> usize {
    (y as usize * WIDTH as usize + x as usize) * 3
}

pub fn rgba_offset(x: u32, y: u32) -> usize {
    (y as usize * WIDTH as usize + x as usize) * 4
}

pub fn fixture_path(file_name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(file_name)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn cfr_rgb_frames() -> Result<Vec<u8>, FramePatternError> {
    render_indexed_rgb_frames(CFR_FRAME_COUNT, WIDTH, HEIGHT)
}

pub fn vfr_rgb_frames() -> Result<Vec<u8>, FramePatternError> {
    render_indexed_rgb_frames(VFR_FRAME_COUNT, WIDTH, HEIGHT)
}

pub fn speed_source_rgb_frames() -> Result<Vec<u8>, FramePatternError> {
    render_indexed_rgb_frames(SPEED_SOURCE_FRAMES, WIDTH, HEIGHT)
}

pub fn transition_clip_rgb_frames() -> Result<Vec<u8>, FramePatternError> {
    render_indexed_rgb_frames(TRANSITION_CLIP_FRAMES, WIDTH, HEIGHT)
}

pub fn av_sync_video_rgb() -> Vec<u8> {
    let frame_len = frame_rgb_len();
    let mut output = Vec::with_capacity(frame_len * AV_FRAME_COUNT as usize);
    for frame in 0..AV_FRAME_COUNT {
        let value = if AV_FLASH_FRAMES.contains(&(frame as usize)) {
            240_u8
        } else {
            16_u8
        };
        output.extend(std::iter::repeat_n(value, frame_len));
    }
    output
}

pub fn av_sync_wav() -> Result<Vec<u8>, TimeError> {
    let pulses = AV_PULSE_STARTS
        .iter()
        .map(|start| AudioPulse {
            start_sample: *start,
            length_samples: AV_PULSE_LENGTH,
        })
        .collect::<Vec<_>>();
    render_pulse_audio(AV_TOTAL_SAMPLES, SAMPLE_RATE, &pulses)
}

pub fn alpha_rgba() -> Vec<u8> {
    let mut output = vec![0_u8; frame_rgba_len()];
    for y in ALPHA_BLOCK_START..ALPHA_BLOCK_END {
        for x in ALPHA_BLOCK_START..ALPHA_BLOCK_END {
            let offset = rgba_offset(x, y);
            output[offset] = 255;
            output[offset + 1] = 0;
            output[offset + 2] = 0;
            output[offset + 3] = ALPHA_LEVEL;
        }
    }
    output
}

pub fn solid_rgb(color: [u8; 3]) -> Vec<u8> {
    let mut output = Vec::with_capacity(frame_rgb_len());
    for _ in 0..(WIDTH * HEIGHT) {
        output.extend_from_slice(&color);
    }
    output
}

pub fn color_rgb() -> Vec<u8> {
    let mut output = vec![0_u8; frame_rgb_len()];
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let color = if y < HEIGHT / 2 {
                SOLID_BARS[(x / (WIDTH / 4)) as usize]
            } else {
                let value = ((x * 255) / (WIDTH - 1)) as u8;
                [value, value, value]
            };
            let offset = rgb_offset(x, y);
            output[offset] = color[0];
            output[offset + 1] = color[1];
            output[offset + 2] = color[2];
        }
    }
    output
}

pub fn gradient_expected() -> Vec<[u8; 3]> {
    GRADIENT_SAMPLES
        .iter()
        .map(|x| {
            let value = ((*x * 255) / (WIDTH - 1)) as u8;
            [value, value, value]
        })
        .collect()
}

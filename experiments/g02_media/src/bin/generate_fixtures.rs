//! Writes deterministic G02 raw fixtures and their SHA-256 manifest.
//!
//! Usage: `generate_fixtures [output-directory]`. The default output directory
//! is `experiments/g02_media/fixtures/`.

use autov_g02_media::fixtures::{
    alpha_rgba, av_sync_video_rgb, av_sync_wav, cfr_rgb_frames, color_rgb, fixture_path,
    sha256_hex, speed_source_rgb_frames, transition_clip_rgb_frames, vfr_rgb_frames, ALPHA_FILE,
    AV_SYNC_VIDEO_FILE, AV_SYNC_WAV_FILE, CFR_INDEXED_FILE, COLOR_FILE, MANIFEST_FILE,
    SPEED_SOURCE_FILE, TRANSITION_CLIP_FILE, VFR_INDEXED_FILE,
};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
struct FixtureEntry {
    id: &'static str,
    file: &'static str,
    bytes: usize,
    sha256: String,
    description: &'static str,
}

#[derive(Serialize)]
struct Manifest {
    schema_version: u32,
    fixtures: Vec<FixtureEntry>,
}

fn write_fixture(
    directory: &Path,
    id: &'static str,
    file: &'static str,
    bytes: &[u8],
    description: &'static str,
) -> Result<FixtureEntry, Box<dyn std::error::Error>> {
    let destination = directory.join(file);
    fs::write(&destination, bytes)?;
    Ok(FixtureEntry {
        id,
        file,
        bytes: bytes.len(),
        sha256: sha256_hex(bytes),
        description,
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let directory = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            fixture_path(MANIFEST_FILE)
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf()
        });
    fs::create_dir_all(&directory)?;

    let fixtures = vec![
        write_fixture(
            &directory,
            "cfr-indexed",
            CFR_INDEXED_FILE,
            &cfr_rgb_frames()?,
            "64 indexed RGB24 frames, 64x64, for CFR trim probes",
        )?,
        write_fixture(
            &directory,
            "vfr-indexed",
            VFR_INDEXED_FILE,
            &vfr_rgb_frames()?,
            "13 indexed RGB24 frames for VFR PTS probes",
        )?,
        write_fixture(
            &directory,
            "speed-source",
            SPEED_SOURCE_FILE,
            &speed_source_rgb_frames()?,
            "60 indexed RGB24 frames for speed probes",
        )?,
        write_fixture(
            &directory,
            "transition-clip",
            TRANSITION_CLIP_FILE,
            &transition_clip_rgb_frames()?,
            "30 indexed RGB24 frames for transition probes",
        )?,
        write_fixture(
            &directory,
            "av-sync-video",
            AV_SYNC_VIDEO_FILE,
            &av_sync_video_rgb(),
            "60 RGB24 frames with flash frames 15 and 45",
        )?,
        write_fixture(
            &directory,
            "av-sync-audio",
            AV_SYNC_WAV_FILE,
            &av_sync_wav()?,
            "48kHz mono 16-bit WAV with pulses at samples 24000 and 72000",
        )?,
        write_fixture(
            &directory,
            "alpha",
            ALPHA_FILE,
            &alpha_rgba(),
            "64x64 RGBA with a 32x32 50% red block",
        )?,
        write_fixture(
            &directory,
            "colors",
            COLOR_FILE,
            &color_rgb(),
            "64x64 RGB color bars and grayscale gradient",
        )?,
    ];

    let manifest = Manifest {
        schema_version: 1,
        fixtures,
    };
    let manifest_path = directory.join(MANIFEST_FILE);
    fs::write(&manifest_path, serde_json::to_vec_pretty(&manifest)?)?;

    println!("fixture directory: {}", directory.display());
    for fixture in &manifest.fixtures {
        println!("{} {} {}", fixture.id, fixture.bytes, fixture.sha256);
    }
    println!("manifest: {}", manifest_path.display());
    Ok(())
}

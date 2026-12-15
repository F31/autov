use autov_g02_media::fixtures::{
    alpha_rgba, av_sync_video_rgb, av_sync_wav, cfr_rgb_frames, color_rgb, fixture_path,
    sha256_hex, speed_source_rgb_frames, transition_clip_rgb_frames, vfr_rgb_frames, ALPHA_FILE,
    AV_SYNC_VIDEO_FILE, AV_SYNC_WAV_FILE, CFR_INDEXED_FILE, COLOR_FILE, MANIFEST_FILE,
    SPEED_SOURCE_FILE, TRANSITION_CLIP_FILE, VFR_INDEXED_FILE,
};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;

#[test]
fn fixture_files_match_the_recorded_manifest_and_generators() {
    let raw_manifest = fs::read(fixture_path(MANIFEST_FILE)).expect("fixture manifest must exist");
    let manifest: Value =
        serde_json::from_slice(&raw_manifest).expect("fixture manifest must be JSON");
    let entries = manifest["fixtures"]
        .as_array()
        .expect("manifest.fixtures must be an array");

    let generated: Vec<(&str, Vec<u8>)> = vec![
        (CFR_INDEXED_FILE, cfr_rgb_frames().expect("CFR fixture")),
        (VFR_INDEXED_FILE, vfr_rgb_frames().expect("VFR fixture")),
        (
            SPEED_SOURCE_FILE,
            speed_source_rgb_frames().expect("speed fixture"),
        ),
        (
            TRANSITION_CLIP_FILE,
            transition_clip_rgb_frames().expect("transition fixture"),
        ),
        (AV_SYNC_VIDEO_FILE, av_sync_video_rgb()),
        (AV_SYNC_WAV_FILE, av_sync_wav().expect("audio fixture")),
        (ALPHA_FILE, alpha_rgba()),
        (COLOR_FILE, color_rgb()),
    ];
    let expected_files: BTreeSet<&str> = generated.iter().map(|(file, _)| *file).collect();
    let generated_by_file: std::collections::BTreeMap<&str, &[u8]> = generated
        .iter()
        .map(|(file, bytes)| (*file, bytes.as_slice()))
        .collect();

    let mut actual_files = BTreeSet::new();

    for entry in entries {
        let file = entry["file"].as_str().expect("fixture file name");
        let recorded_bytes = entry["bytes"]
            .as_u64()
            .expect("fixture byte count must be an integer") as usize;
        let recorded_hash = entry["sha256"].as_str().expect("fixture hash");
        let on_disk = fs::read(fixture_path(file)).expect("fixture file must exist");
        let generated_bytes = generated_by_file
            .get(file)
            .copied()
            .unwrap_or_else(|| panic!("unexpected fixture entry {file}"));

        assert_eq!(on_disk.len(), recorded_bytes, "size mismatch for {file}");
        assert_eq!(
            sha256_hex(&on_disk),
            recorded_hash,
            "sha256 mismatch for {file}"
        );
        assert_eq!(
            on_disk.as_slice(),
            generated_bytes,
            "fixture file diverges from generator output for {file}"
        );
        actual_files.insert(file.to_owned());
    }

    let actual: BTreeSet<&str> = actual_files.iter().map(String::as_str).collect();
    assert_eq!(actual, expected_files);
}

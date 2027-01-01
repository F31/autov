//! Local-file import provider tests. Image tests need only Skia; video tests
//! explicitly report `not_run` when the FFmpeg environment is unavailable.

use autov_contracts::canonical::sha256_hex;
use autov_contracts::capability::{FileSource, LocalImportRequest, MediaComposeRequest};
use autov_contracts::content::{
    AssetKind, ContentHash, DatasetColumnSpec, DatasetImportSpec, DatasetSnapshot,
    DatasetValueKind, RepresentationKind,
};
use autov_contracts::error::ErrorCode;
use autov_contracts::ports::{CancelToken, LocalImportProvider, MediaComposeProvider};
use autov_contracts::time::Fps;
use autov_providers::{FfmpegMediaProvider, LocalFileImportProvider};
use skia_safe::{surfaces, Color as SkiaColor, EncodedImageFormat};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "autov-providers-local-import-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create test temp directory");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn write_encoded_image(path: &Path, width: i32, height: i32, format: EncodedImageFormat) {
    let mut surface = surfaces::raster_n32_premul((width, height)).expect("test surface");
    surface
        .canvas()
        .clear(SkiaColor::from_argb(255, 20, 40, 60));
    let image = surface.image_snapshot();
    let data = image
        .encode(None::<&mut skia_safe::gpu::DirectContext>, format, 100)
        .expect("encode test image");
    fs::write(path, data.as_bytes()).expect("write test image");
}

fn write_png(path: &Path, width: i32, height: i32) {
    write_encoded_image(path, width, height, EncodedImageFormat::PNG);
}

fn deterministic_image_mutations(original: &[u8]) -> Vec<Vec<u8>> {
    let mut inputs = vec![
        Vec::new(),
        b"\x89PNG\r\n\x1a\n".to_vec(),
        original[..(original.len() / 2).max(1)].to_vec(),
        original[..original.len() - 1].to_vec(),
    ];
    let mut seed = 0x5eed_u64 ^ original.len() as u64;
    for _ in 0..64 {
        let mut mutated = original.to_vec();
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let index = (seed as usize) % mutated.len();
        mutated[index] ^= ((seed >> 32) as u8).max(1);
        inputs.push(mutated);
    }
    inputs
}

fn write_pcm_wav(path: &Path, sample_rate: u32, sample_count: u32) {
    let data_len = sample_count * 2;
    let mut bytes = Vec::with_capacity((data_len + 44) as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36_u32 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVE");
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    bytes.resize(bytes.len() + data_len as usize, 0);
    fs::write(path, bytes).expect("write WAV fixture");
}

fn file_source(path: &Path) -> FileSource {
    let bytes = fs::read(path).expect("read source fixture");
    FileSource {
        path: path.to_string_lossy().into_owned(),
        content_hash: ContentHash::new(sha256_hex(&bytes)).expect("valid hash"),
        byte_len: bytes.len() as u64,
    }
}

fn request(source: FileSource, destination: &Path) -> LocalImportRequest {
    LocalImportRequest {
        source,
        destination_dir: destination.to_string_lossy().into_owned(),
        max_bytes: 16 * 1024 * 1024,
        purpose: autov_contracts::capability::SourceFetchPurpose::ImportForEditing,
        access_right_confirmed: true,
        use_right_confirmed: true,
        declarant: "test-user".to_owned(),
        acquired_at_ms: Some(1),
        dataset: None,
    }
}

fn dataset_request(
    source: FileSource,
    destination: &Path,
    spec: DatasetImportSpec,
) -> LocalImportRequest {
    let mut request = request(source, destination);
    request.dataset = Some(spec);
    request
}

fn dataset_columns() -> Vec<DatasetColumnSpec> {
    vec![
        DatasetColumnSpec {
            name: "product_id".to_owned(),
            kind: DatasetValueKind::String,
            unit: None,
            required: true,
        },
        DatasetColumnSpec {
            name: "price".to_owned(),
            kind: DatasetValueKind::Number,
            unit: Some("ms".to_owned()),
            required: true,
        },
        DatasetColumnSpec {
            name: "stock".to_owned(),
            kind: DatasetValueKind::Number,
            unit: None,
            required: true,
        },
        DatasetColumnSpec {
            name: "active".to_owned(),
            kind: DatasetValueKind::Boolean,
            unit: None,
            required: true,
        },
    ]
}

fn dataset_spec(expected_rows: Option<u64>) -> DatasetImportSpec {
    DatasetImportSpec {
        source: "inventory".to_owned(),
        key: "product_id".to_owned(),
        expected_rows,
        columns: dataset_columns(),
    }
}

fn real_ffmpeg_paths() -> Option<(PathBuf, PathBuf)> {
    let ffmpeg = std::env::var_os("AUTOV_FFMPEG").filter(|value| !value.is_empty())?;
    let ffprobe = std::env::var_os("AUTOV_FFPROBE").filter(|value| !value.is_empty())?;
    Some((PathBuf::from(ffmpeg), PathBuf::from(ffprobe)))
}

#[test]
fn local_image_import_registers_checked_thumbnail() {
    let dir = TempDir::new("image");
    let source_path = dir.path().join("image.png");
    write_png(&source_path, 640, 360);
    let source = file_source(&source_path);
    let provider = LocalFileImportProvider::new(None, None);
    let result = provider
        .import_local(&request(source.clone(), dir.path()), &CancelToken::new())
        .expect("valid image import");
    assert_eq!(result.media_type, "image/png");
    assert_eq!(result.content_hash, source.content_hash);
    assert_eq!(result.byte_len, source.byte_len);
    assert!(result.format_report.supported);
    assert!(result.format_report.thumbnail_generated);
    assert!(!result.format_report.proxy_generated);
    assert_eq!(result.derivatives.len(), 1);
    assert_eq!(
        result.derivatives[0].representation_kind,
        RepresentationKind::Thumbnail
    );
    assert!(Path::new(&result.output_path).is_file());
    assert!(Path::new(&result.derivatives[0].output_path).is_file());
    assert!(Path::new(&result.derivatives[0].output_path)
        .to_string_lossy()
        .contains("thumbnail.png"));
}

#[test]
fn local_import_output_names_are_fixed_inside_destination() {
    let dir = TempDir::new("fixed-output-names");
    let source_path = dir.path().join("escape.png");
    write_png(&source_path, 32, 32);
    let source = file_source(&source_path);
    let destination = dir.path().join("staging");
    let provider = LocalFileImportProvider::new(None, None);
    let result = provider
        .import_local(&request(source, &destination), &CancelToken::new())
        .expect("valid image import");
    assert_eq!(
        Path::new(&result.output_path),
        destination.join("original").as_path()
    );
    assert_eq!(
        Path::new(&result.derivatives[0].output_path),
        destination.join("thumbnail.png").as_path()
    );
    let mut names = fs::read_dir(&destination)
        .expect("read staging")
        .map(|entry| {
            entry
                .expect("staging entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(
        names,
        vec!["original".to_owned(), "thumbnail.png".to_owned()]
    );
    assert!(!dir.path().join("thumbnail.png").exists());
}

#[test]
fn local_csv_import_registers_typed_dataset_snapshot() {
    let dir = TempDir::new("dataset-csv");
    let source_path = dir.path().join("inventory.csv");
    let csv = "product_id,price,stock,active\np1,12.5ms,10,true\np2,7ms,3,false\n";
    fs::write(&source_path, csv).expect("write CSV fixture");
    let source = file_source(&source_path);
    let provider = LocalFileImportProvider::new(None, None);
    let result = provider
        .import_local(
            &dataset_request(source.clone(), dir.path(), dataset_spec(Some(2))),
            &CancelToken::new(),
        )
        .expect("valid dataset import");
    assert_eq!(result.asset_kind, AssetKind::DatasetAsset);
    assert_eq!(result.media_type, "application/json");
    assert!(result.derivatives.is_empty());
    assert_eq!(result.format_report.detected_format, "csv");
    assert!(result.format_report.supported);
    let report = result.dataset_report.as_ref().expect("dataset report");
    assert_eq!(report.row_count, 2);
    assert_eq!(report.source, "inventory");
    assert_eq!(report.source_hash, source.content_hash);
    assert!(report.diagnostics.is_empty());
    let snapshot: DatasetSnapshot =
        serde_json::from_slice(&fs::read(&result.output_path).expect("read dataset snapshot"))
            .expect("parse dataset snapshot");
    assert_eq!(snapshot.schema_version, 1);
    assert_eq!(snapshot.report.row_count, 2);
    assert_eq!(snapshot.rows[0]["product_id"], serde_json::json!("p1"));
    assert_eq!(snapshot.rows[0]["price"], serde_json::json!(12.5));
    assert_eq!(snapshot.rows[0]["stock"], serde_json::json!(10.0));
    assert_eq!(snapshot.rows[0]["active"], serde_json::json!(true));
}

#[test]
fn local_json_import_registers_typed_dataset_snapshot() {
    let dir = TempDir::new("dataset-json");
    let source_path = dir.path().join("inventory.json");
    let json = r#"{"rows":[
        {"product_id":"p1","price":"12.5ms","stock":10,"active":true},
        {"product_id":"p2","price":7,"stock":3,"active":false}
    ]}"#;
    fs::write(&source_path, json).expect("write JSON fixture");
    let source = file_source(&source_path);
    let provider = LocalFileImportProvider::new(None, None);
    let result = provider
        .import_local(
            &dataset_request(source, dir.path(), dataset_spec(Some(2))),
            &CancelToken::new(),
        )
        .expect("valid JSON dataset import");
    assert_eq!(result.asset_kind, AssetKind::DatasetAsset);
    assert_eq!(result.format_report.detected_format, "json");
    let report = result.dataset_report.as_ref().expect("dataset report");
    assert_eq!(report.row_count, 2);
    assert!(report.diagnostics.is_empty());
    let snapshot: DatasetSnapshot =
        serde_json::from_slice(&fs::read(&result.output_path).expect("read dataset snapshot"))
            .expect("parse dataset snapshot");
    assert_eq!(snapshot.rows[1]["price"], serde_json::json!(7));
    assert_eq!(snapshot.rows[1]["active"], serde_json::json!(false));
}

#[test]
fn local_dataset_import_reports_row_diagnostics_without_dropping_rows() {
    let dir = TempDir::new("dataset-diagnostics");
    let source_path = dir.path().join("inventory.csv");
    let csv = "product_id,price,stock,active\np1,12.5ms,10,true\np1,NaN,3,false\n,3s,5,maybe\n";
    fs::write(&source_path, csv).expect("write malformed CSV fixture");
    let provider = LocalFileImportProvider::new(None, None);
    let error = provider
        .import_local(
            &dataset_request(file_source(&source_path), dir.path(), dataset_spec(Some(3))),
            &CancelToken::new(),
        )
        .expect_err("invalid dataset rows must be rejected with diagnostics");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    let diagnostics = error
        .details
        .as_ref()
        .and_then(|details| details.get("diagnostics"))
        .and_then(|diagnostics| diagnostics.as_array())
        .expect("structured diagnostics");
    let codes = diagnostics
        .iter()
        .filter_map(|diagnostic| diagnostic.get("code").and_then(|code| code.as_str()))
        .collect::<Vec<_>>();
    assert!(codes.contains(&"duplicate_key"));
    assert!(codes.contains(&"non_finite_number"));
    assert!(codes.contains(&"missing_key"));
    assert!(codes.contains(&"unit_mismatch"));
    assert!(codes.contains(&"invalid_type"));
    assert!(!dir.path().join("data-snapshot.json").exists());
}

#[test]
fn local_dataset_import_checks_expected_row_count() {
    let dir = TempDir::new("dataset-row-count");
    let source_path = dir.path().join("inventory.csv");
    fs::write(
        &source_path,
        "product_id,price,stock,active\np1,1ms,2,true\n",
    )
    .expect("write CSV fixture");
    let provider = LocalFileImportProvider::new(None, None);
    let error = provider
        .import_local(
            &dataset_request(file_source(&source_path), dir.path(), dataset_spec(Some(2))),
            &CancelToken::new(),
        )
        .expect_err("row count mismatch must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    let diagnostics = error
        .details
        .as_ref()
        .and_then(|details| details.get("diagnostics"))
        .and_then(|diagnostics| diagnostics.as_array())
        .expect("structured diagnostics");
    assert!(diagnostics
        .iter()
        .any(|diagnostic| diagnostic["code"] == "row_count_mismatch"));
}

#[test]
fn local_csv_import_handles_quoted_fields_and_newlines() {
    let dir = TempDir::new("dataset-csv-quotes");
    let source_path = dir.path().join("inventory.csv");
    fs::write(
        &source_path,
        "product_id,label\np1,\"Widget, Pro\"\np2,\"line one\nline two \"\"quoted\"\"\"\n",
    )
    .expect("write quoted CSV fixture");
    let spec = DatasetImportSpec {
        source: "inventory".to_owned(),
        key: "product_id".to_owned(),
        expected_rows: Some(2),
        columns: vec![
            DatasetColumnSpec {
                name: "product_id".to_owned(),
                kind: DatasetValueKind::String,
                unit: None,
                required: true,
            },
            DatasetColumnSpec {
                name: "label".to_owned(),
                kind: DatasetValueKind::String,
                unit: None,
                required: true,
            },
        ],
    };
    let provider = LocalFileImportProvider::new(None, None);
    let result = provider
        .import_local(
            &dataset_request(file_source(&source_path), dir.path(), spec),
            &CancelToken::new(),
        )
        .expect("quoted CSV import");
    let snapshot: DatasetSnapshot =
        serde_json::from_slice(&fs::read(&result.output_path).expect("read dataset snapshot"))
            .expect("parse dataset snapshot");
    assert_eq!(snapshot.rows[0]["label"], serde_json::json!("Widget, Pro"));
    assert_eq!(
        snapshot.rows[1]["label"],
        serde_json::json!("line one\nline two \"quoted\"")
    );
}

#[test]
fn local_import_rejects_oversized_stream_before_writing_result() {
    let dir = TempDir::new("oversized");
    let source_path = dir.path().join("image.png");
    write_png(&source_path, 64, 64);
    let mut source = file_source(&source_path);
    source.byte_len = 1;
    let mut request = request(source, dir.path());
    request.max_bytes = 10;
    let provider = LocalFileImportProvider::new(None, None);
    let error = provider
        .import_local(&request, &CancelToken::new())
        .expect_err("oversized source must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert!(!dir.path().join("original").exists());
    assert!(!dir.path().join("thumbnail.png").exists());
}

#[test]
fn local_import_rejects_source_changed_after_planning() {
    let dir = TempDir::new("changed");
    let source_path = dir.path().join("image.png");
    write_png(&source_path, 64, 64);
    let source = file_source(&source_path);
    write_png(&source_path, 64, 64);
    fs::write(&source_path, b"changed bytes").expect("mutate source");
    let provider = LocalFileImportProvider::new(None, None);
    let error = provider
        .import_local(&request(source, dir.path()), &CancelToken::new())
        .expect_err("changed source must fail");
    assert_eq!(error.code, ErrorCode::InvalidInput);
}

#[test]
fn local_video_import_generates_proxy_and_thumbnail() {
    let Some((ffmpeg_path, ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping local video import test");
        return;
    };
    let dir = TempDir::new("video");
    let frames = dir.path().join("frames");
    fs::create_dir_all(&frames).expect("create frames dir");
    for index in 0..6 {
        write_png(&frames.join(format!("frame_{index:06}.png")), 64, 64);
    }
    let provider = FfmpegMediaProvider::from_env().expect("FFmpeg provider from env");
    let video_path = dir.path().join("source.mp4");
    provider
        .compose_frames(
            &MediaComposeRequest {
                frames_dir: frames.to_string_lossy().into_owned(),
                frame_pattern: "frame_%06d.png".to_owned(),
                first_frame: 0,
                frame_count: 6,
                fps: Fps::new(30, 1).expect("fps"),
                width: 64,
                height: 64,
                output_path: video_path.to_string_lossy().into_owned(),
                video_codec: "libopenh264".to_owned(),

                mux_timing: None,

                audio_input_path: None,

                audio_gain_db: None,

                audio_mix_inputs: Vec::new(),

                audio_fade_in_samples: None,

                audio_fade_out_samples: None,

                audio_loudness_target_lufs: None,

                audio_true_peak_db: None,

                audio_lra_lu: None,
                video_inputs: Vec::new(),
            },
            &CancelToken::new(),
        )
        .expect("compose local video fixture");
    let source = file_source(&video_path);
    let importer = LocalFileImportProvider::new(Some(ffmpeg_path), Some(ffprobe_path));
    let imported = importer
        .import_local(&request(source.clone(), dir.path()), &CancelToken::new())
        .expect("valid video import");
    assert_eq!(imported.media_type, "video/mp4");
    assert!(imported.format_report.supported);
    assert!(imported.format_report.proxy_generated);
    assert!(imported.format_report.thumbnail_generated);
    let kinds = imported
        .derivatives
        .iter()
        .map(|derivative| derivative.representation_kind)
        .collect::<Vec<_>>();
    assert!(kinds.contains(&RepresentationKind::Proxy));
    assert!(kinds.contains(&RepresentationKind::Thumbnail));
    for derivative in &imported.derivatives {
        assert!(Path::new(&derivative.output_path).is_file());
        assert!(derivative.byte_len > 0);
    }
}

#[test]
fn local_video_with_audio_import_generates_audio_video_proxy() {
    let Some((ffmpeg_path, ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!(
            "not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping audio/video local import test"
        );
        return;
    };
    let dir = TempDir::new("video-audio");
    let video_path = dir.path().join("source.mp4");
    let status = Command::new(&ffmpeg_path)
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=64x64:rate=30:duration=0.2",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=0.2",
            "-c:v",
            "libopenh264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ])
        .arg(&video_path)
        .status()
        .expect("run FFmpeg fixture generation");
    assert!(status.success(), "FFmpeg fixture generation must succeed");
    let importer = LocalFileImportProvider::new(Some(ffmpeg_path), Some(ffprobe_path));
    let imported = importer
        .import_local(
            &request(file_source(&video_path), dir.path()),
            &CancelToken::new(),
        )
        .expect("valid audio/video import");
    assert_eq!(imported.media_type, "video/mp4");
    assert!(imported
        .derivatives
        .iter()
        .any(|derivative| derivative.representation_kind == RepresentationKind::Proxy));
    assert!(imported
        .derivatives
        .iter()
        .any(|derivative| derivative.representation_kind == RepresentationKind::Thumbnail));
}

#[test]
fn local_audio_import_validates_without_preview_derivatives() {
    let Some((ffmpeg_path, ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping local audio import test");
        return;
    };
    let dir = TempDir::new("audio");
    let audio_path = dir.path().join("tone.wav");
    write_pcm_wav(&audio_path, 8_000, 800);
    let importer = LocalFileImportProvider::new(Some(ffmpeg_path), Some(ffprobe_path));
    let import = importer
        .import_local(
            &request(file_source(&audio_path), dir.path()),
            &CancelToken::new(),
        )
        .expect("valid audio import");
    assert_eq!(import.media_type, "audio/wav");
    assert!(import.derivatives.is_empty());
    assert!(!import.format_report.proxy_generated);
    assert!(!import.format_report.thumbnail_generated);
}

#[test]
fn malformed_png_and_jpeg_mutations_return_validated_results_or_structured_errors() {
    let dir = TempDir::new("image-mutations");
    let importer = LocalFileImportProvider::new(None, None);
    for (extension, format, media_type) in [
        ("png", EncodedImageFormat::PNG, "image/png"),
        ("jpg", EncodedImageFormat::JPEG, "image/jpeg"),
    ] {
        let valid_path = dir.path().join(format!("valid.{extension}"));
        write_encoded_image(&valid_path, 64, 64, format);
        let original = fs::read(&valid_path).expect("read valid image");
        for (index, bytes) in deterministic_image_mutations(&original)
            .into_iter()
            .enumerate()
        {
            let source_path = dir
                .path()
                .join(format!("mutated-{extension}-{index}.{extension}"));
            fs::write(&source_path, &bytes).expect("write mutated image");
            let destination = dir.path().join(format!("destination-{extension}-{index}"));
            fs::create_dir_all(&destination).expect("create destination");
            match importer.import_local(
                &request(file_source(&source_path), &destination),
                &CancelToken::new(),
            ) {
                Ok(result) => {
                    assert_eq!(result.media_type, media_type);
                    assert_eq!(result.content_hash, file_source(&source_path).content_hash);
                }
                Err(error) => {
                    assert!(!error.message.trim().is_empty());
                }
            }
        }
    }
}

fn extended_image_mutations(original: &[u8], rounds: usize) -> Vec<Vec<u8>> {
    let mut inputs = vec![
        Vec::new(),
        original[..(original.len() / 4).max(1)].to_vec(),
        original[..(original.len() / 16).max(1)].to_vec(),
    ];
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64 ^ original.len() as u64;
    for _ in 0..rounds {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let mut mutated = original.to_vec();
        match (seed >> 60) & 3 {
            0 => {
                if !mutated.is_empty() {
                    let length = (seed >> 8) as usize % mutated.len();
                    mutated.truncate(length);
                }
            }
            1 => {
                if !mutated.is_empty() {
                    let flips = 1 + ((seed >> 16) as usize % 4);
                    for index in 0..flips {
                        let position = ((seed >> (24 + index * 8)) as usize) % mutated.len();
                        let mask = ((seed >> (32 + index * 4)) as u8).max(1);
                        mutated[position] ^= mask;
                    }
                }
            }
            2 => {
                let position = if mutated.is_empty() {
                    0
                } else {
                    (seed as usize) % mutated.len()
                };
                let count = 1 + ((seed >> 24) as usize % 8);
                let value = ((seed >> 32) & 0xff) as u8;
                mutated.splice(position..position, std::iter::repeat(value).take(count));
            }
            _ => {
                if mutated.len() > 1 {
                    let start = (seed as usize) % mutated.len();
                    let length = 1 + ((seed >> 24) as usize % (mutated.len() - start));
                    mutated.drain(start..(start + length).min(mutated.len()));
                } else {
                    mutated.clear();
                }
            }
        }
        inputs.push(mutated);
    }
    inputs
}

#[test]
fn extended_deterministic_image_fuzz_returns_structured_results() {
    let dir = TempDir::new("image-fuzz");
    let importer = LocalFileImportProvider::new(None, None);
    for (extension, format, media_type) in [
        ("png", EncodedImageFormat::PNG, "image/png"),
        ("jpg", EncodedImageFormat::JPEG, "image/jpeg"),
    ] {
        let valid_path = dir.path().join(format!("valid-fuzz.{extension}"));
        write_encoded_image(&valid_path, 64, 64, format);
        let original = fs::read(&valid_path).expect("read valid image");
        for (index, bytes) in extended_image_mutations(&original, 128)
            .into_iter()
            .enumerate()
        {
            let source_path = dir
                .path()
                .join(format!("fuzz-{extension}-{index}.{extension}"));
            fs::write(&source_path, &bytes).expect("write mutated image");
            let destination = dir
                .path()
                .join(format!("fuzz-destination-{extension}-{index}"));
            fs::create_dir_all(&destination).expect("create destination");
            match importer.import_local(
                &request(file_source(&source_path), &destination),
                &CancelToken::new(),
            ) {
                Ok(result) => {
                    assert_eq!(result.media_type, media_type);
                    assert_eq!(result.content_hash, file_source(&source_path).content_hash);
                }
                Err(error) => {
                    assert!(!error.message.trim().is_empty());
                }
            }
        }
    }
}

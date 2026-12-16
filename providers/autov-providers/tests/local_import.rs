//! Local-file import provider tests. Image tests need only Skia; video tests
//! explicitly report `not_run` when the FFmpeg environment is unavailable.

use autov_contracts::canonical::sha256_hex;
use autov_contracts::capability::{FileSource, LocalImportRequest, MediaComposeRequest};
use autov_contracts::content::{ContentHash, RepresentationKind};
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

fn write_png(path: &Path, width: i32, height: i32) {
    let mut surface = surfaces::raster_n32_premul((width, height)).expect("test surface");
    surface
        .canvas()
        .clear(SkiaColor::from_argb(255, 20, 40, 60));
    let image = surface.image_snapshot();
    let data = image
        .encode(
            None::<&mut skia_safe::gpu::DirectContext>,
            EncodedImageFormat::PNG,
            100,
        )
        .expect("encode test PNG");
    fs::write(path, data.as_bytes()).expect("write test PNG");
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

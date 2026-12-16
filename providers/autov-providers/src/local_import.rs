//! Local-file import provider.
//!
//! The provider streams a selected local file into controlled staging storage,
//! verifies its planned content fingerprint, sniffs the supported Base media
//! subset, validates/decode-checks it with Skia or FFmpeg, and generates the
//! required preview derivatives. It never writes databases or final blobs.

use crate::media::process::{run_process, tail_text, ProcessRequest};
use crate::media::FfmpegMediaProvider;
use crate::source_fetch::content::{self, Detected, MediaKind};
use autov_contracts::capability::{
    FileSource, ImportDerivative, LocalImportRequest, LocalImportResult,
};
use autov_contracts::content::{ContentHash, ImportFormatReport, RepresentationKind};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::{CancelToken, LocalImportProvider};
use sha2::{Digest, Sha256};
use skia_safe::{surfaces, Color as SkiaColor, Data, EncodedImageFormat, Image, Paint, Rect};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

const STAGE: &str = "local.import";
const COPY_BUFFER_BYTES: usize = 64 * 1024;
const PREFIX_BYTES: usize = 512;
const MAX_IMAGE_SOURCE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_IMAGE_DIMENSION: i32 = 16_384;
const MAX_IMAGE_PIXELS: i64 = 8192 * 8192;
const THUMBNAIL_MAX_EDGE: u32 = 320;
const PROXY_MAX_EDGE: u32 = 1280;
const MAX_DERIVATIVE_BYTES: u64 = 1024 * 1024 * 1024;
const FFMPEG_TIMEOUT: Duration = Duration::from_secs(300);
const STDERR_LIMIT: usize = 64 * 1024;
const ERROR_TAIL_CHARS: usize = 4096;

pub struct LocalFileImportProvider {
    ffmpeg: Option<PathBuf>,
    ffprobe: Option<PathBuf>,
}

impl LocalFileImportProvider {
    pub fn from_env() -> Self {
        match FfmpegMediaProvider::from_env() {
            Ok(provider) => Self {
                ffmpeg: Some(provider.ffmpeg_path().to_path_buf()),
                ffprobe: Some(provider.ffprobe_path().to_path_buf()),
            },
            Err(_) => Self {
                ffmpeg: None,
                ffprobe: None,
            },
        }
    }

    pub fn new(ffmpeg: Option<PathBuf>, ffprobe: Option<PathBuf>) -> Self {
        Self { ffmpeg, ffprobe }
    }
}

impl LocalImportProvider for LocalFileImportProvider {
    fn import_local(
        &self,
        request: &LocalImportRequest,
        cancel: &CancelToken,
    ) -> CoreResult<LocalImportResult> {
        request.validate()?;
        if !request.access_right_confirmed || !request.use_right_confirmed {
            return Err(CoreError::authorization_required(
                "local import requires access and use right confirmation",
            )
            .with_stage(STAGE));
        }
        if request.declarant.trim().is_empty() {
            return Err(CoreError::validation(
                "local import requires a non-empty rights declarant",
            )
            .with_stage(STAGE));
        }
        if request.acquired_at_ms.is_none_or(|value| value <= 0) {
            return Err(CoreError::validation(
                "local import requires a positive rights acquisition time",
            )
            .with_stage(STAGE));
        }
        let destination = Path::new(&request.destination_dir);
        fs::create_dir_all(destination).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!(
                    "could not create local import staging directory {:?}: {error}",
                    destination
                ),
            )
            .with_stage(STAGE)
        })?;
        let original_path = destination.join("original");
        let (prefix, byte_len, content_hash) =
            stage_local_source(&request.source, &original_path, request.max_bytes, cancel)?;
        if content_hash != request.source.content_hash || byte_len != request.source.byte_len {
            return Err(CoreError::new(
                ErrorCode::InvalidInput,
                "local source changed after the import plan was created",
            )
            .with_stage(STAGE));
        }
        let detected = content::sniff(&prefix);
        let kind = match detected {
            Detected::Media(kind) => kind,
            Detected::Html | Detected::Hls => {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedCapability,
                    "source is a web page or HLS playlist, not a supported local media file",
                )
                .with_stage(STAGE))
            }
            Detected::Unknown => {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedCapability,
                    "local file type is not in the supported Base import set",
                )
                .with_stage(STAGE))
            }
        };
        let mut derivatives = Vec::new();
        let mut warnings = Vec::new();
        let (proxy_generated, thumbnail_generated) = match kind {
            MediaKind::Png | MediaKind::Jpeg => {
                if byte_len > MAX_IMAGE_SOURCE_BYTES {
                    return Err(CoreError::validation(
                        "image source exceeds the local import decode limit",
                    )
                    .with_stage(STAGE));
                }
                let thumbnail_path = destination.join("thumbnail.png");
                write_image_thumbnail(&original_path, &thumbnail_path, cancel)?;
                derivatives.push(derivative_for_file(
                    RepresentationKind::Thumbnail,
                    &thumbnail_path,
                    "image/png",
                )?);
                (false, true)
            }
            MediaKind::Mp4 => {
                let probe = probe_staged(
                    self.ffprobe.as_deref(),
                    &original_path,
                    &content_hash,
                    byte_len,
                    cancel,
                )?;
                if !probe.has_video {
                    return Err(
                        CoreError::validation("MP4 source has no video stream").with_stage(STAGE)
                    );
                }
                if probe.video_codec.as_deref() != Some("h264") {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedCapability,
                        "Base local import supports the verified MP4/H.264 subset",
                    )
                    .with_stage(STAGE));
                }
                let width = probe.width.ok_or_else(|| {
                    CoreError::validation("MP4 source has no usable video width").with_stage(STAGE)
                })?;
                let height = probe.height.ok_or_else(|| {
                    CoreError::validation("MP4 source has no usable video height").with_stage(STAGE)
                })?;
                let ffmpeg = self.ffmpeg.as_deref().ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::UnsupportedCapability,
                        "FFmpeg is not configured for video proxy generation",
                    )
                    .with_stage(STAGE)
                })?;
                let proxy_path = destination.join("proxy.mp4");
                let (proxy_width, proxy_height) = fit_dims(width, height, PROXY_MAX_EDGE);
                write_video_proxy(
                    ffmpeg,
                    &original_path,
                    &proxy_path,
                    proxy_width,
                    proxy_height,
                    probe.has_audio,
                    cancel,
                )?;
                derivatives.push(derivative_for_file(
                    RepresentationKind::Proxy,
                    &proxy_path,
                    "video/mp4",
                )?);
                let thumbnail_path = destination.join("thumbnail.png");
                let (thumbnail_width, thumbnail_height) =
                    fit_dims(width, height, THUMBNAIL_MAX_EDGE);
                write_video_thumbnail(
                    ffmpeg,
                    &original_path,
                    &thumbnail_path,
                    thumbnail_width,
                    thumbnail_height,
                    cancel,
                )?;
                derivatives.push(derivative_for_file(
                    RepresentationKind::Thumbnail,
                    &thumbnail_path,
                    "image/png",
                )?);
                (true, true)
            }
            MediaKind::Wav | MediaKind::Mp3 => {
                let probe = probe_staged(
                    self.ffprobe.as_deref(),
                    &original_path,
                    &content_hash,
                    byte_len,
                    cancel,
                )?;
                if !probe.has_audio || probe.has_video {
                    return Err(CoreError::validation(
                        "audio source must contain audio and no video stream",
                    )
                    .with_stage(STAGE));
                }
                warnings.push("audio import does not generate a proxy or thumbnail".to_owned());
                (false, false)
            }
            MediaKind::Vtt | MediaKind::Srt => {
                validate_subtitle(&original_path, kind)?;
                warnings.push("subtitle import does not generate a proxy or thumbnail".to_owned());
                (false, false)
            }
        };
        Ok(LocalImportResult {
            output_path: original_path.to_string_lossy().into_owned(),
            content_hash,
            media_type: kind.media_type().to_owned(),
            byte_len,
            format_report: ImportFormatReport {
                detected_format: kind.format_name().to_owned(),
                media_type: kind.media_type().to_owned(),
                supported: true,
                proxy_generated,
                thumbnail_generated,
                warnings,
            },
            derivatives,
        })
    }
}

fn stage_local_source(
    source: &FileSource,
    destination: &Path,
    max_bytes: u64,
    cancel: &CancelToken,
) -> CoreResult<(Vec<u8>, u64, ContentHash)> {
    let mut input = File::open(&source.path).map_err(|error| {
        CoreError::new(
            ErrorCode::MissingInput,
            format!(
                "could not open local import source {:?}: {error}",
                source.path
            ),
        )
        .with_stage(STAGE)
    })?;
    let metadata = input.metadata().map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!(
                "could not inspect local import source {:?}: {error}",
                source.path
            ),
        )
        .with_stage(STAGE)
    })?;
    if !metadata.is_file() {
        return Err(CoreError::new(
            ErrorCode::InvalidInput,
            "local import source is not a regular file",
        )
        .with_stage(STAGE));
    }
    if metadata.len() > max_bytes {
        return Err(
            CoreError::validation("local import source exceeds max_bytes").with_stage(STAGE),
        );
    }
    let output = File::create(destination).map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!(
                "could not create local import staging file {:?}: {error}",
                destination
            ),
        )
        .with_stage(STAGE)
    })?;
    let mut writer = BufWriter::new(output);
    let mut hasher = Sha256::new();
    let mut prefix = Vec::with_capacity(PREFIX_BYTES);
    let mut buffer = [0_u8; COPY_BUFFER_BYTES];
    let mut total = 0_u64;
    loop {
        if cancel.is_cancelled() {
            return Err(
                CoreError::new(ErrorCode::Cancelled, "local import was cancelled")
                    .with_stage(STAGE),
            );
        }
        let read = input.read(&mut buffer).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!(
                    "could not read local import source {:?}: {error}",
                    source.path
                ),
            )
            .with_stage(STAGE)
        })?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(read as u64);
        if total > max_bytes {
            return Err(CoreError::validation(
                "local import source exceeds max_bytes while streaming",
            )
            .with_stage(STAGE));
        }
        if prefix.len() < PREFIX_BYTES {
            let take = usize::min(PREFIX_BYTES - prefix.len(), read);
            prefix.extend_from_slice(&buffer[..take]);
        }
        hasher.update(&buffer[..read]);
        writer.write_all(&buffer[..read]).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!(
                    "could not write local import staging file {:?}: {error}",
                    destination
                ),
            )
            .with_stage(STAGE)
        })?;
    }
    writer.flush().map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!(
                "could not flush local import staging file {:?}: {error}",
                destination
            ),
        )
        .with_stage(STAGE)
    })?;
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    Ok((prefix, total, ContentHash::new(hex)?))
}

fn write_image_thumbnail(
    source: &Path,
    destination: &Path,
    cancel: &CancelToken,
) -> CoreResult<()> {
    if cancel.is_cancelled() {
        return Err(
            CoreError::new(ErrorCode::Cancelled, "local import was cancelled").with_stage(STAGE),
        );
    }
    let bytes = fs::read(source).map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!("could not read staged image {:?}: {error}", source),
        )
        .with_stage(STAGE)
    })?;
    let image = Image::from_encoded(Data::new_copy(&bytes)).ok_or_else(|| {
        CoreError::new(
            ErrorCode::InvalidInput,
            "staged image is not a decodable image",
        )
        .with_stage(STAGE)
    })?;
    let width = image.width();
    let height = image.height();
    if width <= 0
        || height <= 0
        || width > MAX_IMAGE_DIMENSION
        || height > MAX_IMAGE_DIMENSION
        || i64::from(width) * i64::from(height) > MAX_IMAGE_PIXELS
    {
        return Err(
            CoreError::validation("image dimensions exceed local import preview limits")
                .with_stage(STAGE),
        );
    }
    let raster = image
        .make_raster_image(
            None::<&mut skia_safe::gpu::DirectContext>,
            skia_safe::image::CachingHint::Disallow,
        )
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::InvalidInput,
                "staged image could not be decoded to raster pixels",
            )
            .with_stage(STAGE)
        })?;
    let (target_width, target_height) = fit_dims(width as u32, height as u32, THUMBNAIL_MAX_EDGE);
    let mut surface = surfaces::raster_n32_premul((
        i32::try_from(target_width).unwrap_or(i32::MAX),
        i32::try_from(target_height).unwrap_or(i32::MAX),
    ))
    .ok_or_else(|| {
        CoreError::new(
            ErrorCode::WorkerFailed,
            "Skia could not allocate the image thumbnail surface",
        )
        .with_stage(STAGE)
    })?;
    let canvas = surface.canvas();
    canvas.clear(SkiaColor::TRANSPARENT);
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    canvas.draw_image_rect(
        &raster,
        None,
        Rect::from_xywh(0.0, 0.0, target_width as f32, target_height as f32),
        &paint,
    );
    let encoded = surface
        .image_snapshot()
        .encode(
            None::<&mut skia_safe::gpu::DirectContext>,
            EncodedImageFormat::PNG,
            100,
        )
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::WorkerFailed,
                "Skia could not encode the thumbnail as PNG",
            )
            .with_stage(STAGE)
        })?;
    fs::write(destination, encoded.as_bytes()).map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!(
                "could not write local import thumbnail {:?}: {error}",
                destination
            ),
        )
        .with_stage(STAGE)
    })
}

fn probe_staged(
    ffprobe: Option<&Path>,
    staged: &Path,
    content_hash: &ContentHash,
    byte_len: u64,
    cancel: &CancelToken,
) -> CoreResult<autov_contracts::capability::MediaProbeResult> {
    let ffprobe = ffprobe.ok_or_else(|| {
        CoreError::new(
            ErrorCode::UnsupportedCapability,
            "ffprobe is not configured for local audio/video validation",
        )
        .with_stage(STAGE)
    })?;
    crate::media::probe::probe(
        ffprobe,
        &FileSource {
            path: staged.to_string_lossy().into_owned(),
            content_hash: content_hash.clone(),
            byte_len,
        },
        cancel,
    )
}

fn write_video_proxy(
    ffmpeg: &Path,
    source: &Path,
    destination: &Path,
    width: u32,
    height: u32,
    has_audio: bool,
    cancel: &CancelToken,
) -> CoreResult<()> {
    let mut args = vec![
        os_arg("-y"),
        os_arg("-hide_banner"),
        os_arg("-loglevel"),
        os_arg("error"),
        os_arg("-i"),
        os_arg(source.as_os_str()),
        os_arg("-vf"),
        os_arg(format!("scale={width}:{height}")),
        os_arg("-c:v"),
        os_arg("libopenh264"),
        os_arg("-b:v"),
        os_arg("1M"),
        os_arg("-pix_fmt"),
        os_arg("yuv420p"),
    ];
    if has_audio {
        args.extend([
            os_arg("-c:a"),
            os_arg("aac"),
            os_arg("-b:a"),
            os_arg("128k"),
        ]);
    }
    args.extend([
        os_arg("-movflags"),
        os_arg("+faststart"),
        os_arg(destination.as_os_str()),
    ]);
    run_ffmpeg(ffmpeg, &args, destination, cancel)
}

fn write_video_thumbnail(
    ffmpeg: &Path,
    source: &Path,
    destination: &Path,
    width: u32,
    height: u32,
    cancel: &CancelToken,
) -> CoreResult<()> {
    let args = vec![
        os_arg("-y"),
        os_arg("-hide_banner"),
        os_arg("-loglevel"),
        os_arg("error"),
        os_arg("-ss"),
        os_arg("0"),
        os_arg("-i"),
        os_arg(source.as_os_str()),
        os_arg("-frames:v"),
        os_arg("1"),
        os_arg("-vf"),
        os_arg(format!("scale={width}:{height}")),
        os_arg(destination.as_os_str()),
    ];
    run_ffmpeg(ffmpeg, &args, destination, cancel)
}

fn run_ffmpeg(
    ffmpeg: &Path,
    args: &[OsString],
    destination: &Path,
    cancel: &CancelToken,
) -> CoreResult<()> {
    let _ = fs::remove_file(destination);
    let output = run_process(&ProcessRequest {
        program: ffmpeg,
        args,
        capture_stdout: false,
        timeout: Some(FFMPEG_TIMEOUT),
        stdout_limit: 0,
        stderr_limit: STDERR_LIMIT,
        cancel: Some(cancel),
        stage: STAGE,
    })?;
    if !output.success {
        let stderr = tail_text(&output.stderr, ERROR_TAIL_CHARS);
        let _ = fs::remove_file(destination);
        return Err(CoreError::new(
            ErrorCode::WorkerFailed,
            format!(
                "FFmpeg could not generate a local import preview (exit code {:?})",
                output.status_code
            ),
        )
        .with_stage(STAGE)
        .with_details(serde_json::json!({
            "exit_code": output.status_code,
            "stderr": stderr,
            "stderr_truncated": output.stderr_truncated,
        }))
        .with_suggestion(
            "verify the source is valid and the configured FFmpeg build supports libopenh264",
        ));
    }
    let metadata = fs::metadata(destination).map_err(|error| {
        CoreError::new(
            ErrorCode::WorkerFailed,
            format!(
                "FFmpeg reported success but produced no preview at {:?}: {error}",
                destination
            ),
        )
        .with_stage(STAGE)
    })?;
    if !metadata.is_file() || metadata.len() == 0 {
        let _ = fs::remove_file(destination);
        return Err(CoreError::new(
            ErrorCode::WorkerFailed,
            "FFmpeg produced an empty local import preview",
        )
        .with_stage(STAGE));
    }
    Ok(())
}

fn derivative_for_file(
    representation_kind: RepresentationKind,
    path: &Path,
    media_type: &str,
) -> CoreResult<ImportDerivative> {
    let (content_hash, byte_len) = hash_file(path)?;
    if byte_len == 0 || byte_len > MAX_DERIVATIVE_BYTES {
        return Err(CoreError::validation(
            "local import preview exceeds the derivative size limit",
        )
        .with_stage(STAGE));
    }
    Ok(ImportDerivative {
        representation_kind,
        output_path: path.to_string_lossy().into_owned(),
        content_hash,
        media_type: media_type.to_owned(),
        byte_len,
    })
}

fn hash_file(path: &Path) -> CoreResult<(ContentHash, u64)> {
    let mut input = File::open(path).map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!("could not open generated preview {:?}: {error}", path),
        )
        .with_stage(STAGE)
    })?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; COPY_BUFFER_BYTES];
    let mut total = 0_u64;
    loop {
        let read = input.read(&mut buffer).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!("could not read generated preview {:?}: {error}", path),
            )
            .with_stage(STAGE)
        })?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(read as u64);
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    Ok((ContentHash::new(hex)?, total))
}

fn validate_subtitle(path: &Path, kind: MediaKind) -> CoreResult<()> {
    let text = fs::read_to_string(path).map_err(|error| {
        CoreError::new(
            ErrorCode::InvalidInput,
            format!("subtitle source is not valid UTF-8 text: {error}"),
        )
        .with_stage(STAGE)
    })?;
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let valid = match kind {
        MediaKind::Vtt => text.starts_with("WEBVTT") && text.contains("-->"),
        MediaKind::Srt => text.contains("-->"),
        _ => false,
    };
    if !valid {
        return Err(
            CoreError::new(ErrorCode::InvalidInput, "subtitle source is malformed")
                .with_stage(STAGE),
        );
    }
    Ok(())
}

fn fit_dims(width: u32, height: u32, max_edge: u32) -> (u32, u32) {
    if width == 0 || height == 0 {
        return (2, 2);
    }
    let scale = (max_edge as f64 / f64::from(width.max(height))).min(1.0);
    let scaled_width = ((f64::from(width) * scale).round() as u32).max(2);
    let scaled_height = ((f64::from(height) * scale).round() as u32).max(2);
    (
        scaled_width - (scaled_width % 2),
        scaled_height - (scaled_height % 2),
    )
}

fn os_arg(value: impl AsRef<std::ffi::OsStr>) -> OsString {
    value.as_ref().to_os_string()
}

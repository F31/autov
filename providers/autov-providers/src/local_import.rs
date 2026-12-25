//! Local-file import provider.
//!
//! The provider streams a selected local file into controlled staging storage,
//! verifies its planned content fingerprint, sniffs the supported Base media
//! subset, validates/decode-checks it with Skia or FFmpeg, and generates the
//! required preview derivatives. It never writes databases or final blobs.

use crate::document_content::{
    detect_document_content_kind, extract_document_content, MAX_DOCUMENT_BYTES,
};
use crate::media::process::{run_process, tail_text, ProcessRequest};
use crate::media::FfmpegMediaProvider;
use crate::source_fetch::content::{self, Detected, MediaKind};
use autov_contracts::capability::{
    FileSource, ImportDerivative, LocalImportRequest, LocalImportResult,
};
use autov_contracts::content::{
    AssetKind, ContentHash, DatasetDiagnostic, DatasetDiagnosticCode, DatasetImportSpec,
    DatasetReport, DatasetSnapshot, DatasetValueKind, ImportFormatReport, RepresentationKind,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::{CancelToken, LocalImportProvider};
use sha2::{Digest, Sha256};
use skia_safe::{surfaces, Color as SkiaColor, Data, EncodedImageFormat, Image, Paint, Rect};
use std::collections::{BTreeMap, BTreeSet};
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
const MAX_DATASET_SOURCE_BYTES: u64 = 64 * 1024 * 1024;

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
        if let Some(spec) = &request.dataset {
            return import_dataset(
                &original_path,
                destination,
                &content_hash,
                byte_len,
                spec,
                cancel,
            );
        }
        if prefix.starts_with(b"%PDF-") || prefix.starts_with(b"PK\x03\x04") {
            if byte_len > MAX_DOCUMENT_BYTES as u64 {
                return Err(CoreError::validation(
                    "document content source exceeds the local import limit",
                )
                .with_stage(STAGE));
            }
            let bytes = fs::read(&original_path).map_err(|error| {
                CoreError::new(
                    ErrorCode::Io,
                    format!(
                        "could not read staged document content {:?}: {error}",
                        original_path
                    ),
                )
                .with_stage(STAGE)
            })?;
            if let Some(kind) = detect_document_content_kind(&bytes) {
                if cancel.is_cancelled() {
                    return Err(CoreError::new(
                        ErrorCode::Cancelled,
                        "document content import was cancelled",
                    )
                    .with_stage(STAGE));
                }
                let document_report = extract_document_content(kind, &bytes)
                    .map_err(|error| error.with_stage(STAGE))?;
                return Ok(LocalImportResult {
                    output_path: original_path.to_string_lossy().into_owned(),
                    content_hash,
                    media_type: kind.media_type().to_owned(),
                    byte_len,
                    format_report: ImportFormatReport {
                        detected_format: kind.format_name().to_owned(),
                        media_type: kind.media_type().to_owned(),
                        supported: true,
                        proxy_generated: false,
                        thumbnail_generated: false,
                        warnings: Vec::new(),
                        document_content_report: Some(document_report),
                    },
                    asset_kind: AssetKind::SourceAsset,
                    dataset_report: None,
                    derivatives: Vec::new(),
                });
            }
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
                document_content_report: None,
            },
            asset_kind: AssetKind::SourceAsset,
            dataset_report: None,
            derivatives,
        })
    }
}

fn import_dataset(
    raw_path: &Path,
    destination: &Path,
    source_hash: &ContentHash,
    source_byte_len: u64,
    spec: &DatasetImportSpec,
    cancel: &CancelToken,
) -> CoreResult<LocalImportResult> {
    if cancel.is_cancelled() {
        return Err(
            CoreError::new(ErrorCode::Cancelled, "dataset import was cancelled").with_stage(STAGE),
        );
    }
    spec.validate()?;
    if source_byte_len > MAX_DATASET_SOURCE_BYTES {
        return Err(
            CoreError::validation("dataset source exceeds the local import data limit")
                .with_stage(STAGE),
        );
    }
    let raw = fs::read(raw_path).map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!("could not read staged dataset source: {error}"),
        )
        .with_stage(STAGE)
    })?;
    if raw.len() as u64 != source_byte_len {
        return Err(
            CoreError::validation("staged dataset source length changed during import")
                .with_stage(STAGE),
        );
    }
    let extension = raw_path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    let trimmed = raw.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&raw);
    let first_non_whitespace = trimmed
        .iter()
        .copied()
        .find(|byte| !byte.is_ascii_whitespace());
    let is_json =
        matches!(first_non_whitespace, Some(b'[' | b'{')) || extension.as_deref() == Some("json");
    let (rows, diagnostics) = if is_json {
        validate_json_dataset(&raw, spec)?
    } else {
        validate_csv_dataset(&raw, spec)?
    };
    if !diagnostics.is_empty() {
        return Err(dataset_failure(diagnostics));
    }
    let row_count = u64::try_from(rows.len())
        .map_err(|_| CoreError::validation("dataset row count exceeds u64").with_stage(STAGE))?;
    let report = DatasetReport {
        source: spec.source.clone(),
        source_hash: source_hash.clone(),
        key: spec.key.clone(),
        row_count,
        columns: spec.columns.clone(),
        diagnostics: Vec::new(),
    };
    let snapshot = DatasetSnapshot {
        schema_version: 1,
        report: report.clone(),
        rows,
    };
    let snapshot_bytes = serde_json::to_vec(&snapshot).map_err(|error| {
        CoreError::new(
            ErrorCode::Internal,
            format!("could not serialize dataset snapshot: {error}"),
        )
        .with_stage(STAGE)
    })?;
    if snapshot_bytes.len() as u64 > MAX_DATASET_SOURCE_BYTES {
        return Err(
            CoreError::validation("dataset snapshot exceeds the local import data limit")
                .with_stage(STAGE),
        );
    }
    let snapshot_path = destination.join("data-snapshot.json");
    fs::write(&snapshot_path, &snapshot_bytes).map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!(
                "could not write dataset snapshot {:?}: {error}",
                snapshot_path
            ),
        )
        .with_stage(STAGE)
    })?;
    let content_hash = ContentHash::from_bytes(&snapshot_bytes);
    Ok(LocalImportResult {
        output_path: snapshot_path.to_string_lossy().into_owned(),
        content_hash,
        media_type: "application/json".to_owned(),
        byte_len: snapshot_bytes.len() as u64,
        format_report: ImportFormatReport {
            detected_format: if is_json { "json" } else { "csv" }.to_owned(),
            media_type: "application/json".to_owned(),
            supported: true,
            proxy_generated: false,
            thumbnail_generated: false,
            warnings: Vec::new(),
            document_content_report: None,
        },
        asset_kind: AssetKind::DatasetAsset,
        dataset_report: Some(report),
        derivatives: Vec::new(),
    })
}

fn validate_csv_dataset(
    raw: &[u8],
    spec: &DatasetImportSpec,
) -> CoreResult<(Vec<serde_json::Value>, Vec<DatasetDiagnostic>)> {
    let text = std::str::from_utf8(raw).map_err(|_| {
        dataset_failure(vec![invalid_format_diagnostic(
            "CSV source must be valid UTF-8",
        )])
    })?;
    let table = parse_csv_table(text)?;
    let header = table
        .header
        .iter()
        .map(|name| name.trim().to_owned())
        .collect::<Vec<_>>();
    let mut diagnostics = Vec::new();
    let mut header_positions = BTreeMap::new();
    for (index, name) in header.iter().enumerate() {
        if name.is_empty() {
            diagnostics.push(invalid_format_diagnostic(
                "CSV header contains an empty column",
            ));
            continue;
        }
        if header_positions.insert(name.clone(), index).is_some() {
            diagnostics.push(DatasetDiagnostic {
                code: DatasetDiagnosticCode::InvalidFormat,
                row: None,
                column: Some(name.clone()),
                message: format!("CSV header contains duplicate column {name:?}"),
            });
        }
    }
    let schema_names = spec
        .columns
        .iter()
        .map(|column| column.name.as_str())
        .collect::<BTreeSet<_>>();
    for name in header_positions.keys() {
        if !schema_names.contains(name.as_str()) {
            diagnostics.push(DatasetDiagnostic {
                code: DatasetDiagnosticCode::ExtraColumn,
                row: None,
                column: Some(name.clone()),
                message: format!("CSV column {name:?} is not declared by the dataset schema"),
            });
        }
    }
    for column in &spec.columns {
        if !header_positions.contains_key(&column.name) {
            diagnostics.push(DatasetDiagnostic {
                code: DatasetDiagnosticCode::MissingColumn,
                row: None,
                column: Some(column.name.clone()),
                message: format!(
                    "CSV column {:?} is required by the dataset schema",
                    column.name
                ),
            });
        }
    }
    if !diagnostics.is_empty() {
        if spec
            .expected_rows
            .is_some_and(|expected| expected != table.rows.len() as u64)
        {
            diagnostics.push(row_count_diagnostic(spec, table.rows.len() as u64));
        }
        return Ok((Vec::new(), diagnostics));
    }
    let mut keys = BTreeSet::new();
    let mut rows = Vec::new();
    for (index, fields) in table.rows.iter().enumerate() {
        let row_number = u64::try_from(index + 1).unwrap_or(u64::MAX);
        if fields.len() != header.len() {
            diagnostics.push(DatasetDiagnostic {
                code: DatasetDiagnosticCode::RowMismatch,
                row: Some(row_number),
                column: None,
                message: format!(
                    "CSV row has {} fields; expected {}",
                    fields.len(),
                    header.len()
                ),
            });
            continue;
        }
        let mut object = serde_json::Map::new();
        let mut key_value = None;
        for column in &spec.columns {
            let position = header_positions[column.name.as_str()];
            let raw_value = fields[position].trim();
            if raw_value.is_empty() {
                if column.name == spec.key {
                    diagnostics.push(missing_key_diagnostic(row_number, &column.name));
                } else if column.required {
                    diagnostics.push(missing_value_diagnostic(row_number, &column.name));
                } else {
                    object.insert(column.name.clone(), serde_json::Value::Null);
                }
                continue;
            }
            match column.kind {
                DatasetValueKind::String => {
                    if column.name == spec.key {
                        key_value = Some(raw_value.to_owned());
                    }
                    object.insert(
                        column.name.clone(),
                        serde_json::Value::String(raw_value.to_owned()),
                    );
                }
                DatasetValueKind::Number => match parse_number(raw_value, column.unit.as_deref()) {
                    Ok(value) => {
                        object.insert(column.name.clone(), value);
                    }
                    Err((code, message)) => diagnostics.push(DatasetDiagnostic {
                        code,
                        row: Some(row_number),
                        column: Some(column.name.clone()),
                        message,
                    }),
                },
                DatasetValueKind::Boolean => match parse_boolean(raw_value) {
                    Some(value) => {
                        object.insert(column.name.clone(), serde_json::Value::Bool(value));
                    }
                    None => diagnostics.push(DatasetDiagnostic {
                        code: DatasetDiagnosticCode::InvalidType,
                        row: Some(row_number),
                        column: Some(column.name.clone()),
                        message: format!("column {:?} expects true or false", column.name),
                    }),
                },
            }
        }
        if let Some(key) = key_value {
            if !keys.insert(key.clone()) {
                diagnostics.push(duplicate_key_diagnostic(row_number, &spec.key, &key));
            }
        }
        rows.push(serde_json::Value::Object(object));
    }
    if spec
        .expected_rows
        .is_some_and(|expected| expected != rows.len() as u64)
    {
        diagnostics.push(row_count_diagnostic(spec, rows.len() as u64));
    }
    Ok((rows, diagnostics))
}

fn validate_json_dataset(
    raw: &[u8],
    spec: &DatasetImportSpec,
) -> CoreResult<(Vec<serde_json::Value>, Vec<DatasetDiagnostic>)> {
    let trimmed = raw.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(raw);
    let document: serde_json::Value = serde_json::from_slice(trimmed).map_err(|error| {
        dataset_failure(vec![invalid_format_diagnostic(format!(
            "JSON source could not be parsed: {error}"
        ))])
    })?;
    let input_rows = match document {
        serde_json::Value::Array(rows) => rows,
        serde_json::Value::Object(mut object) => match object.remove("rows") {
            Some(serde_json::Value::Array(rows)) => rows,
            _ => {
                return Err(dataset_failure(vec![invalid_format_diagnostic(
                    "JSON dataset must be an array of objects or an object with a rows array",
                )]))
            }
        },
        _ => {
            return Err(dataset_failure(vec![invalid_format_diagnostic(
                "JSON dataset must be an array of objects or an object with a rows array",
            )]))
        }
    };
    let schema_names = spec
        .columns
        .iter()
        .map(|column| column.name.as_str())
        .collect::<BTreeSet<_>>();
    let mut diagnostics = Vec::new();
    let mut keys = BTreeSet::new();
    let mut rows = Vec::new();
    for (index, row) in input_rows.iter().enumerate() {
        let row_number = u64::try_from(index + 1).unwrap_or(u64::MAX);
        let Some(source_object) = row.as_object() else {
            diagnostics.push(DatasetDiagnostic {
                code: DatasetDiagnosticCode::InvalidFormat,
                row: Some(row_number),
                column: None,
                message: "JSON dataset row must be an object".to_owned(),
            });
            continue;
        };
        for extra in source_object
            .keys()
            .filter(|name| !schema_names.contains(name.as_str()))
        {
            diagnostics.push(DatasetDiagnostic {
                code: DatasetDiagnosticCode::ExtraColumn,
                row: Some(row_number),
                column: Some(extra.clone()),
                message: format!("JSON field {extra:?} is not declared by the dataset schema"),
            });
        }
        let mut object = serde_json::Map::new();
        let mut key_value = None;
        for column in &spec.columns {
            let value = source_object.get(&column.name);
            match value {
                None | Some(serde_json::Value::Null) => {
                    if column.name == spec.key {
                        diagnostics.push(missing_key_diagnostic(row_number, &column.name));
                    } else if column.required {
                        diagnostics.push(missing_value_diagnostic(row_number, &column.name));
                    } else {
                        object.insert(column.name.clone(), serde_json::Value::Null);
                    }
                }
                Some(serde_json::Value::String(text)) => match column.kind {
                    DatasetValueKind::String => {
                        if column.name == spec.key {
                            key_value = Some(text.clone());
                        }
                        object.insert(column.name.clone(), serde_json::Value::String(text.clone()));
                    }
                    DatasetValueKind::Number => match parse_number(text, column.unit.as_deref()) {
                        Ok(value) => {
                            object.insert(column.name.clone(), value);
                        }
                        Err((code, message)) => diagnostics.push(DatasetDiagnostic {
                            code,
                            row: Some(row_number),
                            column: Some(column.name.clone()),
                            message,
                        }),
                    },
                    DatasetValueKind::Boolean => match parse_boolean(text) {
                        Some(value) => {
                            object.insert(column.name.clone(), serde_json::Value::Bool(value));
                        }
                        None => diagnostics.push(DatasetDiagnostic {
                            code: DatasetDiagnosticCode::InvalidType,
                            row: Some(row_number),
                            column: Some(column.name.clone()),
                            message: format!("column {:?} expects a boolean", column.name),
                        }),
                    },
                },
                Some(serde_json::Value::Number(number)) => match column.kind {
                    DatasetValueKind::Number => {
                        if number.as_f64().is_none_or(|value| !value.is_finite()) {
                            diagnostics.push(DatasetDiagnostic {
                                code: DatasetDiagnosticCode::NonFiniteNumber,
                                row: Some(row_number),
                                column: Some(column.name.clone()),
                                message: format!(
                                    "column {:?} contains a non-finite number",
                                    column.name
                                ),
                            });
                        } else {
                            object.insert(
                                column.name.clone(),
                                serde_json::Value::Number(number.clone()),
                            );
                        }
                    }
                    _ => diagnostics.push(invalid_type_diagnostic(
                        row_number,
                        &column.name,
                        column.kind,
                    )),
                },
                Some(serde_json::Value::Bool(boolean)) => match column.kind {
                    DatasetValueKind::Boolean => {
                        object.insert(column.name.clone(), serde_json::Value::Bool(*boolean));
                    }
                    _ => diagnostics.push(invalid_type_diagnostic(
                        row_number,
                        &column.name,
                        column.kind,
                    )),
                },
                Some(_) => diagnostics.push(invalid_type_diagnostic(
                    row_number,
                    &column.name,
                    column.kind,
                )),
            }
        }
        if let Some(key) = key_value {
            if !keys.insert(key.clone()) {
                diagnostics.push(duplicate_key_diagnostic(row_number, &spec.key, &key));
            }
        }
        rows.push(serde_json::Value::Object(object));
    }
    if spec
        .expected_rows
        .is_some_and(|expected| expected != rows.len() as u64)
    {
        diagnostics.push(row_count_diagnostic(spec, rows.len() as u64));
    }
    Ok((rows, diagnostics))
}

struct CsvTable {
    header: Vec<String>,
    rows: Vec<Vec<String>>,
}

fn parse_csv_table(text: &str) -> CoreResult<CsvTable> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut quote_closed = false;
    let mut field_started = false;
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        if in_quotes {
            if character == '"' {
                if characters.peek() == Some(&'"') {
                    characters.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                    quote_closed = true;
                }
            } else {
                field.push(character);
            }
            continue;
        }
        if quote_closed && !matches!(character, ',' | '\r' | '\n') {
            return Err(dataset_failure(vec![invalid_format_diagnostic(
                "CSV quoted field contains characters after the closing quote",
            )]));
        }
        match character {
            '"' => {
                if !field.is_empty() || field_started {
                    return Err(dataset_failure(vec![invalid_format_diagnostic(
                        "CSV quote appeared inside an unquoted field",
                    )]));
                }
                in_quotes = true;
                field_started = true;
            }
            ',' => {
                record.push(std::mem::take(&mut field));
                field_started = false;
                quote_closed = false;
            }
            '\r' => {
                if characters.peek() == Some(&'\n') {
                    characters.next();
                }
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
                field_started = false;
                quote_closed = false;
            }
            '\n' => {
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
                field_started = false;
                quote_closed = false;
            }
            _ => {
                field.push(character);
                field_started = true;
            }
        }
    }
    if in_quotes {
        return Err(dataset_failure(vec![invalid_format_diagnostic(
            "CSV quoted field is not terminated",
        )]));
    }
    if field_started || !field.is_empty() || !record.is_empty() {
        record.push(field);
        records.push(record);
    }
    let mut records = records.into_iter();
    let header = records.next().ok_or_else(|| {
        dataset_failure(vec![invalid_format_diagnostic(
            "CSV source contains no header row",
        )])
    })?;
    Ok(CsvTable {
        header,
        rows: records.collect(),
    })
}

fn parse_number(
    raw: &str,
    expected_unit: Option<&str>,
) -> Result<serde_json::Value, (DatasetDiagnosticCode, String)> {
    let raw = raw.trim();
    if let Ok(value) = raw.parse::<f64>() {
        if !value.is_finite() {
            return Err((
                DatasetDiagnosticCode::NonFiniteNumber,
                format!("value {raw:?} is not finite"),
            ));
        }
        return serde_json::Number::from_f64(value)
            .map(serde_json::Value::Number)
            .ok_or_else(|| {
                (
                    DatasetDiagnosticCode::NonFiniteNumber,
                    format!("value {raw:?} is not finite"),
                )
            });
    }
    for (index, _) in raw.char_indices().rev() {
        if index == 0 {
            continue;
        }
        let prefix = raw[..index].trim_end();
        let suffix = raw[index..].trim();
        if prefix.is_empty() || suffix.is_empty() {
            continue;
        }
        let Ok(value) = prefix.parse::<f64>() else {
            continue;
        };
        if !value.is_finite() {
            return Err((
                DatasetDiagnosticCode::NonFiniteNumber,
                format!("value {raw:?} is not finite"),
            ));
        }
        match expected_unit {
            None => {
                return Err((
                    DatasetDiagnosticCode::UnitMismatch,
                    format!("value {raw:?} has an undeclared unit {suffix:?}"),
                ))
            }
            Some(unit) if suffix != unit => {
                return Err((
                    DatasetDiagnosticCode::UnitMismatch,
                    format!("value {raw:?} uses unit {suffix:?}; expected {unit:?}"),
                ))
            }
            Some(_) => {}
        }
        return serde_json::Number::from_f64(value)
            .map(serde_json::Value::Number)
            .ok_or_else(|| {
                (
                    DatasetDiagnosticCode::NonFiniteNumber,
                    format!("value {raw:?} is not finite"),
                )
            });
    }
    Err((
        DatasetDiagnosticCode::InvalidType,
        format!("value {raw:?} is not a number"),
    ))
}

fn parse_boolean(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn dataset_failure(diagnostics: Vec<DatasetDiagnostic>) -> CoreError {
    let count = diagnostics.len();
    let mut summary = diagnostics
        .iter()
        .take(8)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    if count > 8 {
        summary.push_str(&format!("; ... {} more", count - 8));
    }
    CoreError::new(
        ErrorCode::ValidationFailed,
        format!("dataset import failed with {count} diagnostic(s): {summary}"),
    )
    .with_stage("local.import.dataset")
    .with_details(serde_json::json!({ "diagnostics": diagnostics }))
}

fn invalid_format_diagnostic(message: impl Into<String>) -> DatasetDiagnostic {
    DatasetDiagnostic {
        code: DatasetDiagnosticCode::InvalidFormat,
        row: None,
        column: None,
        message: message.into(),
    }
}

fn missing_key_diagnostic(row: u64, column: &str) -> DatasetDiagnostic {
    DatasetDiagnostic {
        code: DatasetDiagnosticCode::MissingKey,
        row: Some(row),
        column: Some(column.to_owned()),
        message: format!("row {row} has no stable key in column {column:?}"),
    }
}

fn missing_value_diagnostic(row: u64, column: &str) -> DatasetDiagnostic {
    DatasetDiagnostic {
        code: DatasetDiagnosticCode::MissingValue,
        row: Some(row),
        column: Some(column.to_owned()),
        message: format!("row {row} is missing required column {column:?}"),
    }
}

fn duplicate_key_diagnostic(row: u64, key_column: &str, key: &str) -> DatasetDiagnostic {
    DatasetDiagnostic {
        code: DatasetDiagnosticCode::DuplicateKey,
        row: Some(row),
        column: Some(key_column.to_owned()),
        message: format!("row {row} repeats stable key {key:?} in column {key_column:?}"),
    }
}

fn row_count_diagnostic(spec: &DatasetImportSpec, actual: u64) -> DatasetDiagnostic {
    DatasetDiagnostic {
        code: DatasetDiagnosticCode::RowCountMismatch,
        row: None,
        column: None,
        message: format!(
            "dataset has {actual} row(s); expected {}",
            spec.expected_rows.unwrap_or_default()
        ),
    }
}

fn invalid_type_diagnostic(
    row: u64,
    column: &str,
    expected: DatasetValueKind,
) -> DatasetDiagnostic {
    let kind = match expected {
        DatasetValueKind::String => "string",
        DatasetValueKind::Number => "number",
        DatasetValueKind::Boolean => "boolean",
    };
    DatasetDiagnostic {
        code: DatasetDiagnosticCode::InvalidType,
        row: Some(row),
        column: Some(column.to_owned()),
        message: format!("row {row} column {column:?} expects a {kind}"),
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

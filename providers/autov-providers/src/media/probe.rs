//! FFprobe-backed media probing with input hash/length verification and safe
//! JSON parsing of external tool output.

use super::os_arg;
use super::process::{run_process, tail_text, ProcessRequest};
use autov_contracts::capability::{FileSource, MediaProbeResult};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::CancelToken;
use autov_contracts::time::Fps;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

const PROBE_STAGE: &str = "media.probe";
const PROBE_TIMEOUT: Duration = Duration::from_secs(120);
const PROBE_STDOUT_LIMIT: usize = 8 * 1024 * 1024;
const PROBE_STDERR_LIMIT: usize = 256 * 1024;
const PROBE_ERROR_TAIL_CHARS: usize = 4096;
const HASH_CHUNK_BYTES: usize = 64 * 1024;

#[derive(Debug, Deserialize)]
struct ProbeDocument {
    #[serde(default)]
    format: Option<FormatInfo>,
    #[serde(default)]
    streams: Vec<StreamInfo>,
}

#[derive(Debug, Deserialize)]
struct FormatInfo {
    #[serde(default)]
    duration: Option<String>,
}

#[derive(Debug, Deserialize)]
struct StreamInfo {
    #[serde(default)]
    codec_type: Option<String>,
    #[serde(default)]
    codec_name: Option<String>,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
    #[serde(default)]
    r_frame_rate: Option<String>,
    #[serde(default)]
    avg_frame_rate: Option<String>,
    #[serde(default)]
    sample_rate: Option<String>,
    #[serde(default)]
    duration: Option<String>,
    #[serde(default)]
    time_base: Option<String>,
    #[serde(default)]
    disposition: Option<Disposition>,
}

#[derive(Debug, Default, Deserialize)]
struct Disposition {
    #[serde(default)]
    attached_pic: u32,
}

pub(crate) fn probe(
    ffprobe: &Path,
    source: &FileSource,
    cancel: &CancelToken,
) -> CoreResult<MediaProbeResult> {
    let path = validate_file_source(source)?;
    let absolute = fs::canonicalize(&path).map_err(|error| {
        CoreError::new(
            ErrorCode::MissingInput,
            format!(
                "source file {:?} could not be resolved: {error}",
                source.path
            ),
        )
        .with_stage(PROBE_STAGE)
    })?;
    let keyframe_path = absolute.clone();
    let args = vec![
        os_arg("-v"),
        os_arg("error"),
        os_arg("-print_format"),
        os_arg("json"),
        os_arg("-show_format"),
        os_arg("-show_streams"),
        absolute.into_os_string(),
    ];
    let output = run_process(&ProcessRequest {
        program: ffprobe,
        args: &args,
        capture_stdout: true,
        timeout: Some(PROBE_TIMEOUT),
        stdout_limit: PROBE_STDOUT_LIMIT,
        stderr_limit: PROBE_STDERR_LIMIT,
        cancel: Some(cancel),
        stage: PROBE_STAGE,
    })?;
    if !output.success {
        let stderr = tail_text(&output.stderr, PROBE_ERROR_TAIL_CHARS);
        return Err(CoreError::new(
            ErrorCode::InvalidInput,
            format!(
                "ffprobe could not parse source {:?} as supported media (exit code {:?})",
                source.path, output.status_code
            ),
        )
        .with_stage(PROBE_STAGE)
        .with_details(serde_json::json!({
            "exit_code": output.status_code,
            "stderr": stderr,
            "stderr_truncated": output.stderr_truncated,
        }))
        .with_suggestion(
            "verify the file is complete and uses a container/codec supported by the configured FFmpeg build",
        ));
    }
    if output.stdout_truncated {
        return Err(CoreError::new(
            ErrorCode::WorkerFailed,
            "ffprobe output exceeded the configured size limit",
        )
        .with_stage(PROBE_STAGE));
    }
    let mut result = parse_probe_document(&output.stdout)?;
    if result.has_video {
        let (keyframes, pts, truncated) = probe_video_frame_pts(ffprobe, &keyframe_path, cancel)?;
        result.video_keyframe_pts = keyframes;
        result.video_pts = pts;
        result.video_keyframe_pts_truncated = truncated;
        result.video_pts_truncated = truncated;
    }
    Ok(result)
}

fn probe_video_frame_pts(
    ffprobe: &Path,
    path: &Path,
    cancel: &CancelToken,
) -> CoreResult<(Vec<i64>, Vec<i64>, bool)> {
    let args = vec![
        os_arg("-v"),
        os_arg("error"),
        os_arg("-select_streams"),
        os_arg("v:0"),
        os_arg("-show_entries"),
        os_arg("frame=key_frame,pts"),
        os_arg("-of"),
        os_arg("csv=p=0"),
        os_arg(path.as_os_str()),
    ];
    let output = run_process(&ProcessRequest {
        program: ffprobe,
        args: &args,
        capture_stdout: true,
        timeout: Some(PROBE_TIMEOUT),
        stdout_limit: 1024 * 1024,
        stderr_limit: PROBE_STDERR_LIMIT,
        cancel: Some(cancel),
        stage: PROBE_STAGE,
    })?;
    if !output.success {
        return Err(CoreError::new(
            ErrorCode::WorkerFailed,
            "ffprobe could not list keyframe timestamps",
        )
        .with_stage(PROBE_STAGE)
        .with_details(serde_json::json!({
            "exit_code": output.status_code,
            "stderr": tail_text(&output.stderr, PROBE_ERROR_TAIL_CHARS),
        })));
    }
    const MAX_KEYFRAME_PTS: usize = 4096;
    let mut keyframes = Vec::new();
    let mut pts = Vec::new();
    let mut truncated = false;
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if pts.len() >= MAX_KEYFRAME_PTS {
            truncated = true;
            break;
        }
        let Some(pts_text) = line.split(',').nth(1) else {
            if output.stdout_truncated {
                truncated = true;
                break;
            }
            return Err(CoreError::new(
                ErrorCode::WorkerFailed,
                format!("ffprobe returned malformed video frame entry {line:?}"),
            )
            .with_stage(PROBE_STAGE));
        };
        let key_frame = line.split(',').next().unwrap_or("");
        let pts_value = match pts_text.parse::<i64>() {
            Ok(value) => value,
            Err(_) if output.stdout_truncated => {
                truncated = true;
                break;
            }
            Err(_) => {
                return Err(CoreError::new(
                    ErrorCode::WorkerFailed,
                    format!("ffprobe returned invalid video frame pts {line:?}"),
                )
                .with_stage(PROBE_STAGE))
            }
        };
        if key_frame.trim() == "1" {
            keyframes.push(pts_value);
        }
        pts.push(pts_value);
    }
    if output.stdout_truncated {
        truncated = true;
    }
    Ok((keyframes, pts, truncated))
}

fn validate_file_source(source: &FileSource) -> CoreResult<PathBuf> {
    if source.path.trim().is_empty() {
        return Err(
            CoreError::invalid_input("source path must not be empty").with_stage(PROBE_STAGE)
        );
    }
    let path = PathBuf::from(&source.path);
    let metadata = fs::metadata(&path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            CoreError::new(
                ErrorCode::MissingInput,
                format!("source file {:?} does not exist: {error}", source.path),
            )
            .with_stage(PROBE_STAGE)
        } else {
            CoreError::new(
                ErrorCode::Io,
                format!("could not inspect source file {:?}: {error}", source.path),
            )
            .with_stage(PROBE_STAGE)
        }
    })?;
    if !metadata.is_file() {
        return Err(CoreError::new(
            ErrorCode::MissingInput,
            format!("source path {:?} is not a regular file", source.path),
        )
        .with_stage(PROBE_STAGE));
    }
    if metadata.len() != source.byte_len {
        return Err(CoreError::new(
            ErrorCode::BlobCorrupt,
            format!(
                "source file {:?} has {} bytes but the request declared {}",
                source.path,
                metadata.len(),
                source.byte_len
            ),
        )
        .with_stage(PROBE_STAGE)
        .with_details(serde_json::json!({
            "actual_byte_len": metadata.len(),
            "declared_byte_len": source.byte_len,
        })));
    }
    let file = File::open(&path).map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!("could not open source file {:?}: {error}", source.path),
        )
        .with_stage(PROBE_STAGE)
    })?;
    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; HASH_CHUNK_BYTES];
    let mut total = 0_u64;
    loop {
        let read = reader.read(&mut buffer).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!("could not read source file {:?}: {error}", source.path),
            )
            .with_stage(PROBE_STAGE)
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        total = total.checked_add(read as u64).ok_or_else(|| {
            CoreError::new(ErrorCode::Io, "source byte length overflowed").with_stage(PROBE_STAGE)
        })?;
    }
    if total != source.byte_len {
        return Err(CoreError::new(
            ErrorCode::BlobCorrupt,
            format!(
                "source file {:?} changed while it was being hashed",
                source.path
            ),
        )
        .with_stage(PROBE_STAGE)
        .with_details(serde_json::json!({
            "actual_byte_len": total,
            "declared_byte_len": source.byte_len,
        })));
    }
    let actual_sha256 = hex_encode(&hasher.finalize());
    if actual_sha256 != source.content_hash.as_str() {
        return Err(CoreError::new(
            ErrorCode::BlobCorrupt,
            format!(
                "source file {:?} does not match its declared content hash",
                source.path
            ),
        )
        .with_stage(PROBE_STAGE)
        .with_details(serde_json::json!({
            "expected_sha256": source.content_hash.as_str(),
            "actual_sha256": actual_sha256,
        }))
        .with_suggestion("re-read the asset from a verified blob"));
    }
    Ok(path)
}

fn parse_probe_document(bytes: &[u8]) -> CoreResult<MediaProbeResult> {
    let document: ProbeDocument = serde_json::from_slice(bytes).map_err(|error| {
        CoreError::new(
            ErrorCode::InvalidInput,
            format!("ffprobe returned malformed media metadata JSON: {error}"),
        )
        .with_stage(PROBE_STAGE)
        .with_suggestion("verify the source is not corrupt and the FFmpeg build is compatible")
    })?;

    let video_stream = document.streams.iter().find(|stream| {
        stream.codec_type.as_deref() == Some("video")
            && stream
                .disposition
                .as_ref()
                .map(|disposition| disposition.attached_pic == 0)
                .unwrap_or(true)
    });
    let audio_stream = document
        .streams
        .iter()
        .find(|stream| stream.codec_type.as_deref() == Some("audio"));
    if video_stream.is_none() && audio_stream.is_none() {
        return Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "source contains no audio or video stream that the configured FFmpeg build can read",
        )
        .with_stage(PROBE_STAGE)
        .with_suggestion("convert the source into a supported container and codec first"));
    }

    let format_duration = document
        .format
        .as_ref()
        .and_then(|format| format.duration.as_deref())
        .and_then(parse_seconds_to_millis);
    let stream_duration = document
        .streams
        .iter()
        .filter_map(|stream| stream.duration.as_deref())
        .filter_map(parse_seconds_to_millis)
        .max();
    let duration_ms = format_duration.or(stream_duration).ok_or_else(|| {
        CoreError::new(
            ErrorCode::UnsupportedOperation,
            "ffprobe did not report a finite duration for the source",
        )
        .with_stage(PROBE_STAGE)
        .with_suggestion(
            "use a fully written local media file; live or truncated sources may not have a duration",
        )
    })?;

    Ok(MediaProbeResult {
        has_video: video_stream.is_some(),
        has_audio: audio_stream.is_some(),
        duration_ms,
        width: video_stream.and_then(|stream| stream.width.filter(|value| *value > 0)),
        height: video_stream.and_then(|stream| stream.height.filter(|value| *value > 0)),
        frame_rate: video_stream.and_then(|stream| {
            parse_frame_rate(stream.avg_frame_rate.as_deref())
                .or_else(|| parse_frame_rate(stream.r_frame_rate.as_deref()))
        }),
        video_codec: video_stream.and_then(|stream| {
            stream
                .codec_name
                .clone()
                .filter(|name| !name.trim().is_empty())
        }),
        audio_codec: audio_stream.and_then(|stream| {
            stream
                .codec_name
                .clone()
                .filter(|name| !name.trim().is_empty())
        }),
        sample_rate: audio_stream.and_then(|stream| {
            stream
                .sample_rate
                .as_deref()
                .and_then(|rate| rate.trim().parse::<u32>().ok())
                .filter(|rate| *rate > 0)
        }),
        avg_frame_rate: video_stream
            .and_then(|stream| parse_frame_rate(stream.avg_frame_rate.as_deref())),
        video_time_base: video_stream
            .and_then(|stream| parse_frame_rate(stream.time_base.as_deref())),
        audio_time_base: audio_stream
            .and_then(|stream| parse_frame_rate(stream.time_base.as_deref())),
        video_keyframe_pts: Vec::new(),
        video_keyframe_pts_truncated: false,
        video_pts: Vec::new(),
        video_pts_truncated: false,
        nominal_frame_rate: video_stream
            .and_then(|stream| parse_frame_rate(stream.r_frame_rate.as_deref())),
        frame_rate_is_variable: video_stream.is_some_and(|stream| {
            let avg = parse_frame_rate(stream.avg_frame_rate.as_deref());
            let nominal = parse_frame_rate(stream.r_frame_rate.as_deref());
            avg.is_some() && nominal.is_some() && avg != nominal
        }),
    })
}

/// Parses an ffprobe decimal-seconds string into rounded milliseconds using
/// integer arithmetic only. `N/A`, negative values and malformed strings are
/// rejected instead of guessed.
fn parse_seconds_to_millis(value: &str) -> Option<u64> {
    let value = value.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("N/A") {
        return None;
    }
    let (integer_part, fraction_part) = match value.split_once('.') {
        Some((integer_part, fraction_part)) => (integer_part, fraction_part),
        None => (value, ""),
    };
    if integer_part.is_empty()
        || !integer_part.bytes().all(|byte| byte.is_ascii_digit())
        || !fraction_part.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let seconds = integer_part.parse::<u64>().ok()?;
    let mut fraction_digits = [0_u8; 3];
    for (index, byte) in fraction_part.bytes().take(3).enumerate() {
        fraction_digits[index] = byte.saturating_sub(b'0');
    }
    let mut millis = fraction_digits.iter().fold(0_u64, |accumulator, digit| {
        accumulator * 10 + u64::from(*digit)
    });
    if fraction_part
        .as_bytes()
        .get(3)
        .is_some_and(|digit| *digit >= b'5')
    {
        millis = millis.checked_add(1)?;
    }
    seconds.checked_mul(1_000)?.checked_add(millis)
}

fn parse_frame_rate(value: Option<&str>) -> Option<Fps> {
    let value = value?.trim();
    let (numerator, denominator) = value.split_once('/')?;
    let numerator = numerator.parse::<u64>().ok()?;
    let denominator = denominator.parse::<u64>().ok()?;
    if numerator == 0 || denominator == 0 {
        return None;
    }
    let divisor = gcd(numerator, denominator);
    Fps::new(numerator / divisor, denominator / divisor).ok()
}

fn gcd(mut left: u64, mut right: u64) -> u64 {
    while right != 0 {
        let remainder = left % right;
        left = right;
        right = remainder;
    }
    left
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_decimal_seconds_exactly_with_rounding() {
        assert_eq!(parse_seconds_to_millis("0.000000"), Some(0));
        assert_eq!(parse_seconds_to_millis("0.5"), Some(500));
        assert_eq!(parse_seconds_to_millis("12.345"), Some(12_345));
        assert_eq!(parse_seconds_to_millis("0.1995"), Some(200));
        assert_eq!(parse_seconds_to_millis("0.1994"), Some(199));
        assert_eq!(parse_seconds_to_millis("2"), Some(2_000));
        assert_eq!(parse_seconds_to_millis("N/A"), None);
        assert_eq!(parse_seconds_to_millis("-1.0"), None);
        assert_eq!(parse_seconds_to_millis("1e3"), None);
        assert_eq!(parse_seconds_to_millis(""), None);
    }

    #[test]
    fn parses_rational_frame_rates_and_rejects_invalid_ones() {
        assert_eq!(parse_frame_rate(Some("30/1")), Fps::new(30, 1).ok());
        assert_eq!(parse_frame_rate(Some("60/2")), Fps::new(30, 1).ok());
        assert_eq!(
            parse_frame_rate(Some("30000/1001")),
            Fps::new(30000, 1001).ok()
        );
        assert_eq!(parse_frame_rate(Some("0/0")), None);
        assert_eq!(parse_frame_rate(Some("not-a-rate")), None);
        assert_eq!(parse_frame_rate(None), None);
    }

    #[test]
    fn parses_stream_metadata_and_ignores_attached_cover_art() {
        let json = br#"{
            "format": { "duration": "2.000000" },
            "streams": [
                { "codec_type": "video", "codec_name": "mjpeg", "width": 100, "height": 100,
                  "disposition": { "attached_pic": 1 } },
                { "codec_type": "audio", "codec_name": "aac", "sample_rate": "48000" }
            ]
        }"#;
        let result = parse_probe_document(json).expect("probe document parses");
        assert!(!result.has_video);
        assert!(result.has_audio);
        assert_eq!(result.duration_ms, 2_000);
        assert_eq!(result.audio_codec.as_deref(), Some("aac"));
        assert_eq!(result.sample_rate, Some(48_000));
        assert_eq!(result.video_codec, None);
    }

    #[test]
    fn rejects_documents_without_usable_streams_or_duration() {
        let no_streams = br#"{ "format": { "duration": "1.0" }, "streams": [] }"#;
        assert_eq!(
            parse_probe_document(no_streams)
                .expect_err("no streams must fail")
                .code,
            ErrorCode::UnsupportedOperation
        );
        let no_duration = br#"{ "format": {}, "streams": [
            { "codec_type": "video", "codec_name": "h264", "width": 64, "height": 64 }
        ] }"#;
        assert_eq!(
            parse_probe_document(no_duration)
                .expect_err("missing duration must fail")
                .code,
            ErrorCode::UnsupportedOperation
        );
    }
}

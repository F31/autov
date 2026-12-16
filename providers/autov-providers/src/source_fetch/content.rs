//! Declared content-type allowlist and byte-signature sniffing.
//!
//! This slice verifies the declared type against the first bytes and rejects
//! HTML pages, HLS playlists, archives and unknown binaries. It does not
//! decode media; full format probing remains part of B02/G02.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Png,
    Jpeg,
    Mp4,
    Wav,
    Mp3,
    Vtt,
    Srt,
}

impl MediaKind {
    pub(crate) const fn media_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Mp4 => "video/mp4",
            Self::Wav => "audio/wav",
            Self::Mp3 => "audio/mpeg",
            Self::Vtt => "text/vtt",
            Self::Srt => "application/x-subrip",
        }
    }

    pub(crate) const fn format_name(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpeg",
            Self::Mp4 => "mp4",
            Self::Wav => "wav",
            Self::Mp3 => "mp3",
            Self::Vtt => "vtt",
            Self::Srt => "srt",
        }
    }

    fn accepts_declared(self, declared: &str) -> bool {
        match self {
            Self::Png => matches!(declared, "image/png"),
            Self::Jpeg => matches!(declared, "image/jpeg"),
            Self::Mp4 => matches!(declared, "video/mp4"),
            Self::Wav => matches!(declared, "audio/wav" | "audio/x-wav" | "audio/wave"),
            Self::Mp3 => matches!(declared, "audio/mpeg" | "audio/mp3"),
            Self::Vtt => matches!(declared, "text/vtt"),
            Self::Srt => matches!(declared, "application/x-subrip" | "text/plain"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detected {
    Media(MediaKind),
    Html,
    Hls,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentRejection {
    MissingContentType,
    UnsupportedContentType,
    UnsupportedSource,
    ContentTypeMismatch,
}

impl ContentRejection {
    pub fn message(self) -> &'static str {
        match self {
            Self::MissingContentType => "response has no Content-Type",
            Self::UnsupportedContentType => "content type is not in the supported direct-file set",
            Self::UnsupportedSource => {
                "target is a web page, HTML login page or HLS playlist, not a direct file"
            }
            Self::ContentTypeMismatch => "declared Content-Type does not match the response bytes",
        }
    }
}

/// Inspect at most the first bytes of a body.
pub fn sniff(prefix: &[u8]) -> Detected {
    if prefix.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Detected::Media(MediaKind::Png);
    }
    if prefix.starts_with(&[0xff, 0xd8, 0xff]) {
        return Detected::Media(MediaKind::Jpeg);
    }
    if prefix.len() >= 12 && &prefix[4..8] == b"ftyp" {
        return Detected::Media(MediaKind::Mp4);
    }
    if prefix.len() >= 12 && &prefix[..4] == b"RIFF" && &prefix[8..12] == b"WAVE" {
        return Detected::Media(MediaKind::Wav);
    }
    if prefix.starts_with(b"ID3")
        || (prefix.len() >= 2 && prefix[0] == 0xff && (prefix[1] & 0xe0) == 0xe0)
    {
        return Detected::Media(MediaKind::Mp3);
    }

    let trimmed = trim_ascii_prefix(prefix, 256);
    if starts_with_ignore_ascii_case(trimmed, b"#EXTM3U") {
        return Detected::Hls;
    }
    if starts_with_ignore_ascii_case(trimmed, b"<!doctype html")
        || starts_with_ignore_ascii_case(trimmed, b"<html")
    {
        return Detected::Html;
    }
    if starts_with_ignore_ascii_case(trimmed, b"WEBVTT") {
        return Detected::Media(MediaKind::Vtt);
    }
    if looks_like_srt(trimmed) {
        return Detected::Media(MediaKind::Srt);
    }
    Detected::Unknown
}

/// Validate the declared `Content-Type` against the sniffed bytes.
pub fn validate_declared(
    declared_content_type: Option<&str>,
    detected: Detected,
) -> Result<MediaKind, ContentRejection> {
    let declared = match declared_content_type {
        Some(value) => normalize_media_type(value),
        None => return Err(ContentRejection::MissingContentType),
    };
    if declared.is_empty() {
        return Err(ContentRejection::MissingContentType);
    }
    match detected {
        Detected::Html | Detected::Hls => Err(ContentRejection::UnsupportedSource),
        Detected::Unknown => Err(ContentRejection::UnsupportedContentType),
        Detected::Media(kind) => {
            if is_web_or_hls_type(&declared) {
                return Err(ContentRejection::UnsupportedSource);
            }
            if declared == "application/octet-stream" || kind.accepts_declared(&declared) {
                return Ok(kind);
            }
            if is_supported_media_type(&declared) {
                Err(ContentRejection::ContentTypeMismatch)
            } else {
                Err(ContentRejection::UnsupportedContentType)
            }
        }
    }
}

pub fn normalize_media_type(value: &str) -> String {
    value
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

fn is_web_or_hls_type(declared: &str) -> bool {
    matches!(
        declared,
        "text/html"
            | "application/xhtml+xml"
            | "application/vnd.apple.mpegurl"
            | "application/x-mpegurl"
            | "audio/mpegurl"
            | "audio/x-mpegurl"
    )
}

fn is_supported_media_type(declared: &str) -> bool {
    matches!(
        declared,
        "image/png"
            | "image/jpeg"
            | "video/mp4"
            | "audio/wav"
            | "audio/x-wav"
            | "audio/wave"
            | "audio/mpeg"
            | "audio/mp3"
            | "text/vtt"
            | "application/x-subrip"
            | "text/plain"
    )
}

fn trim_ascii_prefix(input: &[u8], limit: usize) -> &[u8] {
    let limited = &input[..usize::min(input.len(), limit)];
    let mut start = 0;
    let mut end = limited.len();
    while start < end && limited[start].is_ascii_whitespace() {
        start += 1;
    }
    while end > start && limited[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    &limited[start..end]
}

fn starts_with_ignore_ascii_case(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.len() >= needle.len() && haystack[..needle.len()].eq_ignore_ascii_case(needle)
}

fn looks_like_srt(trimmed: &[u8]) -> bool {
    let prefix = &trimmed[..usize::min(trimmed.len(), 256)];
    let Some(newline) = prefix.iter().position(|byte| *byte == b'\n') else {
        return false;
    };
    let first_line = prefix[..newline].trim_ascii();
    if first_line.is_empty() || !first_line.iter().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    prefix[newline..].windows(3).any(|window| window == b"-->")
}

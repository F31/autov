//! Read-only content-addressed media protocol for the workbench webview.
//!
//! The ONLY readable files are regular files directly named by a 64-character
//! lowercase content hash inside `<workspace>/.autov/blobs`. Path
//! canonicalisation and the canonical-root prefix check happen before any
//! bytes are read. Media type is derived from file magic (never from a URL or
//! caller header) and limited to raster images and video containers; SVG and
//! active content are rejected. No filesystem path, write or network operation
//! is exposed by this protocol.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

pub const MAX_IMAGE_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_VIDEO_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_RANGE_CHUNK_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image(&'static str),
    Video(&'static str),
}

impl MediaKind {
    pub fn mime(self) -> &'static str {
        match self {
            Self::Image(mime) | Self::Video(mime) => mime,
        }
    }

    pub fn max_bytes(self) -> u64 {
        match self {
            Self::Image(_) => MAX_IMAGE_BYTES,
            Self::Video(_) => MAX_VIDEO_BYTES,
        }
    }
}

#[derive(Debug)]
pub struct MediaReply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl MediaReply {
    fn empty(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    fn with(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_owned(), value.into()));
        self
    }

    #[cfg(test)]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

fn is_content_hash(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Magic-number sniffing keeps content type independent of caller input.
pub fn sniff_media_kind(bytes: &[u8]) -> Option<MediaKind> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some(MediaKind::Image("image/png"));
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(MediaKind::Image("image/jpeg"));
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(MediaKind::Image("image/gif"));
    }
    if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return Some(MediaKind::Image("image/webp"));
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        return Some(MediaKind::Video("video/mp4"));
    }
    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some(MediaKind::Video("video/webm"));
    }
    None
}

fn parse_range(value: &str, len: u64) -> Result<(u64, u64), ()> {
    let spec = value.strip_prefix("bytes=").ok_or(())?;
    if spec.contains(',') {
        return Err(());
    }
    let (start, end) = spec.split_once('-').ok_or(())?;
    if start.is_empty() {
        return Err(());
    }
    let start: u64 = start.parse().map_err(|_| ())?;
    if start >= len {
        return Err(());
    }
    let requested_end = if end.is_empty() {
        len - 1
    } else {
        end.parse::<u64>().map_err(|_| ())?
    };
    if requested_end < start {
        return Err(());
    }
    let capped_end = requested_end
        .min(len - 1)
        .min(start.saturating_add(MAX_RANGE_CHUNK_BYTES - 1));
    Ok((start, capped_end))
}

fn resolve_media_file(workspace: &Path, hash: &str) -> Result<PathBuf, u16> {
    let blobs = workspace.join(".autov").join("blobs");
    let root = fs::canonicalize(&blobs).map_err(|_| 404u16)?;
    let candidate = fs::canonicalize(root.join(hash)).map_err(|_| 404u16)?;
    if !candidate.starts_with(&root) {
        return Err(403);
    }
    let metadata = fs::metadata(&candidate).map_err(|_| 404u16)?;
    if !metadata.is_file() {
        return Err(404);
    }
    Ok(candidate)
}

pub fn handle_media_request(
    workspace: &Path,
    method: &str,
    uri_path: &str,
    range: Option<&str>,
) -> MediaReply {
    if method != "GET" && method != "HEAD" {
        return MediaReply::empty(405).with("Allow", "GET, HEAD");
    }
    let Some(hash) = uri_path.strip_prefix('/') else {
        return MediaReply::empty(404);
    };
    if !is_content_hash(hash) {
        return MediaReply::empty(404);
    }
    let path = match resolve_media_file(workspace, hash) {
        Ok(path) => path,
        Err(status) => return MediaReply::empty(status),
    };
    let mut file = match File::open(&path) {
        Ok(file) => file,
        Err(_) => return MediaReply::empty(404),
    };
    let len = match file.metadata() {
        Ok(metadata) => metadata.len(),
        Err(_) => return MediaReply::empty(404),
    };
    let mut magic = [0u8; 16];
    let magic_len = match file.read(&mut magic) {
        Ok(read) => read,
        Err(_) => return MediaReply::empty(404),
    };
    let Some(kind) = sniff_media_kind(&magic[..magic_len]) else {
        return MediaReply::empty(415);
    };
    if len > kind.max_bytes() {
        return MediaReply::empty(413);
    }

    let (status, start, end) = if let Some(value) = range {
        match parse_range(value, len) {
            Ok((start, end)) => (206, start, end),
            Err(()) => {
                return MediaReply::empty(416)
                    .with("Content-Range", format!("bytes */{len}"));
            }
        }
    } else if matches!(kind, MediaKind::Video(_)) && len > MAX_RANGE_CHUNK_BYTES {
        (206, 0, MAX_RANGE_CHUNK_BYTES - 1)
    } else {
        (200, 0, len.saturating_sub(1))
    };
    let byte_len = if len == 0 { 0 } else { end - start + 1 };
    let mut body = vec![0u8; byte_len as usize];
    if method == "GET" && byte_len > 0 {
        if file.seek(SeekFrom::Start(start)).is_err() || file.read_exact(&mut body).is_err() {
            return MediaReply::empty(500);
        }
    } else {
        body.clear();
    }

    // Image blobs can be removed by content GC while a webview still holds a
    // decoded preview. Do not let HTTP cache mask a missing image: a fresh
    // render must surface 404 and let the preview controller re-request it.
    let cache_control = match kind {
        MediaKind::Image(_) => "private, no-store",
        MediaKind::Video(_) => "private, max-age=3600",
    };
    let mut reply = MediaReply {
        status,
        headers: Vec::new(),
        body,
    }
    .with("Content-Type", kind.mime())
    .with("Content-Length", byte_len.to_string())
    .with("Accept-Ranges", "bytes")
    .with("Cache-Control", cache_control)
    .with("X-Content-Type-Options", "nosniff");
    if status == 206 {
        reply = reply.with("Content-Range", format!("bytes {start}-{end}/{len}"));
    }
    reply
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn workspace_fixture(bytes: &[u8]) -> (PathBuf, String) {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let workspace = std::env::temp_dir().join(format!("autov-media-test-{nonce}"));
        let blobs = workspace.join(".autov").join("blobs");
        fs::create_dir_all(&blobs).expect("create test blob dir");
        let hash = "a".repeat(64);
        fs::write(blobs.join(&hash), bytes).expect("write test blob");
        (workspace, hash)
    }

    #[test]
    fn serves_sniffed_image_and_rejects_traversal_or_active_content() {
        let png = b"\x89PNG\r\n\x1a\nrest-of-image";
        let (workspace, hash) = workspace_fixture(png);
        let uri = format!("/{hash}");
        let reply = handle_media_request(&workspace, "GET", &uri, None);
        assert_eq!(reply.status, 200);
        assert_eq!(reply.header("Content-Type"), Some("image/png"));
        assert_eq!(reply.header("X-Content-Type-Options"), Some("nosniff"));
        assert_eq!(reply.body, png);
        assert_eq!(handle_media_request(&workspace, "GET", "/../autov.db", None).status, 404);
        assert_eq!(handle_media_request(&workspace, "GET", &format!("/{hash}?x=1"), None).status, 404);
        assert_eq!(handle_media_request(&workspace, "POST", &uri, None).status, 405);
        let reply = handle_media_request(&workspace, "HEAD", &uri, None);
        assert_eq!(reply.status, 200);
        assert!(reply.body.is_empty());
        let expected_length = png.len().to_string();
        assert_eq!(reply.header("Content-Length"), Some(expected_length.as_str()));
        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn rejects_svg_and_supports_bounded_video_ranges() {
        let (workspace, hash) = workspace_fixture(b"<svg xmlns='http://www.w3.org/2000/svg'/>");
        assert_eq!(handle_media_request(&workspace, "GET", &format!("/{hash}"), None).status, 415);
        let mut mp4 = vec![0u8; 20];
        mp4[4..8].copy_from_slice(b"ftyp");
        fs::write(workspace.join(".autov").join("blobs").join(&hash), &mp4).expect("write mp4");
        let uri = format!("/{hash}");
        let reply = handle_media_request(&workspace, "GET", &uri, Some("bytes=2-9"));
        assert_eq!(reply.status, 206);
        assert_eq!(reply.header("Content-Type"), Some("video/mp4"));
        assert_eq!(reply.header("Content-Range"), Some("bytes 2-9/20"));
        assert_eq!(reply.header("Content-Length"), Some("8"));
        assert_eq!(reply.body, &mp4[2..10]);
        assert_eq!(handle_media_request(&workspace, "GET", &uri, Some("bytes=25-")).status, 416);
        let _ = fs::remove_dir_all(workspace);
    }
}

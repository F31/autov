//! Frame-sequence naming validation and exact input-set verification for the
//! media compose provider.

use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const COMPOSE_STAGE: &str = "media.compose";
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
const DETAIL_NAME_LIMIT: usize = 10;

/// Parsed printf-style frame pattern such as `frame_%06d.png`.
pub(crate) struct FramePattern {
    source: String,
    prefix: String,
    suffix: String,
    width: usize,
}

impl FramePattern {
    pub(crate) fn parse(pattern: &str) -> CoreResult<Self> {
        if pattern.is_empty() {
            return Err(validation("frame_pattern must not be empty"));
        }
        if pattern.contains('/') || pattern.contains('\\') {
            return Err(validation(
                "frame_pattern must be a file name without path separators",
            ));
        }
        if pattern.chars().any(char::is_control) {
            return Err(validation(
                "frame_pattern must not contain control characters",
            ));
        }
        if !pattern.to_ascii_lowercase().ends_with(".png") {
            return Err(validation(
                "frame_pattern must name PNG files; the M0 composer accepts PNG frame sequences only",
            ));
        }
        let mut percent: Option<usize> = None;
        for (index, character) in pattern.char_indices() {
            if character == '%' {
                if percent.is_some() {
                    return Err(validation(
                        "frame_pattern must contain exactly one printf-style frame number conversion",
                    ));
                }
                percent = Some(index);
            }
        }
        let conversion_start = percent.ok_or_else(|| {
            validation("frame_pattern must contain a printf-style frame number such as %06d")
        })?;
        let rest = &pattern[conversion_start + 1..];
        let bytes = rest.as_bytes();
        let mut position = 0_usize;
        let zero_padded = bytes.first() == Some(&b'0');
        if zero_padded {
            position += 1;
        }
        let digits_start = position;
        while position < bytes.len() && bytes[position].is_ascii_digit() {
            position += 1;
        }
        let width_digits = &rest[digits_start..position];
        if bytes.get(position) != Some(&b'd') {
            return Err(validation(
                "frame_pattern must use a decimal frame conversion such as %d or %06d",
            ));
        }
        if !width_digits.is_empty() && !zero_padded {
            return Err(validation(
                "frame_pattern width must be zero-padded, for example %06d",
            ));
        }
        if width_digits.len() > 9 {
            return Err(validation("frame_pattern width is too large"));
        }
        let width = if width_digits.is_empty() {
            0
        } else {
            width_digits
                .parse::<usize>()
                .map_err(|_| validation("frame_pattern width is invalid"))?
        };
        let conversion_end = conversion_start + 1 + position + 1;
        let prefix = pattern[..conversion_start].to_owned();
        let suffix = pattern[conversion_end..].to_owned();
        Ok(Self {
            source: pattern.to_owned(),
            prefix,
            suffix,
            width,
        })
    }

    pub(crate) fn file_name(&self, frame_index: u64) -> String {
        if self.width == 0 {
            format!("{}{}{}", self.prefix, frame_index, self.suffix)
        } else {
            format!(
                "{}{:0width$}{}",
                self.prefix,
                frame_index,
                self.suffix,
                width = self.width
            )
        }
    }

    fn index_of(&self, name: &str) -> Option<u64> {
        let middle = name
            .strip_prefix(&self.prefix)?
            .strip_suffix(&self.suffix)?;
        if middle.is_empty() || !middle.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        middle.parse::<u64>().ok()
    }

    pub(crate) fn pattern_path(&self, frames_dir: &Path) -> PathBuf {
        frames_dir.join(&self.source)
    }
}

/// Verifies that `frames_dir` contains exactly the requested PNG frame set with
/// the requested dimensions. Returns the absolute FFmpeg image-sequence path.
pub(crate) fn verify_frame_set(
    frames_dir: &Path,
    pattern: &FramePattern,
    first_frame: u64,
    frame_count: u64,
    width: u32,
    height: u32,
) -> CoreResult<PathBuf> {
    let metadata = fs::metadata(frames_dir).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            CoreError::new(
                ErrorCode::MissingInput,
                format!("frames directory {:?} does not exist: {error}", frames_dir),
            )
            .with_stage(COMPOSE_STAGE)
        } else {
            CoreError::new(
                ErrorCode::Io,
                format!(
                    "could not inspect frames directory {:?}: {error}",
                    frames_dir
                ),
            )
            .with_stage(COMPOSE_STAGE)
        }
    })?;
    if !metadata.is_dir() {
        return Err(CoreError::new(
            ErrorCode::MissingInput,
            format!("frames path {:?} is not a directory", frames_dir),
        )
        .with_stage(COMPOSE_STAGE));
    }
    let canonical_dir = fs::canonicalize(frames_dir).map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!(
                "could not resolve frames directory {:?}: {error}",
                frames_dir
            ),
        )
        .with_stage(COMPOSE_STAGE)
    })?;
    let end_frame = first_frame
        .checked_add(frame_count)
        .ok_or_else(|| validation("frame range overflows the supported frame index space"))?;

    let mut missing_examples = Vec::new();
    let mut missing_count = 0_u64;
    for frame_index in first_frame..end_frame {
        let name = pattern.file_name(frame_index);
        let path = canonical_dir.join(&name);
        match fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() => {
                let (actual_width, actual_height) = png_dimensions(&path)?;
                if actual_width != width || actual_height != height {
                    return Err(validation(format!(
                        "frame {:?} is {}x{} but the compose request requires {}x{}",
                        name, actual_width, actual_height, width, height
                    ))
                    .with_details(serde_json::json!({
                        "frame": name,
                        "actual_width": actual_width,
                        "actual_height": actual_height,
                        "expected_width": width,
                        "expected_height": height,
                    })));
                }
            }
            Ok(_) => {
                missing_count += 1;
                if missing_examples.len() < DETAIL_NAME_LIMIT {
                    missing_examples.push(name);
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                missing_count += 1;
                if missing_examples.len() < DETAIL_NAME_LIMIT {
                    missing_examples.push(name);
                }
            }
            Err(error) => {
                return Err(CoreError::new(
                    ErrorCode::Io,
                    format!("could not inspect frame file {:?}: {error}", path),
                )
                .with_stage(COMPOSE_STAGE));
            }
        }
    }
    if missing_count > 0 {
        return Err(CoreError::new(
            ErrorCode::MissingInput,
            format!(
                "frames directory {:?} is missing {missing_count} of {frame_count} required frames",
                frames_dir
            ),
        )
        .with_stage(COMPOSE_STAGE)
        .with_details(serde_json::json!({
            "missing_count": missing_count,
            "missing_examples": missing_examples,
            "first_frame": first_frame,
            "frame_count": frame_count,
        }))
        .with_suggestion("render the full frame range before composing"));
    }

    let mut unexpected_examples = Vec::new();
    let mut unexpected_count = 0_u64;
    let entries = fs::read_dir(&canonical_dir).map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!("could not list frames directory {:?}: {error}", frames_dir),
        )
        .with_stage(COMPOSE_STAGE)
    })?;
    for entry in entries {
        let entry = entry.map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!("could not list frames directory {:?}: {error}", frames_dir),
            )
            .with_stage(COMPOSE_STAGE)
        })?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        let Some(index) = pattern.index_of(name) else {
            continue;
        };
        let expected_name = pattern.file_name(index);
        if name != expected_name {
            return Err(validation(format!(
                "frame file {:?} does not match the requested pattern naming {:?}",
                name, expected_name
            ))
            .with_details(serde_json::json!({
                "file": name,
                "expected": expected_name,
            })));
        }
        if index < first_frame || index >= end_frame {
            unexpected_count += 1;
            if unexpected_examples.len() < DETAIL_NAME_LIMIT {
                unexpected_examples.push(name.to_owned());
            }
        }
    }
    if unexpected_count > 0 {
        return Err(validation(format!(
            "frames directory {:?} contains {unexpected_count} frame files outside the requested range",
            frames_dir
        ))
        .with_details(serde_json::json!({
            "unexpected_count": unexpected_count,
            "unexpected_examples": unexpected_examples,
            "first_frame": first_frame,
            "frame_count": frame_count,
        }))
        .with_suggestion(
            "compose from a staging directory that contains exactly the requested frames",
        ));
    }

    Ok(pattern.pattern_path(&canonical_dir))
}

fn png_dimensions(path: &Path) -> CoreResult<(u32, u32)> {
    let mut file = fs::File::open(path).map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!("could not open frame file {:?}: {error}", path),
        )
        .with_stage(COMPOSE_STAGE)
    })?;
    let mut header = [0_u8; 24];
    file.read_exact(&mut header).map_err(|error| {
        CoreError::new(
            ErrorCode::InvalidInput,
            format!("frame file {:?} is not a readable PNG: {error}", path),
        )
        .with_stage(COMPOSE_STAGE)
    })?;
    if header[..8] != PNG_SIGNATURE {
        return Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            format!(
                "frame file {:?} is not a PNG file; the M0 composer accepts PNG frame sequences only",
                path
            ),
        )
        .with_stage(COMPOSE_STAGE)
        .with_suggestion("render frames with the Skia scene renderer or convert them to PNG"));
    }
    let declared_length = u32::from_be_bytes([header[8], header[9], header[10], header[11]]);
    if &header[12..16] != b"IHDR" || declared_length != 13 {
        return Err(CoreError::new(
            ErrorCode::InvalidInput,
            format!("frame file {:?} has a malformed PNG IHDR header", path),
        )
        .with_stage(COMPOSE_STAGE));
    }
    let width = u32::from_be_bytes([header[16], header[17], header[18], header[19]]);
    let height = u32::from_be_bytes([header[20], header[21], header[22], header[23]]);
    if width == 0 || height == 0 {
        return Err(CoreError::new(
            ErrorCode::InvalidInput,
            format!("frame file {:?} has zero width or height", path),
        )
        .with_stage(COMPOSE_STAGE));
    }
    Ok((width, height))
}

fn validation(message: impl Into<String>) -> CoreError {
    CoreError::validation(message).with_stage(COMPOSE_STAGE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_zero_padded_and_plain_patterns() {
        let padded = FramePattern::parse("frame_%06d.png").expect("valid pattern");
        assert_eq!(padded.file_name(0), "frame_000000.png");
        assert_eq!(padded.file_name(42), "frame_000042.png");
        assert_eq!(padded.index_of("frame_000042.png"), Some(42));

        let plain = FramePattern::parse("img_%d.png").expect("valid pattern");
        assert_eq!(plain.file_name(7), "img_7.png");
        assert_eq!(plain.index_of("img_7.png"), Some(7));
    }

    #[test]
    fn rejects_paths_other_conversions_and_non_png_patterns() {
        for pattern in [
            "",
            "../frame_%06d.png",
            "dir/frame_%06d.png",
            "dir\\frame_%06d.png",
            "frame_%s.png",
            "frame_%6d.png",
            "frame_%06d_%02d.png",
            "frame.png",
            "frame_%06d.jpg",
        ] {
            assert!(
                FramePattern::parse(pattern).is_err(),
                "pattern {pattern:?} should be rejected"
            );
        }
    }

    #[test]
    fn index_lookup_requires_the_pattern_affixes_and_digits() {
        let pattern = FramePattern::parse("frame_%06d.png").expect("valid pattern");
        assert_eq!(pattern.index_of("frame_000001.png"), Some(1));
        assert_eq!(pattern.index_of("frame_abc.png"), None);
        assert_eq!(pattern.index_of("other_000001.png"), None);
    }
}

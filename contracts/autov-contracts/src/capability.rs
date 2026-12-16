use crate::canonical::canonical_hash;
use crate::composition::{Composition, ResolvedTimeline};
use crate::content::ContentHash;
use crate::error::{CoreError, CoreResult};
use crate::ids::RevisionId;
use crate::time::{Fps, FrameRange};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityId {
    Scene2DRender,
    MediaProbe,
    MediaCompose,
    SourceFetch,
}

impl CapabilityId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Scene2DRender => "scene2d.render",
            Self::MediaProbe => "media.probe",
            Self::MediaCompose => "media.compose",
            Self::SourceFetch => "source.fetch",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityDescriptor {
    pub capability_id: CapabilityId,
    pub version: String,
    pub input_type: String,
    pub output_type: String,
    pub supports_cancel: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderBuild {
    pub provider_id: String,
    pub version: String,
    pub build_hash: ContentHash,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilitySnapshot {
    pub schema_version: u32,
    pub capabilities: Vec<CapabilityDescriptor>,
    pub provider_builds: Vec<ProviderBuild>,
}

impl CapabilitySnapshot {
    pub fn snapshot_hash(&self) -> CoreResult<ContentHash> {
        ContentHash::new(canonical_hash(self)?)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontResource {
    pub family: String,
    pub path: String,
    pub sha256: ContentHash,
}

/// Complete, self-contained input to the selected 2D renderer. The composition
/// and resolved timeline are immutable inputs; local time is derived from the
/// exact frame index, never from accumulated wall clock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderSpec {
    pub schema_version: u32,
    pub revision_id: RevisionId,
    pub composition: Composition,
    pub timeline: ResolvedTimeline,
    pub fps: Fps,
    pub frame_range: FrameRange,
    pub width: u32,
    pub height: u32,
    pub fonts: Vec<FontResource>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderedFrames {
    pub output_dir: String,
    pub frame_pattern: String,
    pub first_frame: u64,
    pub frame_count: u64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSource {
    pub path: String,
    pub content_hash: ContentHash,
    pub byte_len: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaProbeRequest {
    pub source: FileSource,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaProbeResult {
    pub has_video: bool,
    pub has_audio: bool,
    pub duration_ms: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub frame_rate: Option<Fps>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub sample_rate: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaComposeRequest {
    pub frames_dir: String,
    pub frame_pattern: String,
    pub first_frame: u64,
    pub frame_count: u64,
    pub fps: Fps,
    pub width: u32,
    pub height: u32,
    pub output_path: String,
    pub video_codec: String,
}

/// Plan-time part of a media compose node. Runtime-only staging and output
/// paths are resolved by the host and never enter plan identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaEncodeSpec {
    pub first_frame: u64,
    pub frame_count: u64,
    pub fps: Fps,
    pub width: u32,
    pub height: u32,
    pub video_codec: String,
    pub output_media_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaComposeResult {
    pub output_path: String,
    pub media_type: String,
    pub frame_count: u64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceFetchRequest {
    pub url: String,
    pub destination_dir: String,
    pub max_bytes: u64,
    pub authorization_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceFetchResult {
    pub output_path: String,
    pub content_hash: ContentHash,
    pub media_type: String,
    pub byte_len: u64,
}

pub const MAX_SOURCE_FETCH_URL_BYTES: usize = 2048;

impl SourceFetchRequest {
    /// Contract-level validation only. DNS/IP/redirect safety belongs to the
    /// SourceFetchProvider and its GLink-derived destination policy; this
    /// method must never be treated as the SSRF boundary.
    pub fn validate(&self) -> CoreResult<()> {
        if self.url.len() > MAX_SOURCE_FETCH_URL_BYTES {
            return Err(CoreError::invalid_input(
                "source.fetch URL exceeds the contract limit",
            ));
        }
        if self
            .url
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
        {
            return Err(CoreError::invalid_input(
                "source.fetch URL contains whitespace or control characters",
            ));
        }
        let authority = self
            .url
            .strip_prefix("https://")
            .or_else(|| self.url.strip_prefix("http://"))
            .ok_or_else(|| CoreError::invalid_input("source.fetch URL must use http or https"))?
            .split('/')
            .next()
            .unwrap_or_default();
        if authority.is_empty()
            || authority.contains('@')
            || authority.contains('\\')
            || authority
                .split(':')
                .next()
                .is_none_or(|host| host.is_empty())
        {
            return Err(CoreError::invalid_input(
                "source.fetch URL has an invalid authority",
            ));
        }
        if self.max_bytes == 0 {
            return Err(CoreError::invalid_input(
                "source.fetch max_bytes must be positive",
            ));
        }
        if self.destination_dir.trim().is_empty() {
            return Err(CoreError::invalid_input(
                "source.fetch destination_dir must not be empty",
            ));
        }
        if self.authorization_ref.trim().is_empty() {
            return Err(CoreError::invalid_input(
                "source.fetch authorization_ref must not be empty",
            ));
        }
        Ok(())
    }
}

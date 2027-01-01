use crate::canonical::canonical_hash;
use crate::composition::{Composition, ResolvedTimeline};
use crate::content::{
    AssetKind, ContentHash, DatasetImportSpec, DatasetReport, ImportFormatReport,
    RepresentationKind,
};
use crate::error::{CoreError, CoreResult};
use crate::ids::RevisionId;
use crate::media_time::{AudioDelayCompensation, MuxTimestampPlan};
use crate::time::{Fps, FrameRange};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::net::{Ipv4Addr, Ipv6Addr};

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityId {
    Scene2DRender,
    MediaProbe,
    MediaCompose,
    MediaOps,
    SourceFetch,
    ContentImport,
}

impl CapabilityId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Scene2DRender => "scene2d.render",
            Self::MediaProbe => "media.probe",
            Self::MediaCompose => "media.compose",
            Self::MediaOps => "media.ops",
            Self::SourceFetch => "source.fetch",
            Self::ContentImport => "content.import",
        }
    }
}

impl std::str::FromStr for CapabilityId {
    type Err = CoreError;

    fn from_str(value: &str) -> CoreResult<Self> {
        match value {
            "scene2d.render" => Ok(Self::Scene2DRender),
            "media.probe" => Ok(Self::MediaProbe),
            "media.compose" => Ok(Self::MediaCompose),
            "media.ops" => Ok(Self::MediaOps),
            "source.fetch" => Ok(Self::SourceFetch),
            "content.import" => Ok(Self::ContentImport),
            other => Err(CoreError::invalid_input(format!(
                "unknown capability id {other:?}"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CapabilityDescriptor {
    pub capability_id: CapabilityId,
    pub version: String,
    pub input_type: String,
    pub output_type: String,
    pub supports_cancel: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ProviderBuild {
    pub provider_id: String,
    pub version: String,
    pub build_hash: ContentHash,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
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

pub const CAPABILITY_REGISTRY_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityHealth {
    Available,
    Busy,
    NotInstalled,
    Unverified,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CapabilityRegistryEntry {
    pub capability_id: CapabilityId,
    pub provider_id: String,
    pub provider_version: String,
    pub build_hash: ContentHash,
    pub health: CapabilityHealth,
    #[serde(default)]
    pub features: BTreeSet<String>,
    #[serde(default)]
    pub video_encoders: Option<crate::media_encoder::VideoEncoderCapabilityReport>,
    pub device_class: String,
    pub probe_at_ms: i64,
    #[serde(default)]
    pub valid_until_ms: Option<i64>,
}

impl CapabilityRegistryEntry {
    fn validate(&self) -> CoreResult<()> {
        if self.provider_id.trim().is_empty() || self.provider_version.trim().is_empty() {
            return Err(CoreError::validation(
                "capability registry entries need a provider id and version",
            ));
        }
        if self.device_class.trim().is_empty() {
            return Err(CoreError::validation(
                "capability registry entries need a device class",
            ));
        }
        if self.probe_at_ms <= 0 {
            return Err(CoreError::validation(
                "capability registry probe time must be positive",
            ));
        }
        if self
            .valid_until_ms
            .is_some_and(|valid_until| valid_until < self.probe_at_ms)
        {
            return Err(CoreError::validation(
                "capability registry valid_until cannot precede probe time",
            ));
        }
        if self
            .features
            .iter()
            .any(|feature| feature.trim().is_empty())
        {
            return Err(CoreError::validation(
                "capability registry features must not be empty",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CapabilityRegistrySnapshot {
    pub schema_version: u32,
    pub captured_at_ms: i64,
    pub device_class: String,
    pub declared_snapshot_hash: ContentHash,
    #[serde(default)]
    pub entries: Vec<CapabilityRegistryEntry>,
}

impl CapabilityRegistrySnapshot {
    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != CAPABILITY_REGISTRY_SCHEMA_VERSION {
            return Err(CoreError::validation(
                "unsupported capability registry schema version",
            ));
        }
        if self.captured_at_ms <= 0 {
            return Err(CoreError::validation(
                "capability registry capture time must be positive",
            ));
        }
        if self.device_class.trim().is_empty() {
            return Err(CoreError::validation(
                "capability registry device class must not be empty",
            ));
        }
        for entry in &self.entries {
            entry.validate()?;
        }
        Ok(())
    }

    pub fn snapshot_hash(&self) -> CoreResult<ContentHash> {
        ContentHash::new(canonical_hash(self)?)
    }

    /// Unknown capability names are never reported as supported.
    pub fn supports(&self, capability: &str) -> bool {
        self.entries.iter().any(|entry| {
            entry.capability_id.as_str() == capability
                && entry.health == CapabilityHealth::Available
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FontResource {
    pub family: String,
    pub path: String,
    pub sha256: ContentHash,
}

/// Complete, self-contained input to the selected 2D renderer. The composition
/// and resolved timeline are immutable inputs; local time is derived from the
/// exact frame index, never from accumulated wall clock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RenderedFrames {
    pub output_dir: String,
    pub frame_pattern: String,
    pub first_frame: u64,
    pub frame_count: u64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FileSource {
    pub path: String,
    pub content_hash: ContentHash,
    pub byte_len: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaProbeRequest {
    pub source: FileSource,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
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
    #[serde(default)]
    pub avg_frame_rate: Option<Fps>,
    #[serde(default)]
    pub video_time_base: Option<Fps>,
    #[serde(default)]
    pub audio_time_base: Option<Fps>,
    #[serde(default)]
    pub video_keyframe_pts: Vec<i64>,
    #[serde(default)]
    pub video_keyframe_pts_truncated: bool,
    #[serde(default)]
    pub video_pts: Vec<i64>,
    #[serde(default)]
    pub video_pts_truncated: bool,
    #[serde(default)]
    pub nominal_frame_rate: Option<Fps>,
    #[serde(default)]
    pub frame_rate_is_variable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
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
    #[serde(default)]
    pub mux_timing: Option<MuxTimestampPlan>,
    #[serde(default)]
    pub audio_input_path: Option<String>,
    #[serde(default)]
    pub audio_gain_db: Option<i32>,
    #[serde(default)]
    pub audio_mix_inputs: Vec<MediaAudioInput>,
    #[serde(default)]
    pub audio_fade_in_samples: Option<u64>,
    #[serde(default)]
    pub audio_fade_out_samples: Option<u64>,
    #[serde(default)]
    pub audio_loudness_target_lufs: Option<i32>,
    #[serde(default)]
    pub audio_true_peak_db: Option<i32>,
    #[serde(default)]
    pub audio_lra_lu: Option<i32>,
    #[serde(default)]
    pub video_inputs: Vec<MediaVideoInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaAudioInput {
    pub path: String,
    #[serde(default)]
    pub gain_db: i32,
    #[serde(default)]
    pub source_first_sample: Option<u64>,
    #[serde(default)]
    pub output_delay_samples: Option<u64>,
}

/// A host-resolved video SourceClip input for the compositor. Frame ranges are
/// relative to the delivered frame sequence; the plan only carries content
/// hashes and frame positions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaVideoInput {
    pub path: String,
    pub content_hash: ContentHash,
    pub start_frame: u64,
    pub frame_count: u64,
    pub source_start_frame: u64,
}

/// Plan-time part of a media compose node. Runtime-only staging and output
/// paths are resolved by the host and never enter plan identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaEncodeSpec {
    pub first_frame: u64,
    pub frame_count: u64,
    pub fps: Fps,
    pub width: u32,
    pub height: u32,
    pub video_codec: String,
    pub output_media_type: String,
    #[serde(default)]
    pub mux_timing: Option<MuxTimestampPlan>,
    #[serde(default)]
    pub video_encoder_selection: Option<crate::media_encoder::VideoEncoderSelection>,
    /// Optional imported production audio. Only the content hash enters plan
    /// identity; the host resolves the managed Blob at execution time and the
    /// Worker receives it as a verified input handle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_input: Option<MediaEncodeAudioInput>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub video_clips: Vec<MediaEncodeVideoClip>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaEncodeAudioInput {
    pub content_hash: ContentHash,
}

/// An imported video SourceClip placed over the rendered scene frames. The
/// host resolves `content_hash` from the managed Blob at execution time and
/// the Worker verifies the file handle before FFmpeg reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaEncodeVideoClip {
    pub content_hash: ContentHash,
    pub start_frame: u64,
    pub frame_count: u64,
    pub source_start_frame: u64,
}

impl MediaEncodeSpec {
    pub fn validate_encoder_selection(&self) -> CoreResult<()> {
        if let Some(selection) = &self.video_encoder_selection {
            if selection.encoder != self.video_codec {
                return Err(CoreError::new(
                    crate::error::ErrorCode::PlanStructure,
                    "media compose encoder selection does not match spec.video_codec",
                ));
            }
        }
        Ok(())
    }

    pub fn validate_audio_input(&self) -> CoreResult<()> {
        if self.audio_input.is_some() && self.mux_timing.is_none() {
            return Err(CoreError::new(
                crate::error::ErrorCode::PlanStructure,
                "media compose audio input requires an explicit mux timing plan",
            ));
        }
        Ok(())
    }

    pub fn validate_video_clips(&self) -> CoreResult<()> {
        let mut intervals = self
            .video_clips
            .iter()
            .map(|clip| {
                let end = clip
                    .start_frame
                    .checked_add(clip.frame_count)
                    .ok_or_else(|| {
                        CoreError::new(
                            crate::error::ErrorCode::PlanStructure,
                            "media compose video clip frame range overflows",
                        )
                    })?;
                if clip.frame_count == 0 {
                    return Err(CoreError::new(
                        crate::error::ErrorCode::PlanStructure,
                        "media compose video clip frame count must be positive",
                    ));
                }
                let _source_end = clip
                    .source_start_frame
                    .checked_add(clip.frame_count)
                    .ok_or_else(|| {
                        CoreError::new(
                            crate::error::ErrorCode::PlanStructure,
                            "media compose video clip source range overflows",
                        )
                    })?;
                if end > self.frame_count {
                    return Err(CoreError::new(
                        crate::error::ErrorCode::PlanStructure,
                        "media compose video clip lies outside the composed frame range",
                    ));
                }
                Ok((clip.start_frame, end))
            })
            .collect::<CoreResult<Vec<_>>>()?;
        intervals.sort_unstable();
        for pair in intervals.windows(2) {
            if pair[0].1 > pair[1].0 {
                return Err(CoreError::new(
                    crate::error::ErrorCode::PlanStructure,
                    "media compose video clips must not overlap",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaComposeResult {
    pub output_path: String,
    pub media_type: String,
    pub frame_count: u64,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub audio_timing: Option<AudioDelayCompensation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SourceFetchRequest {
    pub url: String,
    pub destination_dir: String,
    pub max_bytes: u64,
    pub authorization_ref: String,
    #[serde(default)]
    pub purpose: SourceFetchPurpose,
    #[serde(default)]
    pub access_right_confirmed: bool,
    #[serde(default)]
    pub use_right_confirmed: bool,
    #[serde(default)]
    pub declarant: String,
    #[serde(default)]
    pub acquired_at_ms: Option<i64>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SourceFetchPurpose {
    #[default]
    ImportForEditing,
    Archive,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SourceFetchResult {
    pub output_path: String,
    pub content_hash: ContentHash,
    pub media_type: String,
    pub byte_len: u64,
    #[serde(default)]
    pub requested_url: String,
    #[serde(default)]
    pub final_url: String,
    #[serde(default)]
    pub redirect_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LocalImportRequest {
    pub source: FileSource,
    pub destination_dir: String,
    pub max_bytes: u64,
    #[serde(default)]
    pub purpose: SourceFetchPurpose,
    #[serde(default)]
    pub access_right_confirmed: bool,
    #[serde(default)]
    pub use_right_confirmed: bool,
    #[serde(default)]
    pub declarant: String,
    #[serde(default)]
    pub acquired_at_ms: Option<i64>,
    #[serde(default)]
    pub dataset: Option<DatasetImportSpec>,
}

impl LocalImportRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.source.path.trim().is_empty()
            || self
                .source
                .path
                .chars()
                .any(|character| character.is_control())
        {
            return Err(CoreError::invalid_input(
                "local import source path must be non-empty text",
            ));
        }
        if self.source.path.len() > 4096 {
            return Err(CoreError::invalid_input(
                "local import source path exceeds the contract limit",
            ));
        }
        if self.max_bytes == 0 {
            return Err(CoreError::validation(
                "local import max_bytes must be positive",
            ));
        }
        if self.source.byte_len > self.max_bytes {
            return Err(CoreError::validation(
                "local import source exceeds max_bytes",
            ));
        }
        if let Some(dataset) = &self.dataset {
            dataset.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ImportDerivative {
    pub representation_kind: RepresentationKind,
    pub output_path: String,
    pub content_hash: ContentHash,
    pub media_type: String,
    pub byte_len: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LocalImportResult {
    pub output_path: String,
    pub content_hash: ContentHash,
    pub media_type: String,
    pub byte_len: u64,
    pub format_report: ImportFormatReport,
    #[serde(default)]
    pub asset_kind: AssetKind,
    #[serde(default)]
    pub dataset_report: Option<DatasetReport>,
    #[serde(default)]
    pub derivatives: Vec<ImportDerivative>,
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

/// Computes the canonical origin used as the approved network destination for
/// a direct-link import. This parser is deliberately conservative and mirrors
/// the GLink URL boundary for the parts that affect origin identity: ASCII
/// only, no userinfo/backslash/control characters, explicit dotted hosts,
/// valid ports and lower-case DNS names. The executing provider still repeats
/// full URL, DNS, IP and redirect validation; this helper is only for binding
/// the Plan/grant destination to the same origin.
pub fn source_fetch_origin(url: &str) -> CoreResult<String> {
    if url.is_empty() {
        return Err(CoreError::invalid_input("source.fetch URL is empty"));
    }
    if url.len() > MAX_SOURCE_FETCH_URL_BYTES {
        return Err(CoreError::invalid_input(
            "source.fetch URL exceeds the contract limit",
        ));
    }
    for byte in url.bytes() {
        if byte == b'\\' {
            return Err(CoreError::invalid_input(
                "source.fetch URL contains a backslash",
            ));
        }
        if byte > 0x7e {
            return Err(CoreError::invalid_input(
                "source.fetch URL contains non-ASCII bytes",
            ));
        }
        if !(0x21..=0x7e).contains(&byte) {
            return Err(CoreError::invalid_input(
                "source.fetch URL contains whitespace or control characters",
            ));
        }
    }
    let scheme_end = url
        .find("://")
        .ok_or_else(|| CoreError::invalid_input("source.fetch URL has no scheme"))?;
    let scheme = url[..scheme_end].to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "http" => 80,
        "https" => 443,
        _ => {
            return Err(CoreError::invalid_input(
                "source.fetch URL must use http or https",
            ))
        }
    };
    let rest = &url[scheme_end + 3..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() || authority.contains('@') {
        return Err(CoreError::invalid_input(
            "source.fetch URL has an invalid authority",
        ));
    }
    let (host, port) = parse_source_authority(authority, default_port)?;
    if port == default_port {
        Ok(format!("{scheme}://{host}"))
    } else {
        Ok(format!("{scheme}://{host}:{port}"))
    }
}

fn parse_source_authority(authority: &str, default_port: u16) -> CoreResult<(String, u16)> {
    if let Some(rest) = authority.strip_prefix('[') {
        let close = rest
            .find(']')
            .ok_or_else(|| CoreError::invalid_input("source.fetch IPv6 host is malformed"))?;
        let address_text = &rest[..close];
        let address = address_text
            .parse::<Ipv6Addr>()
            .map_err(|_| CoreError::invalid_input("source.fetch IPv6 host is malformed"))?;
        let after = &rest[close + 1..];
        let port = if after.is_empty() {
            default_port
        } else {
            let port_text = after
                .strip_prefix(':')
                .ok_or_else(|| CoreError::invalid_input("source.fetch IPv6 port is malformed"))?;
            parse_source_port(port_text)?
        };
        return Ok((format!("[{address}]"), port));
    }
    if authority.bytes().filter(|byte| *byte == b':').count() > 1 {
        return Err(CoreError::invalid_input(
            "source.fetch host contains multiple ports",
        ));
    }
    let (host_text, port) = if let Some(index) = authority.rfind(':') {
        let port_text = &authority[index + 1..];
        if port_text.is_empty() {
            return Err(CoreError::invalid_input(
                "source.fetch URL has an invalid port",
            ));
        }
        (&authority[..index], parse_source_port(port_text)?)
    } else {
        (authority, default_port)
    };
    Ok((parse_source_host(host_text)?, port))
}

fn parse_source_port(port_text: &str) -> CoreResult<u16> {
    if port_text.is_empty() || !port_text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(CoreError::invalid_input(
            "source.fetch URL has an invalid port",
        ));
    }
    if port_text.len() > 1 && port_text.starts_with('0') {
        return Err(CoreError::invalid_input(
            "source.fetch URL has an invalid port",
        ));
    }
    let port: u16 = port_text
        .parse()
        .map_err(|_| CoreError::invalid_input("source.fetch URL has an invalid port"))?;
    if port == 0 {
        return Err(CoreError::invalid_input(
            "source.fetch URL has an invalid port",
        ));
    }
    Ok(port)
}

fn parse_source_host(host_text: &str) -> CoreResult<String> {
    if let Ok(address) = host_text.parse::<Ipv4Addr>() {
        return Ok(address.to_string());
    }
    if host_text.is_empty() || host_text.len() > 253 {
        return Err(CoreError::invalid_input(
            "source.fetch URL has an invalid host",
        ));
    }
    if host_text.starts_with('.') || host_text.ends_with('.') || host_text.contains("..") {
        return Err(CoreError::invalid_input(
            "source.fetch URL has an invalid host",
        ));
    }
    if !host_text.contains('.') {
        return Err(CoreError::invalid_input(
            "source.fetch URL host must be a qualified public host name",
        ));
    }
    for label in host_text.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(CoreError::invalid_input(
                "source.fetch URL has an invalid host label",
            ));
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(CoreError::invalid_input(
                "source.fetch URL has an invalid host label",
            ));
        }
        if !label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return Err(CoreError::invalid_input(
                "source.fetch URL has an invalid host label",
            ));
        }
    }
    if host_text
        .split('.')
        .next_back()
        .is_some_and(|label| label.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return Err(CoreError::invalid_input(
            "source.fetch URL uses a non-canonical numeric host",
        ));
    }
    Ok(host_text.to_ascii_lowercase())
}

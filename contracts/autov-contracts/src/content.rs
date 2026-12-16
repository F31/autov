use crate::canonical::sha256_hex;
use crate::capability::SourceFetchPurpose;
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::{ArtifactId, AssetId, ImportSessionId, JobId, PlanId, ProjectId, RevisionId};
use serde::{Deserialize, Serialize};

/// Immutable SHA-256 content hash rendered as 64 lowercase hex characters.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ContentHash(String);

impl ContentHash {
    pub fn new(value: impl Into<String>) -> CoreResult<Self> {
        let value = value.into();
        if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(CoreError::validation(
                "content hashes must be 64 hexadecimal characters",
            ));
        }
        Ok(Self(value.to_ascii_lowercase()))
    }

    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self(sha256_hex(bytes))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetRef {
    pub asset_id: AssetId,
    pub content_hash: ContentHash,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactRef {
    pub artifact_id: ArtifactId,
    pub content_hash: ContentHash,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RightsStatus {
    #[default]
    Unknown,
    Declared,
    Verified,
    Rejected,
}

/// Rights stay conservative until a user or trusted source supplies evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RightsRecord {
    pub status: RightsStatus,
    pub commercial_use: bool,
    pub distribution: bool,
    pub attribution: Option<String>,
    pub note: Option<String>,
    #[serde(default)]
    pub access_right: RightsStatus,
    #[serde(default)]
    pub use_right: RightsStatus,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub acquired_at_ms: Option<i64>,
    #[serde(default)]
    pub declarant: Option<String>,
    #[serde(default)]
    pub commercial_right: RightsStatus,
    #[serde(default)]
    pub distribution_right: RightsStatus,
    #[serde(default)]
    pub attribution_right: RightsStatus,
}

impl Default for RightsRecord {
    fn default() -> Self {
        Self {
            status: RightsStatus::Unknown,
            commercial_use: false,
            distribution: false,
            attribution: None,
            note: None,
            access_right: RightsStatus::Unknown,
            use_right: RightsStatus::Unknown,
            source_url: None,
            acquired_at_ms: None,
            declarant: None,
            commercial_right: RightsStatus::Unknown,
            distribution_right: RightsStatus::Unknown,
            attribution_right: RightsStatus::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    #[default]
    SourceAsset,
    MediaAsset,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asset {
    pub asset_id: AssetId,
    pub content_hash: ContentHash,
    pub media_type: String,
    pub byte_len: u64,
    pub original_name: Option<String>,
    pub rights: RightsRecord,
    pub created_at_ms: i64,
    #[serde(default)]
    pub kind: AssetKind,
}

/// Result of one successful direct-link source import. Failed imports retain
/// their attempt error on the Job and never create this report or a ready
/// asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportReport {
    pub import_id: ImportSessionId,
    pub job_id: JobId,
    pub plan_id: PlanId,
    pub purpose: SourceFetchPurpose,
    pub requested_url: String,
    pub final_url: String,
    pub redirect_count: u32,
    pub asset_id: AssetId,
    pub content_hash: ContentHash,
    pub media_type: String,
    pub byte_len: u64,
    pub rights: RightsRecord,
    #[serde(default)]
    pub warnings: Vec<String>,
    pub created_at_ms: i64,
}

impl ImportReport {
    pub fn validate(&self) -> CoreResult<()> {
        ensure_non_empty_media_type(&self.media_type)?;
        if self.created_at_ms <= 0 {
            return Err(CoreError::validation(
                "import report created_at_ms must be positive",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    RenderSpec,
    MediaProbe,
    RenderedVideo,
    Thumbnail,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artifact {
    pub artifact_id: ArtifactId,
    pub content_hash: ContentHash,
    pub media_type: String,
    pub byte_len: u64,
    pub kind: ArtifactKind,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Representation {
    pub representation_id: String,
    pub asset_id: AssetId,
    #[serde(default)]
    pub artifact_id: Option<ArtifactId>,
    pub content_hash: ContentHash,
    pub purpose: String,
    pub media_type: String,
    pub created_at_ms: i64,
    pub representation_kind: RepresentationKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepresentationKind {
    Original,
    Mezzanine,
    Proxy,
    Thumbnail,
    Delivery,
}

impl RepresentationKind {
    /// Only original/mezzanine bytes may be used as formal production inputs.
    /// Proxy, thumbnail and delivery views are convenience or presentation
    /// derivatives and must never masquerade as the original.
    pub const fn production_input_allowed(self) -> bool {
        matches!(self, Self::Original | Self::Mezzanine)
    }
}

impl Representation {
    pub fn validate(&self) -> CoreResult<()> {
        if self.representation_id.trim().is_empty() || self.purpose.trim().is_empty() {
            return Err(CoreError::validation(
                "representation id and purpose must not be empty",
            ));
        }
        ensure_non_empty_media_type(&self.media_type)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetUsage {
    pub usage_id: String,
    pub asset_id: AssetId,
    pub content_hash: ContentHash,
    #[serde(default)]
    pub representation_id: Option<String>,
    pub purpose: String,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    #[serde(default)]
    pub revision_id: Option<RevisionId>,
    pub created_at_ms: i64,
}

impl AssetUsage {
    pub fn validate(&self) -> CoreResult<()> {
        if self.usage_id.trim().is_empty() || self.purpose.trim().is_empty() {
            return Err(CoreError::validation(
                "asset usage id and purpose must not be empty",
            ));
        }
        if self.created_at_ms <= 0 {
            return Err(CoreError::validation(
                "asset usage created_at_ms must be positive",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetRelationKind {
    DerivedFrom,
    ProxyOf,
    ThumbnailOf,
    ReboundFrom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetRelation {
    pub relation_id: String,
    pub from_asset_id: AssetId,
    pub from_content_hash: ContentHash,
    pub to_asset_id: AssetId,
    pub to_content_hash: ContentHash,
    pub relation_kind: AssetRelationKind,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    #[serde(default)]
    pub revision_id: Option<RevisionId>,
    pub created_at_ms: i64,
}

impl AssetRelation {
    pub fn validate(&self) -> CoreResult<()> {
        if self.relation_id.trim().is_empty() {
            return Err(CoreError::validation("asset relation id must not be empty"));
        }
        if self.from_asset_id == self.to_asset_id {
            return Err(CoreError::validation(
                "asset relation endpoints must be different assets",
            ));
        }
        if self.created_at_ms <= 0 {
            return Err(CoreError::validation(
                "asset relation created_at_ms must be positive",
            ));
        }
        Ok(())
    }
}

impl ArtifactRef {
    pub fn new(artifact_id: ArtifactId, content_hash: ContentHash) -> Self {
        Self {
            artifact_id,
            content_hash,
        }
    }
}

pub fn ensure_non_empty_media_type(media_type: &str) -> CoreResult<()> {
    if media_type.trim().is_empty() {
        return Err(CoreError::new(
            ErrorCode::ValidationFailed,
            "media_type must not be empty",
        ));
    }
    Ok(())
}

use crate::canonical::sha256_hex;
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::{ArtifactId, AssetId};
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RightsStatus {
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
}

impl Default for RightsRecord {
    fn default() -> Self {
        Self {
            status: RightsStatus::Unknown,
            commercial_use: false,
            distribution: false,
            attribution: None,
            note: None,
        }
    }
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
    pub artifact_id: ArtifactId,
    pub content_hash: ContentHash,
    pub purpose: String,
    pub media_type: String,
    pub created_at_ms: i64,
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

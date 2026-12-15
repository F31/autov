//! Staging/ready asset fixture store.
//!
//! This is an in-memory registry plus a two-directory staging/ready layout on
//! the test filesystem. It is not the production Blob store and creates no
//! project, revision, analysis or job state. A ready asset is registered only
//! after the complete body has been hashed and its type validated.

use crate::content::MediaKind;
use crate::error::{ErrorCode, LinkError, Stage};
use crate::url::RedactedUrl;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightStatus {
    Unknown,
    DeclaredByUser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadPurpose {
    ImportForEditing,
    Archive,
}

impl DownloadPurpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ImportForEditing => "import_for_editing",
            Self::Archive => "archive",
        }
    }
}

/// User-facing authorization captured before any network access.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportAuthorization {
    pub purpose: DownloadPurpose,
    pub declarant: String,
    pub acquired_at: String,
    pub confirmed_access_right: bool,
    pub confirmed_use_right: bool,
}

/// Rights record with every right tracked separately. Unknown commercial,
/// distribution and attribution rights are never promoted by a successful
/// download or a signed URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RightsRecord {
    pub source: RedactedUrl,
    pub source_fingerprint: String,
    pub acquired_at: String,
    pub declarant: String,
    pub access: RightStatus,
    pub use_right: RightStatus,
    pub commercial: RightStatus,
    pub distribution: RightStatus,
    pub attribution: RightStatus,
}

impl RightsRecord {
    pub fn from_authorization(
        authorization: &ImportAuthorization,
        source: RedactedUrl,
        source_fingerprint: String,
    ) -> Self {
        Self {
            source,
            source_fingerprint,
            acquired_at: authorization.acquired_at.clone(),
            declarant: authorization.declarant.clone(),
            access: if authorization.confirmed_access_right {
                RightStatus::DeclaredByUser
            } else {
                RightStatus::Unknown
            },
            use_right: if authorization.confirmed_use_right {
                RightStatus::DeclaredByUser
            } else {
                RightStatus::Unknown
            },
            commercial: RightStatus::Unknown,
            distribution: RightStatus::Unknown,
            attribution: RightStatus::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyAsset {
    pub content_hash: String,
    pub byte_length: u64,
    pub media_kind: MediaKind,
    pub declared_content_type: String,
    pub requested_url: RedactedUrl,
    pub final_url: RedactedUrl,
    pub source_fingerprint: String,
    pub redirect_count: u32,
    pub rights: RightsRecord,
    pub ready_path: String,
}

/// Test store with an explicit staging and ready directory.
pub struct AssetStore {
    root: PathBuf,
    staging_dir: PathBuf,
    ready_dir: PathBuf,
    ready_assets: Vec<ReadyAsset>,
}

impl AssetStore {
    pub fn open(root: impl Into<PathBuf>) -> io::Result<Self> {
        let root = root.into();
        let staging_dir = root.join("staging");
        let ready_dir = root.join("ready");
        fs::create_dir_all(&staging_dir)?;
        fs::create_dir_all(&ready_dir)?;
        Ok(Self {
            root,
            staging_dir,
            ready_dir,
            ready_assets: Vec::new(),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn create_staging_file(&self, name: &str) -> io::Result<(File, PathBuf)> {
        let path = self.staging_dir.join(name);
        let file = File::create(&path)?;
        Ok((file, path))
    }

    /// Sorted file names currently present in the staging directory.
    pub fn staging_entries(&self) -> io::Result<Vec<String>> {
        let mut entries: Vec<String> = fs::read_dir(&self.staging_dir)?
            .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
            .collect::<Result<Vec<String>, io::Error>>()?;
        entries.sort();
        Ok(entries)
    }

    pub fn ready_assets(&self) -> &[ReadyAsset] {
        &self.ready_assets
    }

    /// Move a fully hashed staging file to its content-addressed ready path and
    /// register the asset. The caller must only call this after content
    /// validation succeeds.
    pub(crate) fn commit_staged(
        &mut self,
        staged_path: &Path,
        mut asset: ReadyAsset,
    ) -> Result<ReadyAsset, LinkError> {
        let ready_path = self.ready_dir.join(&asset.content_hash);
        if ready_path.exists() {
            // Same content hash already present: drop the duplicate staging file.
            fs::remove_file(staged_path).map_err(|_| staging_error())?;
        } else {
            fs::rename(staged_path, &ready_path).map_err(|_| commit_error())?;
        }
        asset.ready_path = ready_path.to_string_lossy().into_owned();
        self.ready_assets.push(asset.clone());
        Ok(asset)
    }
}

fn staging_error() -> LinkError {
    LinkError::new(
        ErrorCode::StagingFailed,
        Stage::Stage,
        None,
        "local staging operation failed",
    )
}

fn commit_error() -> LinkError {
    LinkError::new(
        ErrorCode::CommitFailed,
        Stage::Commit,
        None,
        "ready asset commit failed",
    )
}

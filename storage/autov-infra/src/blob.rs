//! Content-addressed managed Blob store on the local filesystem.
//!
//! The store is deliberately business-rule free: it hashes bytes, stages,
//! publishes and validates content. Deciding which Artifact/Asset owns a blob,
//! whether a blob may be garbage-collected and how a database record references
//! it belongs to the owning component and its use case.
//!
//! Publish protocol:
//! 1. copy the source bytes into `staging/` while streaming SHA-256;
//! 2. flush the staged file to disk;
//! 3. atomically rename it to `blobs/<sha256>` (both directories live under the
//!    same root, so no cross-volume copy happens);
//! 4. flush the affected directories where the platform supports it.
//!
//! A crash before the rename leaves a staging file; a crash after the rename
//! but before database registration leaves an unregistered blob. Both are
//! detectable by [`FileBlobStore::recover`], which moves suspicious files into
//! `quarantine/` instead of deleting them. [`FileBlobStore`] never overwrites a
//! managed blob whose bytes do not match its content address.

use autov_contracts::content::{ContentHash, StoredBlob};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::{BlobStore, CommittedBlob};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const BLOB_DIR_NAME: &str = "blobs";
/// Directory used for in-progress uploads. Leftovers are quarantine candidates.
pub const STAGING_DIR_NAME: &str = "staging";
/// Directory that receives unregistered, abandoned or corrupt files.
pub const QUARANTINE_DIR_NAME: &str = "quarantine";

const COPY_BUFFER_BYTES: usize = 64 * 1024;
const MAX_STAGING_ATTEMPTS: u64 = 4096;

static STAGING_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// One verified managed blob.
#[derive(Debug)]
pub struct FileBlobStore {
    root: PathBuf,
    blobs: PathBuf,
    staging: PathBuf,
    quarantine: PathBuf,
}

impl FileBlobStore {
    /// Opens (and creates if needed) a managed blob store rooted at `root`.
    pub fn open(root: impl AsRef<Path>) -> CoreResult<Self> {
        let root = root.as_ref();
        if root.as_os_str().is_empty() {
            return Err(
                CoreError::invalid_input("blob store root must not be empty")
                    .with_stage("storage.blob"),
            );
        }
        let blobs = root.join(BLOB_DIR_NAME);
        let staging = root.join(STAGING_DIR_NAME);
        let quarantine = root.join(QUARANTINE_DIR_NAME);
        for directory in [&blobs, &staging] {
            fs::create_dir_all(directory)
                .map_err(|error| io_error("create blob store directory", directory, error))?;
        }
        Ok(Self {
            root: root.to_path_buf(),
            blobs,
            staging,
            quarantine,
        })
    }

    /// Root directory of this managed store.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Directory holding published content-addressed blobs.
    pub fn blobs_dir(&self) -> &Path {
        &self.blobs
    }

    /// Directory that receives quarantined files.
    pub fn quarantine_dir(&self) -> &Path {
        &self.quarantine
    }

    /// Whether a managed blob file exists at its content address.
    ///
    /// This checks presence only; use [`BlobStore::validate`] or
    /// [`FileBlobStore::inspect`] to verify the bytes.
    pub fn exists(&self, content_hash: &ContentHash) -> bool {
        self.blob_path(content_hash).is_file()
    }

    /// Verifies the managed file against its content address.
    ///
    /// Distinguishes a missing file from bytes that hash to a different
    /// address, unlike the boolean `validate` port, so recovery and health
    /// checks can report the concrete damage.
    pub fn inspect(&self, content_hash: &ContentHash) -> CoreResult<BlobState> {
        let path = self.blob_path(content_hash);
        match hash_file_if_exists(&path)? {
            None => Ok(BlobState::Missing),
            Some((actual_hash, actual_byte_len)) => {
                if &actual_hash == content_hash {
                    Ok(BlobState::Valid {
                        byte_len: actual_byte_len,
                    })
                } else {
                    Ok(BlobState::Corrupt {
                        actual_hash,
                        actual_byte_len,
                    })
                }
            }
        }
    }

    /// Startup recovery pass driven by the set of blobs registered in the
    /// database.
    ///
    /// * Registered and matching: reported as verified.
    /// * Registered but missing: reported as missing; nothing is faked.
    /// * Registered but corrupt: reported as corrupt, moved to quarantine so
    ///   the evidence is preserved and the content address stops looking valid.
    /// * Staging leftovers: moved to quarantine.
    /// * Files in `blobs/` not named by a registered content hash: moved to
    ///   quarantine as unregistered/orphan blobs.
    ///
    /// Files are never deleted by recovery.
    pub fn recover(&mut self, registered: &[ContentHash]) -> CoreResult<BlobRecoveryReport> {
        let mut report = BlobRecoveryReport::default();
        let registered_hashes: BTreeSet<&ContentHash> = registered.iter().collect();
        let registered_names: BTreeSet<&str> = registered.iter().map(ContentHash::as_str).collect();

        for hash in &registered_hashes {
            let path = self.blob_path(hash);
            match hash_file_if_exists(&path)? {
                None => report.missing.push((*hash).clone()),
                Some((actual_hash, _)) if &actual_hash == *hash => {
                    report.verified.push((*hash).clone());
                }
                Some(_) => {
                    let quarantined = self.quarantine_file(&path, BLOB_DIR_NAME)?;
                    report.corrupt.push((*hash).clone());
                    report.quarantined_blobs.push(quarantined);
                }
            }
        }

        for path in list_files(&self.staging)? {
            let quarantined = self.quarantine_file(&path, STAGING_DIR_NAME)?;
            report.quarantined_staging.push(quarantined);
        }

        for path in list_files(&self.blobs)? {
            let registered_file = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| registered_names.contains(name));
            if registered_file {
                continue;
            }
            let quarantined = self.quarantine_file(&path, BLOB_DIR_NAME)?;
            report.quarantined_blobs.push(quarantined);
        }

        Ok(report)
    }

    fn blob_path(&self, content_hash: &ContentHash) -> PathBuf {
        self.blobs.join(content_hash.as_str())
    }

    fn stage_source(&self, source: &Path) -> CoreResult<StagedBlob> {
        let mut source_file =
            File::open(source).map_err(|error| io_error("open blob source", source, error))?;
        let metadata = source_file
            .metadata()
            .map_err(|error| io_error("read blob source metadata", source, error))?;
        if !metadata.is_file() {
            return Err(CoreError::invalid_input(format!(
                "blob source is not a regular file: {}",
                source.display()
            ))
            .with_stage("storage.blob"));
        }

        let (staged_path, mut staged_file) = self.create_staging_file()?;
        let mut hasher = Sha256::new();
        let mut byte_len: u64 = 0;
        let mut buffer = vec![0_u8; COPY_BUFFER_BYTES];
        loop {
            let read = source_file
                .read(&mut buffer)
                .map_err(|error| io_error("read blob source", source, error))?;
            if read == 0 {
                break;
            }
            staged_file
                .write_all(&buffer[..read])
                .map_err(|error| io_error("write staged blob", &staged_path, error))?;
            hasher.update(&buffer[..read]);
            byte_len = accumulate_len(byte_len, read, &staged_path)?;
        }
        staged_file
            .sync_all()
            .map_err(|error| io_error("flush staged blob", &staged_path, error))?;
        let digest = digest_hex(&hasher.finalize());
        let content_hash = ContentHash::new(digest).map_err(|error| {
            CoreError::new(
                ErrorCode::Internal,
                format!("sha256 digest was not accepted as a content hash: {error}"),
            )
            .with_stage("storage.blob")
        })?;
        drop(staged_file);
        Ok(StagedBlob {
            content_hash,
            byte_len,
            path: staged_path,
        })
    }

    fn create_staging_file(&self) -> CoreResult<(PathBuf, File)> {
        for _ in 0..MAX_STAGING_ATTEMPTS {
            let sequence = STAGING_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let file_name = format!("blob-{}-{sequence}.part", std::process::id());
            let path = self.staging.join(file_name);
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => return Ok((path, file)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(io_error("create staging file", &path, error)),
            }
        }
        Err(CoreError::new(
            ErrorCode::Io,
            "could not allocate a unique staging file name",
        )
        .with_stage("storage.blob"))
    }

    fn quarantine_file(&self, source: &Path, kind: &str) -> CoreResult<PathBuf> {
        let directory = self.quarantine.join(kind);
        fs::create_dir_all(&directory)
            .map_err(|error| io_error("create quarantine directory", &directory, error))?;
        let file_name = source.file_name().ok_or_else(|| {
            CoreError::new(
                ErrorCode::Io,
                format!(
                    "cannot quarantine a path without a file name: {}",
                    source.display()
                ),
            )
            .with_stage("storage.blob")
        })?;
        let mut sequence: u32 = 0;
        loop {
            let mut candidate_name = file_name.to_os_string();
            if sequence > 0 {
                candidate_name.push(format!(".{sequence}"));
            }
            let candidate = directory.join(&candidate_name);
            if !candidate.exists() {
                fs::rename(source, &candidate)
                    .map_err(|error| io_error("move file to quarantine", &candidate, error))?;
                return Ok(candidate);
            }
            sequence = sequence.checked_add(1).ok_or_else(|| {
                CoreError::new(ErrorCode::Io, "quarantine name sequence overflow")
                    .with_stage("storage.blob")
            })?;
        }
    }
}

impl BlobStore for FileBlobStore {
    fn staging_dir(&self) -> &Path {
        &self.staging
    }

    fn put_file(&mut self, source: &Path) -> CoreResult<CommittedBlob> {
        let staged = self.stage_source(source)?;
        let destination = self.blob_path(&staged.content_hash);
        match hash_file_if_exists(&destination)? {
            Some((existing_hash, _)) if existing_hash == staged.content_hash => {
                fs::remove_file(&staged.path).map_err(|error| {
                    io_error("remove duplicate staging file", &staged.path, error)
                })?;
                return Ok(CommittedBlob {
                    content_hash: staged.content_hash,
                    byte_len: staged.byte_len,
                    path: destination,
                });
            }
            Some(_) => {
                return Err(CoreError::new(
                    ErrorCode::BlobCorrupt,
                    format!(
                        "managed blob {} already exists with different bytes",
                        staged.content_hash.as_str()
                    ),
                )
                .with_stage("storage.blob"));
            }
            None => {}
        }

        fs::rename(&staged.path, &destination)
            .map_err(|error| io_error("publish staged blob", &destination, error))?;
        sync_directory(&self.blobs)?;
        sync_directory(&self.staging)?;
        Ok(CommittedBlob {
            content_hash: staged.content_hash,
            byte_len: staged.byte_len,
            path: destination,
        })
    }

    fn path_for(&self, content_hash: &ContentHash) -> CoreResult<PathBuf> {
        Ok(self.blob_path(content_hash))
    }

    fn validate(&self, content_hash: &ContentHash) -> CoreResult<bool> {
        Ok(matches!(
            self.inspect(content_hash)?,
            BlobState::Valid { .. }
        ))
    }

    fn list_blobs(&self) -> CoreResult<Vec<StoredBlob>> {
        let mut blobs = Vec::new();
        for path in list_files(&self.blobs)? {
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let Ok(content_hash) = ContentHash::new(name) else {
                continue;
            };
            let metadata = path
                .metadata()
                .map_err(|error| io_error("read managed blob metadata", &path, error))?;
            blobs.push(StoredBlob {
                content_hash,
                byte_len: metadata.len(),
            });
        }
        blobs.sort_by(|left, right| left.content_hash.cmp(&right.content_hash));
        Ok(blobs)
    }

    fn delete_blob(&mut self, content_hash: &ContentHash) -> CoreResult<bool> {
        let path = self.blob_path(content_hash);
        match fs::remove_file(&path) {
            Ok(()) => {
                sync_directory(&self.blobs)?;
                Ok(true)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(io_error("delete managed blob", &path, error)),
        }
    }
}

/// Result of inspecting one managed blob.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlobState {
    Missing,
    Valid {
        byte_len: u64,
    },
    Corrupt {
        actual_hash: ContentHash,
        actual_byte_len: u64,
    },
}

/// Summary of the startup recovery pass. Every moved file is preserved under
/// the store's quarantine directory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BlobRecoveryReport {
    pub verified: Vec<ContentHash>,
    pub missing: Vec<ContentHash>,
    pub corrupt: Vec<ContentHash>,
    pub quarantined_blobs: Vec<PathBuf>,
    pub quarantined_staging: Vec<PathBuf>,
}

struct StagedBlob {
    content_hash: ContentHash,
    byte_len: u64,
    path: PathBuf,
}

fn hash_file_if_exists(path: &Path) -> CoreResult<Option<(ContentHash, u64)>> {
    match File::open(path) {
        Ok(file) => hash_reader(file, path).map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error("open managed blob", path, error)),
    }
}

fn hash_reader(mut file: File, path: &Path) -> CoreResult<(ContentHash, u64)> {
    let mut hasher = Sha256::new();
    let mut byte_len: u64 = 0;
    let mut buffer = vec![0_u8; COPY_BUFFER_BYTES];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| io_error("read managed blob", path, error))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        byte_len = accumulate_len(byte_len, read, path)?;
    }
    let digest = digest_hex(&hasher.finalize());
    let content_hash = ContentHash::new(digest).map_err(|error| {
        CoreError::new(
            ErrorCode::Internal,
            format!("sha256 digest was not accepted as a content hash: {error}"),
        )
        .with_stage("storage.blob")
    })?;
    Ok((content_hash, byte_len))
}

fn digest_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        for nibble in [byte >> 4, byte & 0x0f] {
            let character = HEX.get(usize::from(nibble)).copied().unwrap_or(b'0');
            output.push(char::from(character));
        }
    }
    output
}

fn accumulate_len(total: u64, read: usize, path: &Path) -> CoreResult<u64> {
    let read = u64::try_from(read).map_err(|_| {
        CoreError::new(ErrorCode::Io, "read chunk size exceeds u64").with_stage("storage.blob")
    })?;
    total.checked_add(read).ok_or_else(|| {
        CoreError::new(
            ErrorCode::Io,
            format!("blob size overflow while processing {}", path.display()),
        )
        .with_stage("storage.blob")
    })
}

fn list_files(directory: &Path) -> CoreResult<Vec<PathBuf>> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(io_error("read blob directory", directory, error)),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|error| io_error("read blob directory entry", directory, error))?;
        let path = entry.path();
        if path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(unix)]
fn sync_directory(path: &Path) -> CoreResult<()> {
    let directory =
        File::open(path).map_err(|error| io_error("open directory for sync", path, error))?;
    directory
        .sync_all()
        .map_err(|error| io_error("sync directory", path, error))
}

#[cfg(not(unix))]
fn sync_directory(_path: &Path) -> CoreResult<()> {
    // Windows does not expose a portable directory fsync; the file itself is
    // flushed before the rename and the workspace host keeps a single writer.
    Ok(())
}

fn io_error(operation: &'static str, path: &Path, error: io::Error) -> CoreError {
    CoreError::new(
        ErrorCode::Io,
        format!("{operation} failed for {}: {error}", path.display()),
    )
    .with_stage("storage.blob")
}

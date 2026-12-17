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
//! 3. write an intent record into `journal/`;
//! 4. atomically rename it to `blobs/<sha256>` (both directories live under the
//!    same root, so no cross-volume copy happens);
//! 5. write a commit marker, flush the affected directories and remove both
//!    journal records.
//!
//! A crash before the rename leaves an intent and a staging file; a crash
//! after the rename but before intent cleanup leaves a valid blob plus intent
//! or commit marker. [`FileBlobStore::recover`] completes the journal cleanup
//! when the content address is valid and moves interrupted or malformed files
//! into `quarantine/` instead of deleting them. [`FileBlobStore`] never
//! overwrites a managed blob whose bytes do not match its content address.
//! Verified committed blobs can be exported with [`FileBlobStore::backup_to`]
//! and restored with [`FileBlobStore::restore_from`].

use autov_contracts::content::{ContentHash, StoredBlob};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::{BlobStore, CommittedBlob};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const BLOB_DIR_NAME: &str = "blobs";
/// Directory used for in-progress uploads. Leftovers are quarantine candidates.
pub const STAGING_DIR_NAME: &str = "staging";
/// Directory that receives unregistered, abandoned or corrupt files.
pub const QUARANTINE_DIR_NAME: &str = "quarantine";
/// Directory holding in-progress publish intents and commit markers.
pub const JOURNAL_DIR_NAME: &str = "journal";

const COPY_BUFFER_BYTES: usize = 64 * 1024;
const MAX_STAGING_ATTEMPTS: u64 = 4096;
const JOURNAL_SCHEMA_VERSION: u32 = 1;
const INTENT_SUFFIX: &str = ".intent.json";
const COMMIT_SUFFIX: &str = ".commit.json";
const BACKUP_MANIFEST_FILE: &str = "manifest.json";

static STAGING_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static JOURNAL_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// One verified managed blob.
#[derive(Debug)]
pub struct FileBlobStore {
    root: PathBuf,
    blobs: PathBuf,
    staging: PathBuf,
    quarantine: PathBuf,
    journal: PathBuf,
    #[cfg(test)]
    fail_after_bytes: Option<u64>,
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
        let journal = root.join(JOURNAL_DIR_NAME);
        for directory in [&blobs, &staging, &journal] {
            fs::create_dir_all(directory)
                .map_err(|error| io_error("create blob store directory", directory, error))?;
        }
        Ok(Self {
            root: root.to_path_buf(),
            blobs,
            staging,
            quarantine,
            journal,
            #[cfg(test)]
            fail_after_bytes: None,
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

    /// Directory holding publish intent and commit journal records.
    pub fn journal_dir(&self) -> &Path {
        &self.journal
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
    /// * Journal intent/commit records: cleared when the destination blob is
    ///   valid; interrupted or malformed records and their staging are
    ///   quarantined otherwise.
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

        self.recover_journal(&mut report)?;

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

    fn begin_publish(&self, staged: &StagedBlob) -> CoreResult<JournalPaths> {
        let token = self.next_journal_token(&staged.content_hash);
        let intent = self.journal.join(format!("{token}{INTENT_SUFFIX}"));
        let commit = self.journal.join(format!("{token}{COMMIT_SUFFIX}"));
        let record = self.journal_record(staged)?;
        self.write_journal_file(&intent, &record)?;
        Ok(JournalPaths { intent, commit })
    }

    fn write_commit_marker(&self, paths: &JournalPaths, staged: &StagedBlob) -> CoreResult<()> {
        let record = self.journal_record(staged)?;
        self.write_journal_file(&paths.commit, &record)
    }

    fn finish_publish(&self, paths: &JournalPaths) -> CoreResult<()> {
        for path in [&paths.intent, &paths.commit] {
            match fs::remove_file(path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(io_error("remove blob journal record", path, error));
                }
            }
        }
        sync_directory(&self.journal)?;
        Ok(())
    }

    fn next_journal_token(&self, content_hash: &ContentHash) -> String {
        let sequence = JOURNAL_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        format!(
            "{}-{}-{sequence}",
            &content_hash.as_str()[..16],
            std::process::id()
        )
    }

    fn journal_record(&self, staged: &StagedBlob) -> CoreResult<BlobJournalRecord> {
        let staging_file = staged
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::Io,
                    "staged blob has no usable file name for the journal",
                )
                .with_stage("storage.blob")
            })?;
        Ok(BlobJournalRecord {
            schema_version: JOURNAL_SCHEMA_VERSION,
            content_hash: staged.content_hash.clone(),
            byte_len: staged.byte_len,
            staging_file: staging_file.to_owned(),
            recorded_at_ms: now_ms(),
        })
    }

    fn write_journal_file(&self, path: &Path, record: &BlobJournalRecord) -> CoreResult<()> {
        let bytes = serde_json::to_vec(record).map_err(|error| {
            CoreError::new(
                ErrorCode::Internal,
                format!("could not encode blob journal record: {error}"),
            )
            .with_stage("storage.blob")
        })?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|error| io_error("create blob journal record", path, error))?;
        file.write_all(&bytes)
            .map_err(|error| io_error("write blob journal record", path, error))?;
        file.sync_all()
            .map_err(|error| io_error("flush blob journal record", path, error))?;
        sync_directory(&self.journal)?;
        Ok(())
    }

    fn read_journal_record(&self, path: &Path) -> CoreResult<BlobJournalRecord> {
        let bytes =
            fs::read(path).map_err(|error| io_error("read blob journal record", path, error))?;
        let record: BlobJournalRecord = serde_json::from_slice(&bytes).map_err(|error| {
            CoreError::new(
                ErrorCode::ValidationFailed,
                format!("invalid blob journal record {}: {error}", path.display()),
            )
            .with_stage("storage.blob")
        })?;
        if record.schema_version != JOURNAL_SCHEMA_VERSION {
            return Err(CoreError::new(
                ErrorCode::ValidationFailed,
                format!(
                    "unsupported blob journal schema version in {}",
                    path.display()
                ),
            )
            .with_stage("storage.blob"));
        }
        if record.recorded_at_ms <= 0 {
            return Err(CoreError::new(
                ErrorCode::ValidationFailed,
                format!(
                    "blob journal record {} has an invalid timestamp",
                    path.display()
                ),
            )
            .with_stage("storage.blob"));
        }
        let staging_path = Path::new(&record.staging_file);
        if staging_path.components().count() != 1 || staging_path.file_name().is_none() {
            return Err(CoreError::new(
                ErrorCode::ValidationFailed,
                format!(
                    "blob journal record {} has an invalid staging file",
                    path.display()
                ),
            )
            .with_stage("storage.blob"));
        }
        Ok(record)
    }

    fn recover_journal(&mut self, report: &mut BlobRecoveryReport) -> CoreResult<()> {
        let mut intents = BTreeMap::new();
        let mut commits = BTreeMap::new();
        for path in list_files(&self.journal)? {
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                let quarantined = self.quarantine_file(&path, JOURNAL_DIR_NAME)?;
                report.quarantined_journal.push(quarantined);
                continue;
            };
            if let Some(token) = name.strip_suffix(INTENT_SUFFIX) {
                intents.insert(token.to_owned(), path);
            } else if let Some(token) = name.strip_suffix(COMMIT_SUFFIX) {
                commits.insert(token.to_owned(), path);
            } else {
                let quarantined = self.quarantine_file(&path, JOURNAL_DIR_NAME)?;
                report.quarantined_journal.push(quarantined);
            }
        }
        let mut changed = false;
        for (token, commit_path) in commits {
            let intent_path = intents.get(&token).cloned();
            let record = match self.read_journal_record(&commit_path) {
                Ok(record) => record,
                Err(_) => {
                    let quarantined = self.quarantine_file(&commit_path, JOURNAL_DIR_NAME)?;
                    report.quarantined_journal.push(quarantined);
                    changed = true;
                    continue;
                }
            };
            let blob_valid = matches!(
                self.inspect(&record.content_hash)?,
                BlobState::Valid { byte_len } if byte_len == record.byte_len
            );
            if blob_valid {
                match fs::remove_file(&commit_path) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => {
                        return Err(io_error(
                            "remove completed blob commit marker",
                            &commit_path,
                            error,
                        ));
                    }
                }
                report.cleared_commits.push(commit_path);
                if let Some(intent_path) = intent_path {
                    match fs::remove_file(&intent_path) {
                        Ok(()) => {}
                        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                        Err(error) => {
                            return Err(io_error(
                                "remove completed blob intent",
                                &intent_path,
                                error,
                            ));
                        }
                    }
                    intents.remove(&token);
                    report.completed_intents.push(intent_path);
                }
                changed = true;
            } else {
                let quarantined = self.quarantine_file(&commit_path, JOURNAL_DIR_NAME)?;
                report.quarantined_commits.push(quarantined);
                if let Some(intent_path) = intent_path {
                    intents.remove(&token);
                    let quarantined = self.quarantine_file(&intent_path, JOURNAL_DIR_NAME)?;
                    report.quarantined_intents.push(quarantined);
                }
                let staging_path = self.staging.join(&record.staging_file);
                if staging_path.exists() {
                    let quarantined = self.quarantine_file(&staging_path, STAGING_DIR_NAME)?;
                    report.quarantined_staging.push(quarantined);
                }
                changed = true;
            }
        }
        for (_, intent_path) in intents {
            let record = match self.read_journal_record(&intent_path) {
                Ok(record) => record,
                Err(_) => {
                    let quarantined = self.quarantine_file(&intent_path, JOURNAL_DIR_NAME)?;
                    report.quarantined_journal.push(quarantined);
                    changed = true;
                    continue;
                }
            };
            let blob_valid = matches!(
                self.inspect(&record.content_hash)?,
                BlobState::Valid { byte_len } if byte_len == record.byte_len
            );
            if blob_valid {
                match fs::remove_file(&intent_path) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => {
                        return Err(io_error(
                            "remove completed blob intent",
                            &intent_path,
                            error,
                        ));
                    }
                }
                report.completed_intents.push(intent_path);
                changed = true;
            } else {
                let staging_path = self.staging.join(&record.staging_file);
                if staging_path.exists() {
                    let quarantined = self.quarantine_file(&staging_path, STAGING_DIR_NAME)?;
                    report.quarantined_staging.push(quarantined);
                }
                let quarantined = self.quarantine_file(&intent_path, JOURNAL_DIR_NAME)?;
                report.quarantined_intents.push(quarantined);
                changed = true;
            }
        }
        if changed {
            sync_directory(&self.journal)?;
        }
        Ok(())
    }

    /// Verifies every committed blob and writes a self-describing backup.
    /// The backup includes a manifest-hashed blob list; staging and in-progress
    /// journal entries must be recovered first so a backup does not mix
    /// unfinished publishes into committed content.
    pub fn backup_to(&self, destination: &Path) -> CoreResult<BlobBackupReport> {
        if !list_files(&self.journal)?.is_empty() {
            return Err(CoreError::new(
                ErrorCode::ValidationFailed,
                "blob store has pending publish journal entries; recover before backup",
            )
            .with_stage("storage.blob"));
        }
        if destination.exists() {
            return Err(CoreError::new(
                ErrorCode::AlreadyExists,
                format!(
                    "backup destination already exists: {}",
                    destination.display()
                ),
            )
            .with_stage("storage.blob"));
        }
        let blobs = BlobStore::list_blobs(self)?;
        let mut total_bytes = 0_u64;
        for blob in &blobs {
            match hash_file_if_exists(&self.blob_path(&blob.content_hash))? {
                Some((actual_hash, actual_len))
                    if actual_hash == blob.content_hash && actual_len == blob.byte_len =>
                {
                    total_bytes = total_bytes.checked_add(blob.byte_len).ok_or_else(|| {
                        CoreError::new(ErrorCode::Io, "backup byte count overflow")
                            .with_stage("storage.blob")
                    })?;
                }
                Some(_) => {
                    return Err(CoreError::new(
                        ErrorCode::BlobCorrupt,
                        format!(
                            "managed blob {} is corrupt and cannot be backed up",
                            blob.content_hash.as_str()
                        ),
                    )
                    .with_stage("storage.blob"));
                }
                None => {
                    return Err(CoreError::new(
                        ErrorCode::BlobMissing,
                        format!(
                            "managed blob {} is missing and cannot be backed up",
                            blob.content_hash.as_str()
                        ),
                    )
                    .with_stage("storage.blob"));
                }
            }
        }
        let created_at_ms = now_ms();
        let body = BlobBackupBody {
            schema_version: 1,
            created_at_ms,
            blobs,
        };
        let manifest_hash = backup_manifest_hash(&body)?;
        let manifest = BlobBackupManifest {
            body,
            manifest_hash: manifest_hash.clone(),
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(|error| {
            CoreError::new(
                ErrorCode::Internal,
                format!("could not encode blob backup manifest: {error}"),
            )
            .with_stage("storage.blob")
        })?;
        let result = (|| -> CoreResult<()> {
            fs::create_dir_all(destination)
                .map_err(|error| io_error("create blob backup destination", destination, error))?;
            let backup_blobs = destination.join(BLOB_DIR_NAME);
            fs::create_dir(&backup_blobs).map_err(|error| {
                io_error("create blob backup data directory", &backup_blobs, error)
            })?;
            for blob in &manifest.body.blobs {
                let source = self.blob_path(&blob.content_hash);
                let target = backup_blobs.join(blob.content_hash.as_str());
                fs::copy(&source, &target)
                    .map_err(|error| io_error("copy blob into backup", &target, error))?;
                match hash_file_if_exists(&target)? {
                    Some((actual_hash, actual_len))
                        if actual_hash == blob.content_hash && actual_len == blob.byte_len => {}
                    Some(_) => {
                        return Err(CoreError::new(
                            ErrorCode::BlobCorrupt,
                            format!("backup copy {} is corrupt", blob.content_hash.as_str()),
                        )
                        .with_stage("storage.blob"));
                    }
                    None => {
                        return Err(CoreError::new(
                            ErrorCode::BlobMissing,
                            format!("backup copy {} is missing", blob.content_hash.as_str()),
                        )
                        .with_stage("storage.blob"));
                    }
                }
            }
            let manifest_path = destination.join(BACKUP_MANIFEST_FILE);
            let temporary_path = destination.join(format!("{BACKUP_MANIFEST_FILE}.tmp"));
            {
                let mut file = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&temporary_path)
                    .map_err(|error| {
                        io_error("create blob backup manifest", &temporary_path, error)
                    })?;
                file.write_all(&manifest_bytes).map_err(|error| {
                    io_error("write blob backup manifest", &temporary_path, error)
                })?;
                file.sync_all().map_err(|error| {
                    io_error("flush blob backup manifest", &temporary_path, error)
                })?;
            }
            sync_directory(destination)?;
            fs::rename(&temporary_path, &manifest_path)
                .map_err(|error| io_error("publish blob backup manifest", &manifest_path, error))?;
            sync_directory(destination)?;
            Ok(())
        })();
        if let Err(error) = result {
            let _ = fs::remove_dir_all(destination);
            return Err(error);
        }
        Ok(BlobBackupReport {
            destination: destination.to_path_buf(),
            blob_count: manifest.body.blobs.len(),
            total_bytes,
            manifest_hash,
        })
    }

    /// Restores all blobs from a verified backup into a managed store. Source
    /// blobs and the manifest are checked before any destination write.
    pub fn restore_from(backup: &Path, destination: &Path) -> CoreResult<BlobRestoreReport> {
        let manifest_path = backup.join(BACKUP_MANIFEST_FILE);
        let manifest_bytes = fs::read(&manifest_path)
            .map_err(|error| io_error("read blob backup manifest", &manifest_path, error))?;
        let manifest: BlobBackupManifest =
            serde_json::from_slice(&manifest_bytes).map_err(|error| {
                CoreError::new(
                    ErrorCode::ValidationFailed,
                    format!(
                        "invalid blob backup manifest {}: {error}",
                        manifest_path.display()
                    ),
                )
                .with_stage("storage.blob")
            })?;
        if manifest.body.schema_version != 1 {
            return Err(CoreError::new(
                ErrorCode::UnsupportedSchemaVersion,
                "unsupported blob backup schema version",
            )
            .with_stage("storage.blob"));
        }
        let expected_manifest_hash = backup_manifest_hash(&manifest.body)?;
        if expected_manifest_hash != manifest.manifest_hash {
            return Err(CoreError::new(
                ErrorCode::BlobCorrupt,
                "blob backup manifest hash does not match its content",
            )
            .with_stage("storage.blob"));
        }
        if manifest
            .body
            .blobs
            .windows(2)
            .any(|pair| pair[0].content_hash >= pair[1].content_hash)
        {
            return Err(CoreError::new(
                ErrorCode::ValidationFailed,
                "blob backup manifest blobs must be sorted and unique",
            )
            .with_stage("storage.blob"));
        }
        let backup_blobs = backup.join(BLOB_DIR_NAME);
        for blob in &manifest.body.blobs {
            let path = backup_blobs.join(blob.content_hash.as_str());
            match hash_file_if_exists(&path)? {
                Some((actual_hash, actual_len))
                    if actual_hash == blob.content_hash && actual_len == blob.byte_len => {}
                Some(_) => {
                    return Err(CoreError::new(
                        ErrorCode::BlobCorrupt,
                        format!("backup blob {} is corrupt", blob.content_hash.as_str()),
                    )
                    .with_stage("storage.blob"));
                }
                None => {
                    return Err(CoreError::new(
                        ErrorCode::BlobMissing,
                        format!("backup blob {} is missing", blob.content_hash.as_str()),
                    )
                    .with_stage("storage.blob"));
                }
            }
        }
        let mut store = FileBlobStore::open(destination)?;
        let mut restored = Vec::new();
        let mut total_bytes = 0_u64;
        for blob in &manifest.body.blobs {
            let source = backup_blobs.join(blob.content_hash.as_str());
            let committed = store.put_file(&source)?;
            if committed.content_hash != blob.content_hash || committed.byte_len != blob.byte_len {
                return Err(CoreError::new(
                    ErrorCode::BlobCorrupt,
                    format!(
                        "restored blob {} does not match its backup manifest",
                        blob.content_hash.as_str()
                    ),
                )
                .with_stage("storage.blob"));
            }
            total_bytes = total_bytes.checked_add(committed.byte_len).ok_or_else(|| {
                CoreError::new(ErrorCode::Io, "restore byte count overflow")
                    .with_stage("storage.blob")
            })?;
            restored.push(StoredBlob {
                content_hash: committed.content_hash,
                byte_len: committed.byte_len,
            });
        }
        Ok(BlobRestoreReport {
            blobs: restored,
            total_bytes,
            manifest_hash: manifest.manifest_hash,
        })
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
            #[cfg(test)]
            if self.fail_after_bytes.is_some_and(|limit| byte_len > limit) {
                return Err(CoreError::new(
                    ErrorCode::Io,
                    "simulated storage exhaustion while staging a blob",
                )
                .with_stage("storage.blob"));
            }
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

        let journal = self.begin_publish(&staged)?;
        if let Err(error) = fs::rename(&staged.path, &destination) {
            let _ = fs::remove_file(&journal.intent);
            return Err(io_error("publish staged blob", &destination, error));
        }
        sync_directory(&self.blobs)?;
        sync_directory(&self.staging)?;
        self.write_commit_marker(&journal, &staged)?;
        self.finish_publish(&journal)?;
        Ok(CommittedBlob {
            content_hash: staged.content_hash,
            byte_len: staged.byte_len,
            path: destination,
        })
    }

    fn path_for(&self, content_hash: &ContentHash) -> CoreResult<PathBuf> {
        Ok(self.blob_path(content_hash))
    }

    fn read(&self, content_hash: &ContentHash, max_bytes: u64) -> CoreResult<Vec<u8>> {
        let path = self.blob_path(content_hash);
        let metadata = match fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(CoreError::new(
                    ErrorCode::BlobMissing,
                    format!("managed blob {} is missing", content_hash.as_str()),
                )
                .with_stage("storage.blob"));
            }
            Err(error) => return Err(io_error("read managed blob metadata", &path, error)),
        };
        if metadata.len() > max_bytes {
            return Err(CoreError::new(
                ErrorCode::ValidationFailed,
                format!(
                    "managed blob {} exceeds the {max_bytes} byte read limit",
                    content_hash.as_str()
                ),
            )
            .with_stage("storage.blob"));
        }
        let bytes = fs::read(&path).map_err(|error| io_error("read managed blob", &path, error))?;
        if ContentHash::from_bytes(&bytes) != *content_hash {
            return Err(CoreError::new(
                ErrorCode::BlobCorrupt,
                format!(
                    "managed blob {} bytes do not match their content address",
                    content_hash.as_str()
                ),
            )
            .with_stage("storage.blob"));
        }
        Ok(bytes)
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
    pub completed_intents: Vec<PathBuf>,
    pub cleared_commits: Vec<PathBuf>,
    pub quarantined_intents: Vec<PathBuf>,
    pub quarantined_commits: Vec<PathBuf>,
    pub quarantined_journal: Vec<PathBuf>,
}

struct StagedBlob {
    content_hash: ContentHash,
    byte_len: u64,
    path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BlobJournalRecord {
    schema_version: u32,
    content_hash: ContentHash,
    byte_len: u64,
    staging_file: String,
    recorded_at_ms: i64,
}

struct JournalPaths {
    intent: PathBuf,
    commit: PathBuf,
}

/// Result of verifying and copying all committed blobs to a backup directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobBackupReport {
    pub destination: PathBuf,
    pub blob_count: usize,
    pub total_bytes: u64,
    pub manifest_hash: ContentHash,
}

/// Result of restoring a verified blob backup into a managed store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobRestoreReport {
    pub blobs: Vec<StoredBlob>,
    pub total_bytes: u64,
    pub manifest_hash: ContentHash,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BlobBackupBody {
    schema_version: u32,
    created_at_ms: i64,
    blobs: Vec<StoredBlob>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BlobBackupManifest {
    body: BlobBackupBody,
    manifest_hash: ContentHash,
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

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn backup_manifest_hash(body: &BlobBackupBody) -> CoreResult<ContentHash> {
    let bytes = serde_json::to_vec(body).map_err(|error| {
        CoreError::new(
            ErrorCode::Internal,
            format!("could not encode blob backup body: {error}"),
        )
        .with_stage("storage.blob")
    })?;
    Ok(ContentHash::from_bytes(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let root =
            std::env::temp_dir().join(format!("autov-{label}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&root).expect("create test directory");
        root
    }

    fn source_file(root: &Path, bytes: &[u8]) -> PathBuf {
        fs::create_dir_all(root).expect("create source directory");
        let path = root.join("source.bin");
        fs::write(&path, bytes).expect("write source");
        path
    }

    #[test]
    fn recovery_clears_commit_marker_and_keeps_published_blob() {
        let root = temp_root("blob-journal-commit");
        let source = source_file(&root.join("source"), b"committed after marker");
        let mut store = FileBlobStore::open(root.join("store")).expect("blob store");
        let staged = store.stage_source(&source).expect("stage");
        let journal = store.begin_publish(&staged).expect("intent");
        fs::rename(&staged.path, store.blob_path(&staged.content_hash)).expect("publish");
        store
            .write_commit_marker(&journal, &staged)
            .expect("commit marker");
        let report = store
            .recover(std::slice::from_ref(&staged.content_hash))
            .expect("recover");
        assert_eq!(report.verified, vec![staged.content_hash.clone()]);
        assert_eq!(report.cleared_commits.len(), 1);
        assert_eq!(report.completed_intents.len(), 1);
        assert!(list_files(store.journal_dir()).expect("journal").is_empty());
        assert!(list_files(store.staging_dir()).expect("staging").is_empty());
        assert!(store.validate(&staged.content_hash).expect("validate"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn recovery_clears_intent_when_rename_completed_before_commit() {
        let root = temp_root("blob-journal-published");
        let source = source_file(&root.join("source"), b"published before intent cleanup");
        let mut store = FileBlobStore::open(root.join("store")).expect("blob store");
        let staged = store.stage_source(&source).expect("stage");
        let journal = store.begin_publish(&staged).expect("intent");
        fs::rename(&staged.path, store.blob_path(&staged.content_hash)).expect("publish");
        let report = store
            .recover(std::slice::from_ref(&staged.content_hash))
            .expect("recover");
        assert_eq!(report.verified, vec![staged.content_hash.clone()]);
        assert!(report.cleared_commits.is_empty());
        assert_eq!(report.completed_intents.len(), 1);
        assert!(!journal.intent.exists());
        assert!(!journal.commit.exists());
        assert!(store.validate(&staged.content_hash).expect("validate"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn recovery_quarantines_intent_and_staging_before_publish() {
        let root = temp_root("blob-journal-unpublished");
        let source = source_file(&root.join("source"), b"never published");
        let mut store = FileBlobStore::open(root.join("store")).expect("blob store");
        let staged = store.stage_source(&source).expect("stage");
        let _journal = store.begin_publish(&staged).expect("intent");
        let report = store.recover(&[]).expect("recover");
        assert_eq!(report.quarantined_intents.len(), 1);
        assert_eq!(report.quarantined_staging.len(), 1);
        assert!(list_files(store.journal_dir()).expect("journal").is_empty());
        assert!(list_files(store.staging_dir()).expect("staging").is_empty());
        assert!(!store.exists(&staged.content_hash));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn storage_exhaustion_does_not_publish_a_blob() {
        let root = temp_root("blob-storage-exhaustion");
        let source = source_file(&root.join("source"), b"more bytes than the injected limit");
        let mut store = FileBlobStore::open(root.join("store")).expect("blob store");
        store.fail_after_bytes = Some(4);
        let error = store
            .put_file(&source)
            .expect_err("injected storage exhaustion must fail");
        assert_eq!(error.code, ErrorCode::Io);
        store.fail_after_bytes = None;
        let report = store.recover(&[]).expect("recover");
        assert!(!report.quarantined_staging.is_empty());
        assert!(list_files(store.blobs_dir()).expect("blobs").is_empty());
        assert!(list_files(store.staging_dir()).expect("staging").is_empty());
        let _ = fs::remove_dir_all(root);
    }
}

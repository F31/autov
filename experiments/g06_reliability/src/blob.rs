//! Blob staging, atomic rename and crash-consistent DB registration slice.
//!
//! This is an isolated experiment protocol, not the production Blob store. It
//! verifies SHA-256 content hashes, stages files on the same volume as the
//! managed Blob store, atomically renames them into place, then registers the
//! artifact and marks the intent committed in one SQLite transaction.
//! [`recover_blob_store`] is the startup recovery pass: unregistered files and
//! abandoned staging files are quarantined instead of silently deleted, and
//! registered artifacts with missing or mismatched bytes are reported damaged.

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const STAGING_DIR_NAME: &str = "staging";
const BLOB_DIR_NAME: &str = "blobs";
const QUARANTINE_DIR_NAME: &str = "quarantine";
const STAGING_SUFFIX: &str = ".part";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedBlob {
    pub hash: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtifactDamage {
    Missing,
    HashMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamagedArtifact {
    pub artifact_id: String,
    pub reason: ArtifactDamage,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecoveryReport {
    pub verified_artifacts: Vec<String>,
    pub damaged_artifacts: Vec<DamagedArtifact>,
    pub abandoned_intents: Vec<String>,
    pub quarantined_staging: Vec<PathBuf>,
    pub quarantined_blobs: Vec<PathBuf>,
}

#[derive(Debug)]
pub enum BlobError {
    Io {
        operation: &'static str,
        path: PathBuf,
        source: io::Error,
    },
    Sqlite(rusqlite::Error),
    InvalidInput(&'static str),
    HashMismatch {
        expected: String,
        actual: String,
    },
    MissingBlob {
        hash: String,
    },
    ExistingBlobMismatch {
        hash: String,
    },
    StagingStillPresent {
        hash: String,
    },
    IntentNotFound {
        artifact_id: String,
    },
    IntentNotStaged {
        artifact_id: String,
    },
    ArtifactAlreadyRegistered {
        artifact_id: String,
    },
}

impl fmt::Display for BlobError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io {
                operation,
                path,
                source,
            } => write!(
                formatter,
                "{operation} failed for {}: {source}",
                path.display()
            ),
            Self::Sqlite(error) => write!(formatter, "sqlite error: {error}"),
            Self::InvalidInput(field) => write!(formatter, "invalid input: {field}"),
            Self::HashMismatch { expected, actual } => {
                write!(
                    formatter,
                    "hash mismatch: expected {expected}, got {actual}"
                )
            }
            Self::MissingBlob { hash } => write!(formatter, "installed blob is missing: {hash}"),
            Self::ExistingBlobMismatch { hash } => {
                write!(formatter, "existing blob has different content: {hash}")
            }
            Self::StagingStillPresent { hash } => {
                write!(formatter, "staging file still exists for {hash}")
            }
            Self::IntentNotFound { artifact_id } => {
                write!(
                    formatter,
                    "blob intent not found for artifact {artifact_id}"
                )
            }
            Self::IntentNotStaged { artifact_id } => {
                write!(
                    formatter,
                    "blob intent is not staged for artifact {artifact_id}"
                )
            }
            Self::ArtifactAlreadyRegistered { artifact_id } => {
                write!(formatter, "artifact already registered: {artifact_id}")
            }
        }
    }
}

impl std::error::Error for BlobError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Sqlite(error) => Some(error),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for BlobError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sqlite(value)
    }
}

/// Creates the blob intent/artifact tables used by this slice.
pub fn initialize_blob_schema(connection: &Connection) -> rusqlite::Result<()> {
    connection.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS blob_intents (
            artifact_id TEXT PRIMARY KEY,
            blob_hash TEXT NOT NULL CHECK (length(blob_hash) = 64),
            state TEXT NOT NULL CHECK (state IN ('staged', 'committed', 'aborted', 'orphaned')),
            created_at_ms INTEGER NOT NULL CHECK (created_at_ms >= 0)
        );

        CREATE TABLE IF NOT EXISTS artifacts (
            artifact_id TEXT PRIMARY KEY,
            blob_hash TEXT NOT NULL CHECK (length(blob_hash) = 64),
            state TEXT NOT NULL CHECK (state IN ('ready', 'damaged')),
            registered_at_ms INTEGER NOT NULL CHECK (registered_at_ms >= 0)
        );
        ",
    )
}

/// Lowercase SHA-256 hex digest of `content`.
pub fn blob_hash(content: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content);
    digest_to_hex(&hasher.finalize())
}

pub fn blob_staging_dir(workspace_dir: &Path) -> PathBuf {
    state_dir(workspace_dir).join(STAGING_DIR_NAME)
}

pub fn blob_store_dir(workspace_dir: &Path) -> PathBuf {
    state_dir(workspace_dir).join(BLOB_DIR_NAME)
}

pub fn blob_quarantine_dir(workspace_dir: &Path) -> PathBuf {
    state_dir(workspace_dir).join(QUARANTINE_DIR_NAME)
}

pub fn staged_blob_path(workspace_dir: &Path, hash: &str) -> PathBuf {
    blob_staging_dir(workspace_dir).join(staging_file_name(hash))
}

pub fn installed_blob_path(workspace_dir: &Path, hash: &str) -> PathBuf {
    blob_store_dir(workspace_dir).join(hash)
}

/// Writes `content` to the staging directory and flushes it before returning.
pub fn stage_blob(workspace_dir: &Path, content: &[u8]) -> Result<StagedBlob, BlobError> {
    let hash = blob_hash(content);
    let staging_dir = blob_staging_dir(workspace_dir);
    fs::create_dir_all(&staging_dir).map_err(|source| BlobError::Io {
        operation: "create staging directory",
        path: staging_dir.clone(),
        source,
    })?;
    let path = staging_dir.join(staging_file_name(&hash));
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)
        .map_err(|source| BlobError::Io {
            operation: "create staging file",
            path: path.clone(),
            source,
        })?;
    file.write_all(content).map_err(|source| BlobError::Io {
        operation: "write staging file",
        path: path.clone(),
        source,
    })?;
    file.sync_all().map_err(|source| BlobError::Io {
        operation: "sync staging file",
        path: path.clone(),
        source,
    })?;
    Ok(StagedBlob { hash, path })
}

/// Records an intent in SQLite after verifying the staged file hash.
///
/// The caller must hold the workspace host lock. This transaction is durable
/// before the rename starts, so a crash after the rename leaves a detectable
/// `staged` intent with an unregistered final Blob.
pub fn record_blob_intent(
    connection: &mut Connection,
    staged: &StagedBlob,
    artifact_id: &str,
    now_ms: u64,
) -> Result<(), BlobError> {
    validate_artifact_id(artifact_id)?;
    let actual_hash = file_hash(&staged.path)?;
    if actual_hash != staged.hash {
        return Err(BlobError::HashMismatch {
            expected: staged.hash.clone(),
            actual: actual_hash,
        });
    }
    let now_ms = i64::try_from(now_ms).map_err(|_| BlobError::InvalidInput("now_ms"))?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    transaction.execute(
        "INSERT INTO blob_intents (artifact_id, blob_hash, state, created_at_ms)
         VALUES (?1, ?2, 'staged', ?3)",
        params![artifact_id, staged.hash, now_ms],
    )?;
    transaction.commit()?;
    Ok(())
}

/// Atomically moves a staged file into the content-addressed Blob store.
///
/// If the destination already exists with the same hash the call is
/// idempotent; if it exists with different bytes the call refuses to overwrite
/// evidence.
pub fn install_staged_blob(
    workspace_dir: &Path,
    staged: &StagedBlob,
) -> Result<PathBuf, BlobError> {
    let staged_hash = file_hash(&staged.path)?;
    if staged_hash != staged.hash {
        return Err(BlobError::HashMismatch {
            expected: staged.hash.clone(),
            actual: staged_hash,
        });
    }
    let store_dir = blob_store_dir(workspace_dir);
    fs::create_dir_all(&store_dir).map_err(|source| BlobError::Io {
        operation: "create blob directory",
        path: store_dir.clone(),
        source,
    })?;
    let final_path = store_dir.join(&staged.hash);
    match file_hash_if_exists(&final_path)? {
        Some(existing) if existing == staged.hash => {
            fs::remove_file(&staged.path).map_err(|source| BlobError::Io {
                operation: "remove duplicate staging file",
                path: staged.path.clone(),
                source,
            })?;
            return Ok(final_path);
        }
        Some(_) => {
            return Err(BlobError::ExistingBlobMismatch {
                hash: staged.hash.clone(),
            });
        }
        None => {}
    }
    fs::rename(&staged.path, &final_path).map_err(|source| BlobError::Io {
        operation: "rename staged blob",
        path: final_path.clone(),
        source,
    })?;
    let installed_hash = file_hash(&final_path)?;
    if installed_hash != staged.hash {
        return Err(BlobError::HashMismatch {
            expected: staged.hash.clone(),
            actual: installed_hash,
        });
    }
    Ok(final_path)
}

/// Registers an installed Blob as an artifact and marks its intent committed
/// in one SQLite transaction.
pub fn commit_blob_artifact(
    connection: &mut Connection,
    workspace_dir: &Path,
    artifact_id: &str,
    staged: &StagedBlob,
    now_ms: u64,
) -> Result<(), BlobError> {
    validate_artifact_id(artifact_id)?;
    let final_path = installed_blob_path(workspace_dir, &staged.hash);
    let installed_hash =
        file_hash_if_exists(&final_path)?.ok_or_else(|| BlobError::MissingBlob {
            hash: staged.hash.clone(),
        })?;
    if installed_hash != staged.hash {
        return Err(BlobError::HashMismatch {
            expected: staged.hash.clone(),
            actual: installed_hash,
        });
    }
    if staged.path.exists() {
        return Err(BlobError::StagingStillPresent {
            hash: staged.hash.clone(),
        });
    }
    let now_ms = i64::try_from(now_ms).map_err(|_| BlobError::InvalidInput("now_ms"))?;

    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let intent: Option<(String, String)> = transaction
        .query_row(
            "SELECT state, blob_hash FROM blob_intents WHERE artifact_id = ?1",
            params![artifact_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (state, intent_hash) = intent.ok_or_else(|| BlobError::IntentNotFound {
        artifact_id: artifact_id.to_string(),
    })?;
    if state != "staged" {
        return Err(BlobError::IntentNotStaged {
            artifact_id: artifact_id.to_string(),
        });
    }
    if intent_hash != staged.hash {
        return Err(BlobError::HashMismatch {
            expected: intent_hash,
            actual: staged.hash.clone(),
        });
    }
    let existing_artifact: Option<String> = transaction
        .query_row(
            "SELECT state FROM artifacts WHERE artifact_id = ?1",
            params![artifact_id],
            |row| row.get(0),
        )
        .optional()?;
    if existing_artifact.is_some() {
        return Err(BlobError::ArtifactAlreadyRegistered {
            artifact_id: artifact_id.to_string(),
        });
    }

    transaction.execute(
        "INSERT INTO artifacts (artifact_id, blob_hash, state, registered_at_ms)
         VALUES (?1, ?2, 'ready', ?3)",
        params![artifact_id, staged.hash, now_ms],
    )?;
    let updated = transaction.execute(
        "UPDATE blob_intents SET state = 'committed'
         WHERE artifact_id = ?1 AND state = 'staged'",
        params![artifact_id],
    )?;
    if updated != 1 {
        return Err(BlobError::IntentNotStaged {
            artifact_id: artifact_id.to_string(),
        });
    }
    transaction.commit()?;
    Ok(())
}

/// Startup recovery for the experiment Blob store.
///
/// * Registered artifacts are re-hashed; missing or mismatched bytes mark the
///   artifact damaged and a corrupt Blob is quarantined.
/// * Intents without a registered artifact never become a committed artifact:
///   leftover staging or final files are quarantined and the intent moves to
///   `aborted` (never renamed) or `orphaned` (renamed, not registered).
/// * Untracked staging files (crash before the intent was recorded) and
///   unregistered final Blobs are quarantined, never silently deleted.
pub fn recover_blob_store(
    workspace_dir: &Path,
    connection: &mut Connection,
) -> Result<RecoveryReport, BlobError> {
    let mut report = RecoveryReport::default();
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;

    let artifacts: Vec<(String, String)> = {
        let mut statement = transaction
            .prepare("SELECT artifact_id, blob_hash FROM artifacts ORDER BY artifact_id")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut collected = Vec::new();
        for row in rows {
            collected.push(row?);
        }
        collected
    };
    let mut artifact_ids = HashSet::new();
    let mut artifact_hashes = HashSet::new();
    for (artifact_id, blob_hash) in artifacts {
        artifact_ids.insert(artifact_id.clone());
        artifact_hashes.insert(blob_hash.clone());
        let path = installed_blob_path(workspace_dir, &blob_hash);
        match file_hash_if_exists(&path)? {
            None => {
                transaction.execute(
                    "UPDATE artifacts SET state = 'damaged' WHERE artifact_id = ?1",
                    params![artifact_id],
                )?;
                report.damaged_artifacts.push(DamagedArtifact {
                    artifact_id,
                    reason: ArtifactDamage::Missing,
                });
            }
            Some(actual) if actual == blob_hash => {
                transaction.execute(
                    "UPDATE artifacts SET state = 'ready' WHERE artifact_id = ?1",
                    params![artifact_id],
                )?;
                report.verified_artifacts.push(artifact_id);
            }
            Some(_) => {
                transaction.execute(
                    "UPDATE artifacts SET state = 'damaged' WHERE artifact_id = ?1",
                    params![artifact_id],
                )?;
                let destination = quarantine_file(workspace_dir, &path, BLOB_DIR_NAME, &blob_hash)?;
                report.quarantined_blobs.push(destination);
                report.damaged_artifacts.push(DamagedArtifact {
                    artifact_id,
                    reason: ArtifactDamage::HashMismatch,
                });
            }
        }
    }

    let intents: Vec<(String, String, String)> = {
        let mut statement = transaction.prepare(
            "SELECT artifact_id, blob_hash, state FROM blob_intents ORDER BY artifact_id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        let mut collected = Vec::new();
        for row in rows {
            collected.push(row?);
        }
        collected
    };
    for (artifact_id, blob_hash, state) in intents {
        if artifact_ids.contains(&artifact_id) {
            if state != "committed" {
                transaction.execute(
                    "UPDATE blob_intents SET state = 'committed' WHERE artifact_id = ?1",
                    params![artifact_id],
                )?;
            }
            continue;
        }

        let final_path = installed_blob_path(workspace_dir, &blob_hash);
        let staging_path = staged_blob_path(workspace_dir, &blob_hash);
        let mut final_present = false;
        let mut staging_present = false;
        if final_path.is_file() {
            final_present = true;
            // Another registered artifact may reference the same
            // content-addressed blob; never quarantine shared bytes for a
            // different artifact's abandoned intent.
            if !artifact_hashes.contains(&blob_hash) {
                let destination =
                    quarantine_file(workspace_dir, &final_path, BLOB_DIR_NAME, &blob_hash)?;
                report.quarantined_blobs.push(destination);
            }
        }
        if staging_path.is_file() {
            staging_present = true;
            let file_name = staging_file_name(&blob_hash);
            let destination =
                quarantine_file(workspace_dir, &staging_path, STAGING_DIR_NAME, &file_name)?;
            report.quarantined_staging.push(destination);
        }
        if state == "staged" {
            let next_state = if final_present && !artifact_hashes.contains(&blob_hash) {
                "orphaned"
            } else {
                "aborted"
            };
            transaction.execute(
                "UPDATE blob_intents SET state = ?1 WHERE artifact_id = ?2",
                params![next_state, artifact_id],
            )?;
            report.abandoned_intents.push(artifact_id);
        } else if final_present || staging_present {
            // A terminal intent with leftover files: the files were quarantined
            // above and the intent state remains unchanged.
        }
    }

    for path in list_files(&blob_staging_dir(workspace_dir))? {
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or(BlobError::InvalidInput("staging file name"))?;
        let destination = quarantine_file(workspace_dir, &path, STAGING_DIR_NAME, file_name)?;
        report.quarantined_staging.push(destination);
    }
    for path in list_files(&blob_store_dir(workspace_dir))? {
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or(BlobError::InvalidInput("blob file name"))?;
        if artifact_hashes.contains(file_name) {
            continue;
        }
        let destination = quarantine_file(workspace_dir, &path, BLOB_DIR_NAME, file_name)?;
        report.quarantined_blobs.push(destination);
    }

    transaction.commit()?;
    Ok(report)
}

fn validate_artifact_id(artifact_id: &str) -> Result<(), BlobError> {
    if artifact_id.trim().is_empty() {
        return Err(BlobError::InvalidInput("artifact_id"));
    }
    Ok(())
}

fn state_dir(workspace_dir: &Path) -> PathBuf {
    workspace_dir.join(crate::workspace::WORKSPACE_STATE_DIR_NAME)
}

fn staging_file_name(hash: &str) -> String {
    format!("{hash}{STAGING_SUFFIX}")
}

fn file_hash(path: &Path) -> Result<String, BlobError> {
    let file = File::open(path).map_err(|source| BlobError::Io {
        operation: "open blob file",
        path: path.to_path_buf(),
        source,
    })?;
    hash_open_file(file, path)
}

fn file_hash_if_exists(path: &Path) -> Result<Option<String>, BlobError> {
    match File::open(path) {
        Ok(file) => hash_open_file(file, path).map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(BlobError::Io {
            operation: "open blob file",
            path: path.to_path_buf(),
            source,
        }),
    }
}

fn hash_open_file(mut file: File, path: &Path) -> Result<String, BlobError> {
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|source| BlobError::Io {
            operation: "read blob file",
            path: path.to_path_buf(),
            source,
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(digest_to_hex(&hasher.finalize()))
}

fn digest_to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

fn list_files(directory: &Path) -> Result<Vec<PathBuf>, BlobError> {
    if !directory.is_dir() {
        return Ok(Vec::new());
    }
    let entries = fs::read_dir(directory).map_err(|source| BlobError::Io {
        operation: "read directory",
        path: directory.to_path_buf(),
        source,
    })?;
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| BlobError::Io {
            operation: "read directory entry",
            path: directory.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn quarantine_file(
    workspace_dir: &Path,
    source: &Path,
    kind: &str,
    file_name: &str,
) -> Result<PathBuf, BlobError> {
    let directory = blob_quarantine_dir(workspace_dir).join(kind);
    fs::create_dir_all(&directory).map_err(|source_error| BlobError::Io {
        operation: "create quarantine directory",
        path: directory.clone(),
        source: source_error,
    })?;
    let mut sequence = 0_u32;
    let target = loop {
        let candidate_name = if sequence == 0 {
            file_name.to_string()
        } else {
            format!("{file_name}.{sequence}")
        };
        let candidate = directory.join(candidate_name);
        if !candidate.exists() {
            break candidate;
        }
        sequence = sequence
            .checked_add(1)
            .ok_or(BlobError::InvalidInput("quarantine sequence"))?;
    };
    fs::rename(source, &target).map_err(|source_error| BlobError::Io {
        operation: "move to quarantine",
        path: target.clone(),
        source: source_error,
    })?;
    Ok(target)
}

//! Offline workspace backup helpers. The database is captured with SQLite's
//! `VACUUM INTO` snapshot and the blob payload is the verified managed blob
//! backup. Restore validates the database and blob manifests before it writes
//! into a fresh managed directory.

use crate::{FileBlobStore, SqliteUnitOfWork};
use autov_contracts::content::ContentHash;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::UnitOfWork;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const WORKSPACE_BACKUP_SCHEMA_VERSION: u32 = 1;
const WORKSPACE_MANIFEST_FILE: &str = "workspace.json";
const DATABASE_SNAPSHOT_FILE: &str = "autov.db";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceBackupReport {
    pub destination: PathBuf,
    pub database_schema_version: u32,
    pub database_hash: ContentHash,
    pub blob_manifest_hash: ContentHash,
    pub blob_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceRestoreReport {
    pub database_schema_version: u32,
    pub database_hash: ContentHash,
    pub blob_manifest_hash: ContentHash,
    pub blob_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkspaceBackupManifest {
    schema_version: u32,
    created_at_ms: i64,
    database_schema_version: u32,
    database_hash: ContentHash,
    blob_manifest_hash: ContentHash,
    blob_count: usize,
    total_bytes: u64,
}

/// Captures a consistent SQLite snapshot plus all committed managed blobs.
/// The caller must quiesce job execution; the helper itself refuses to back up
/// a workspace that has non-terminal jobs or active leases.
pub fn backup_workspace(
    database_path: &Path,
    blob_root: &Path,
    destination: &Path,
) -> CoreResult<WorkspaceBackupReport> {
    if database_path.as_os_str().is_empty()
        || blob_root.as_os_str().is_empty()
        || destination.as_os_str().is_empty()
    {
        return Err(CoreError::validation(
            "workspace backup paths must not be empty",
        ));
    }
    if destination.exists() {
        return Err(CoreError::new(
            ErrorCode::AlreadyExists,
            format!(
                "workspace backup destination already exists: {}",
                destination.display()
            ),
        )
        .with_stage("storage.backup"));
    }
    let mut uow = SqliteUnitOfWork::open(database_path)?;
    let mut busy = false;
    uow.transaction(&mut |repositories| {
        busy = repositories
            .jobs()
            .list_jobs()?
            .iter()
            .any(|job| !job.state.is_terminal());
        if !busy {
            busy = !repositories.jobs().list_active_leases()?.is_empty();
        }
        Ok(())
    })?;
    if busy {
        return Err(CoreError::new(
            ErrorCode::ValidationFailed,
            "workspace must have no active or non-terminal jobs before backup",
        )
        .with_stage("storage.backup"));
    }
    let database_schema_version = uow.schema_version()?;
    let store = FileBlobStore::open(blob_root)?;
    let result = (|| -> CoreResult<WorkspaceBackupReport> {
        let blob_report = store.backup_to(destination)?;
        let database_snapshot = destination.join(DATABASE_SNAPSHOT_FILE);
        uow.snapshot_to(&database_snapshot)?;
        let database_hash = hash_file(&database_snapshot)?;
        let manifest = WorkspaceBackupManifest {
            schema_version: WORKSPACE_BACKUP_SCHEMA_VERSION,
            created_at_ms: now_ms(),
            database_schema_version,
            database_hash: database_hash.clone(),
            blob_manifest_hash: blob_report.manifest_hash.clone(),
            blob_count: blob_report.blob_count,
            total_bytes: blob_report.total_bytes,
        };
        write_manifest(destination, &manifest)?;
        Ok(WorkspaceBackupReport {
            destination: destination.to_path_buf(),
            database_schema_version,
            database_hash,
            blob_manifest_hash: blob_report.manifest_hash,
            blob_count: blob_report.blob_count,
            total_bytes: blob_report.total_bytes,
        })
    })();
    match result {
        Ok(report) => Ok(report),
        Err(error) => {
            let _ = fs::remove_dir_all(destination);
            Err(error)
        }
    }
}

/// Restores a workspace backup into a fresh managed `.autov` directory. Both
/// the database snapshot hash and the managed blob backup are verified before
/// any destination write.
pub fn restore_workspace(
    backup_root: &Path,
    managed_root: &Path,
) -> CoreResult<WorkspaceRestoreReport> {
    if backup_root.as_os_str().is_empty() || managed_root.as_os_str().is_empty() {
        return Err(CoreError::validation(
            "workspace restore paths must not be empty",
        ));
    }
    if managed_root.exists() {
        return Err(CoreError::new(
            ErrorCode::AlreadyExists,
            format!(
                "workspace restore destination already exists: {}",
                managed_root.display()
            ),
        )
        .with_stage("storage.backup"));
    }
    let manifest_path = backup_root.join(WORKSPACE_MANIFEST_FILE);
    let bytes = fs::read(&manifest_path).map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!(
                "failed to read workspace backup manifest {}: {error}",
                manifest_path.display()
            ),
        )
        .with_stage("storage.backup")
    })?;
    let manifest: WorkspaceBackupManifest = serde_json::from_slice(&bytes).map_err(|error| {
        CoreError::new(
            ErrorCode::ValidationFailed,
            format!(
                "invalid workspace backup manifest {}: {error}",
                manifest_path.display()
            ),
        )
        .with_stage("storage.backup")
    })?;
    if manifest.schema_version != WORKSPACE_BACKUP_SCHEMA_VERSION {
        return Err(CoreError::new(
            ErrorCode::UnsupportedSchemaVersion,
            "unsupported workspace backup schema version",
        )
        .with_stage("storage.backup"));
    }
    let database_snapshot = backup_root.join(DATABASE_SNAPSHOT_FILE);
    if hash_file(&database_snapshot)? != manifest.database_hash {
        return Err(CoreError::new(
            ErrorCode::BlobCorrupt,
            "workspace backup database snapshot hash does not match its manifest",
        )
        .with_stage("storage.backup"));
    }
    let result = (|| -> CoreResult<WorkspaceRestoreReport> {
        let restore_report = FileBlobStore::restore_from(backup_root, managed_root)?;
        if restore_report.blobs.len() != manifest.blob_count
            || restore_report.total_bytes != manifest.total_bytes
            || restore_report.manifest_hash != manifest.blob_manifest_hash
        {
            return Err(CoreError::new(
                ErrorCode::BlobCorrupt,
                "restored blob count or byte total does not match the workspace manifest",
            )
            .with_stage("storage.backup"));
        }
        let destination_database = managed_root.join(DATABASE_SNAPSHOT_FILE);
        fs::copy(&database_snapshot, &destination_database).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!(
                    "failed to restore workspace database snapshot {}: {error}",
                    destination_database.display()
                ),
            )
            .with_stage("storage.backup")
        })?;
        if hash_file(&destination_database)? != manifest.database_hash {
            return Err(CoreError::new(
                ErrorCode::BlobCorrupt,
                "restored database snapshot hash does not match its manifest",
            )
            .with_stage("storage.backup"));
        }
        let restored_uow = SqliteUnitOfWork::open(&destination_database)?;
        if restored_uow.schema_version()? != manifest.database_schema_version {
            return Err(CoreError::new(
                ErrorCode::ValidationFailed,
                "restored database schema version does not match the workspace manifest",
            )
            .with_stage("storage.backup"));
        }
        Ok(WorkspaceRestoreReport {
            database_schema_version: manifest.database_schema_version,
            database_hash: manifest.database_hash,
            blob_manifest_hash: manifest.blob_manifest_hash,
            blob_count: manifest.blob_count,
            total_bytes: manifest.total_bytes,
        })
    })();
    match result {
        Ok(report) => Ok(report),
        Err(error) => {
            let _ = fs::remove_dir_all(managed_root);
            Err(error)
        }
    }
}

fn write_manifest(destination: &Path, manifest: &WorkspaceBackupManifest) -> CoreResult<()> {
    let bytes = serde_json::to_vec_pretty(manifest).map_err(|error| {
        CoreError::new(
            ErrorCode::Internal,
            format!("could not encode workspace backup manifest: {error}"),
        )
        .with_stage("storage.backup")
    })?;
    let path = destination.join(WORKSPACE_MANIFEST_FILE);
    let temporary = destination.join(format!("{WORKSPACE_MANIFEST_FILE}.tmp"));
    {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|error| {
                CoreError::new(
                    ErrorCode::Io,
                    format!(
                        "failed to create workspace backup manifest {}: {error}",
                        temporary.display()
                    ),
                )
                .with_stage("storage.backup")
            })?;
        file.write_all(&bytes).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!(
                    "failed to write workspace backup manifest {}: {error}",
                    temporary.display()
                ),
            )
            .with_stage("storage.backup")
        })?;
        file.sync_all().map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!(
                    "failed to flush workspace backup manifest {}: {error}",
                    temporary.display()
                ),
            )
            .with_stage("storage.backup")
        })?;
    }
    fs::rename(&temporary, &path).map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!(
                "failed to publish workspace backup manifest {}: {error}",
                path.display()
            ),
        )
        .with_stage("storage.backup")
    })?;
    Ok(())
}

fn hash_file(path: &Path) -> CoreResult<ContentHash> {
    let bytes = fs::read(path).map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!("failed to read backup file {}: {error}", path.display()),
        )
        .with_stage("storage.backup")
    })?;
    Ok(ContentHash::from_bytes(&bytes))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

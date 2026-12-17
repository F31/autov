mod common;

use autov_contracts::content::ContentHash;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::BlobStore;
use autov_infra::{BlobState, FileBlobStore};
use common::TempDir;
use std::fs;
use std::path::Path;

fn write_source(directory: &Path, name: &str, bytes: &[u8]) -> CoreResult<std::path::PathBuf> {
    let path = directory.join(name);
    fs::write(&path, bytes)
        .map_err(|error| CoreError::new(ErrorCode::Io, format!("write test source: {error}")))?;
    Ok(path)
}

fn list_dir(directory: &Path) -> CoreResult<Vec<std::path::PathBuf>> {
    let entries = fs::read_dir(directory).map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!("read test directory {}: {error}", directory.display()),
        )
    })?;
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry
            .map_err(|error| CoreError::new(ErrorCode::Io, format!("read test entry: {error}")))?;
        paths.push(entry.path());
    }
    Ok(paths)
}

#[test]
fn put_file_publishes_at_content_address() -> CoreResult<()> {
    let temp = TempDir::new("blob-put");
    let root = temp.path().join("managed");
    let bytes = b"autov blob bytes";
    let source = write_source(temp.path(), "source.bin", bytes)?;
    let mut store = FileBlobStore::open(&root)?;

    let committed = store.put_file(&source)?;
    let expected_hash = ContentHash::from_bytes(bytes);
    assert_eq!(committed.content_hash, expected_hash);
    assert_eq!(committed.byte_len, u64::try_from(bytes.len()).unwrap_or(0));
    assert_eq!(store.path_for(&expected_hash)?, committed.path);
    assert_eq!(
        committed.path,
        root.join("blobs").join(expected_hash.as_str())
    );
    assert_eq!(
        fs::read(&committed.path).map_err(|error| {
            CoreError::new(ErrorCode::Io, format!("read committed blob: {error}"))
        })?,
        bytes
    );
    assert!(store.exists(&expected_hash));
    assert!(store.validate(&expected_hash)?);
    assert_eq!(
        store.inspect(&expected_hash)?,
        BlobState::Valid {
            byte_len: committed.byte_len
        }
    );
    assert_eq!(store.staging_dir(), root.join("staging"));
    assert!(list_dir(store.staging_dir())?.is_empty());
    assert!(list_dir(store.journal_dir())?.is_empty());
    assert!(
        source.is_file(),
        "publishing copies, it does not move the source"
    );
    Ok(())
}

#[test]
fn read_returns_verified_bytes_and_fails_closed_on_missing_corrupt_or_limited_blobs(
) -> CoreResult<()> {
    let temp = TempDir::new("blob-read");
    let root = temp.path().join("managed");
    let bytes = b"verified managed blob bytes";
    let source = write_source(temp.path(), "source.bin", bytes)?;
    let mut store = FileBlobStore::open(&root)?;
    let committed = store.put_file(&source)?;

    assert_eq!(store.read(&committed.content_hash, 1024)?, bytes);
    let limited = store
        .read(&committed.content_hash, 4)
        .expect_err("read limit must fail closed");
    assert_eq!(limited.code, ErrorCode::ValidationFailed);

    let missing_hash = ContentHash::from_bytes(b"missing blob");
    let missing = store
        .read(&missing_hash, 1024)
        .expect_err("missing blobs must fail closed");
    assert_eq!(missing.code, ErrorCode::BlobMissing);

    fs::write(&committed.path, b"tampered bytes")
        .map_err(|error| CoreError::new(ErrorCode::Io, format!("corrupt test blob: {error}")))?;
    let corrupt = store
        .read(&committed.content_hash, 1024)
        .expect_err("corrupt blobs must fail closed");
    assert_eq!(corrupt.code, ErrorCode::BlobCorrupt);
    Ok(())
}

#[test]
fn put_file_deduplicates_identical_content() -> CoreResult<()> {
    let temp = TempDir::new("blob-dedupe");
    let root = temp.path().join("managed");
    let bytes = b"same bytes twice";
    let first_source = write_source(temp.path(), "first.bin", bytes)?;
    let second_source = write_source(temp.path(), "second.bin", bytes)?;
    let mut store = FileBlobStore::open(&root)?;

    let first = store.put_file(&first_source)?;
    let second = store.put_file(&second_source)?;

    assert_eq!(first.content_hash, second.content_hash);
    assert_eq!(first.path, second.path);
    let blob_files = list_dir(store.blobs_dir())?;
    assert_eq!(blob_files.len(), 1);
    assert!(blob_files[0].ends_with(first.content_hash.as_str()));
    assert!(list_dir(store.staging_dir())?.is_empty());
    Ok(())
}

#[test]
fn put_file_refuses_to_overwrite_corrupt_content_address() -> CoreResult<()> {
    let temp = TempDir::new("blob-no-overwrite");
    let root = temp.path().join("managed");
    let bytes = b"original managed bytes";
    let source = write_source(temp.path(), "source.bin", bytes)?;
    let mut store = FileBlobStore::open(&root)?;
    let committed = store.put_file(&source)?;

    let corrupted = b"tampered bytes at the same address";
    fs::write(&committed.path, corrupted)
        .map_err(|error| CoreError::new(ErrorCode::Io, format!("corrupt test blob: {error}")))?;
    let error = match store.put_file(&source) {
        Ok(_) => {
            return Err(CoreError::new(
                ErrorCode::Internal,
                "put_file must not overwrite a conflicting managed blob",
            ));
        }
        Err(error) => error,
    };
    assert_eq!(error.code, ErrorCode::BlobCorrupt);
    assert_eq!(
        fs::read(&committed.path).map_err(|error| {
            CoreError::new(ErrorCode::Io, format!("read blob after refusal: {error}"))
        })?,
        corrupted,
        "conflicting bytes must be preserved for inspection"
    );
    Ok(())
}

#[test]
fn put_file_missing_source_is_an_io_error_without_staging_leftover() -> CoreResult<()> {
    let temp = TempDir::new("blob-missing-source");
    let root = temp.path().join("managed");
    let mut store = FileBlobStore::open(&root)?;
    let missing = temp.path().join("does-not-exist.bin");

    let error = match store.put_file(&missing) {
        Ok(_) => {
            return Err(CoreError::new(
                ErrorCode::Internal,
                "put_file must fail for a missing source",
            ));
        }
        Err(error) => error,
    };
    assert_eq!(error.code, ErrorCode::Io);
    assert!(list_dir(store.staging_dir())?.is_empty());
    assert!(list_dir(store.blobs_dir())?.is_empty());
    Ok(())
}

#[test]
fn detects_missing_and_corrupt_managed_blobs() -> CoreResult<()> {
    let temp = TempDir::new("blob-damage");
    let root = temp.path().join("managed");
    let bytes = b"healthy blob";
    let source = write_source(temp.path(), "source.bin", bytes)?;
    let mut store = FileBlobStore::open(&root)?;
    let committed = store.put_file(&source)?;

    fs::remove_file(&committed.path)
        .map_err(|error| CoreError::new(ErrorCode::Io, format!("remove healthy blob: {error}")))?;
    assert!(!store.exists(&committed.content_hash));
    assert!(!store.validate(&committed.content_hash)?);
    assert_eq!(store.inspect(&committed.content_hash)?, BlobState::Missing);
    let missing_report = store.recover(std::slice::from_ref(&committed.content_hash))?;
    assert_eq!(missing_report.missing, vec![committed.content_hash.clone()]);
    assert!(missing_report.corrupt.is_empty());
    assert!(missing_report.verified.is_empty());

    let committed = store.put_file(&source)?;
    fs::write(&committed.path, b"corrupt bytes")
        .map_err(|error| CoreError::new(ErrorCode::Io, format!("corrupt healthy blob: {error}")))?;
    assert!(!store.validate(&committed.content_hash)?);
    let state = store.inspect(&committed.content_hash)?;
    assert_eq!(
        state,
        BlobState::Corrupt {
            actual_hash: ContentHash::from_bytes(b"corrupt bytes"),
            actual_byte_len: 13,
        }
    );
    let corrupt_report = store.recover(std::slice::from_ref(&committed.content_hash))?;
    assert_eq!(corrupt_report.corrupt, vec![committed.content_hash.clone()]);
    assert!(corrupt_report.missing.is_empty());
    assert_eq!(corrupt_report.quarantined_blobs.len(), 1);
    let quarantined = &corrupt_report.quarantined_blobs[0];
    assert_eq!(
        fs::read(quarantined).map_err(|error| {
            CoreError::new(ErrorCode::Io, format!("read quarantined blob: {error}"))
        })?,
        b"corrupt bytes"
    );
    assert!(!committed.path.exists(), "corrupt bytes leave the address");
    Ok(())
}

#[test]
fn recovery_quarantines_orphans_and_staging_without_deleting() -> CoreResult<()> {
    let temp = TempDir::new("blob-recovery");
    let root = temp.path().join("managed");
    let bytes = b"registered healthy blob";
    let source = write_source(temp.path(), "source.bin", bytes)?;
    let mut store = FileBlobStore::open(&root)?;
    let committed = store.put_file(&source)?;

    let orphan_path = store.blobs_dir().join("orphan-blob");
    let orphan_bytes = b"unregistered bytes";
    fs::write(&orphan_path, orphan_bytes)
        .map_err(|error| CoreError::new(ErrorCode::Io, format!("write orphan blob: {error}")))?;
    let staging_path = store.staging_dir().join("abandoned.part");
    let staging_bytes = b"abandoned staging bytes";
    fs::write(&staging_path, staging_bytes).map_err(|error| {
        CoreError::new(ErrorCode::Io, format!("write abandoned staging: {error}"))
    })?;

    let report = store.recover(std::slice::from_ref(&committed.content_hash))?;
    assert_eq!(report.verified, vec![committed.content_hash.clone()]);
    assert!(report.missing.is_empty());
    assert!(report.corrupt.is_empty());
    assert_eq!(report.quarantined_blobs.len(), 1);
    assert_eq!(report.quarantined_staging.len(), 1);
    assert!(!orphan_path.exists());
    assert!(!staging_path.exists());
    assert!(report.quarantined_blobs[0].is_file());
    assert!(report.quarantined_staging[0].is_file());
    assert_eq!(
        fs::read(&report.quarantined_blobs[0]).map_err(|error| {
            CoreError::new(ErrorCode::Io, format!("read quarantined orphan: {error}"))
        })?,
        orphan_bytes
    );
    assert_eq!(
        fs::read(&report.quarantined_staging[0]).map_err(|error| {
            CoreError::new(ErrorCode::Io, format!("read quarantined staging: {error}"))
        })?,
        staging_bytes
    );
    assert!(store.validate(&committed.content_hash)?);
    assert_eq!(list_dir(store.blobs_dir())?.len(), 1);
    assert!(list_dir(store.staging_dir())?.is_empty());
    Ok(())
}

#[test]
fn backup_and_restore_round_trip_preserves_committed_blobs() -> CoreResult<()> {
    let temp = TempDir::new("blob-backup-round-trip");
    let root = temp.path().join("managed");
    let mut store = FileBlobStore::open(&root)?;
    let first_source = write_source(temp.path(), "first.bin", b"first backup blob")?;
    let second_source = write_source(temp.path(), "second.bin", b"second backup blob")?;
    let first = store.put_file(&first_source)?;
    let second = store.put_file(&second_source)?;

    let backup_root = temp.path().join("backup");
    let backup_report = store.backup_to(&backup_root)?;
    assert_eq!(backup_report.blob_count, 2);
    assert_eq!(backup_report.total_bytes, first.byte_len + second.byte_len);
    assert!(backup_root.join("manifest.json").is_file());
    assert!(list_dir(store.journal_dir())?.is_empty());

    let restored_root = temp.path().join("restored");
    let restore_report = FileBlobStore::restore_from(&backup_root, &restored_root)?;
    assert_eq!(restore_report.blobs.len(), 2);
    let restored = FileBlobStore::open(&restored_root)?;
    assert_eq!(restored.list_blobs()?.len(), 2);
    assert!(restored.validate(&first.content_hash)?);
    assert!(restored.validate(&second.content_hash)?);
    Ok(())
}

#[test]
fn backup_refuses_pending_publish_journal() -> CoreResult<()> {
    let temp = TempDir::new("blob-backup-journal");
    let root = temp.path().join("managed");
    let mut store = FileBlobStore::open(&root)?;
    let source = write_source(temp.path(), "source.bin", b"pending")?;
    store.put_file(&source)?;
    fs::write(
        store.journal_dir().join("pending.intent.json"),
        b"not-a-journal-record",
    )
    .map_err(|error| CoreError::new(ErrorCode::Io, format!("write pending journal: {error}")))?;
    let backup_root = temp.path().join("backup");
    let error = store
        .backup_to(&backup_root)
        .expect_err("pending journal must refuse backup");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert!(!backup_root.exists());
    Ok(())
}

#[test]
fn restore_rejects_corrupt_backup_before_writing_destination() -> CoreResult<()> {
    let temp = TempDir::new("blob-backup-corrupt-restore");
    let root = temp.path().join("managed");
    let mut store = FileBlobStore::open(&root)?;
    let source = write_source(temp.path(), "source.bin", b"original backup bytes")?;
    let committed = store.put_file(&source)?;
    let backup_root = temp.path().join("backup");
    store.backup_to(&backup_root)?;
    let backup_blob = backup_root
        .join("blobs")
        .join(committed.content_hash.as_str());
    fs::write(&backup_blob, b"corrupted backup bytes")
        .map_err(|error| CoreError::new(ErrorCode::Io, format!("corrupt backup: {error}")))?;
    let restored_root = temp.path().join("restored");
    let error = FileBlobStore::restore_from(&backup_root, &restored_root)
        .expect_err("corrupt backup must be rejected");
    assert_eq!(error.code, ErrorCode::BlobCorrupt);
    assert!(!restored_root.exists());
    Ok(())
}

#[test]
fn backup_rejects_corrupt_managed_blob_without_creating_destination() -> CoreResult<()> {
    let temp = TempDir::new("blob-backup-corrupt-source");
    let root = temp.path().join("managed");
    let mut store = FileBlobStore::open(&root)?;
    let source = write_source(temp.path(), "source.bin", b"healthy source bytes")?;
    let committed = store.put_file(&source)?;
    fs::write(&committed.path, b"tampered source bytes")
        .map_err(|error| CoreError::new(ErrorCode::Io, format!("corrupt source blob: {error}")))?;
    let backup_root = temp.path().join("backup");
    let error = store
        .backup_to(&backup_root)
        .expect_err("corrupt source must refuse backup");
    assert_eq!(error.code, ErrorCode::BlobCorrupt);
    assert!(!backup_root.exists());
    Ok(())
}

mod common;

use autov_contracts::composition::{Canvas, Color, Composition};
use autov_contracts::content::ContentHash;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{ProjectId, RevisionId, WorkspaceId};
use autov_contracts::ports::{BlobStore, UnitOfWork};
use autov_contracts::project::{Project, ProjectState, Revision, VideoGoalSpec};
use autov_infra::sqlite::SqliteUnitOfWork;
use autov_infra::{backup_workspace, restore_workspace, FileBlobStore};
use common::TempDir;
use std::fs;
use std::path::Path;

const NOW: i64 = 1_000_000;

fn sample_project() -> Project {
    Project {
        project_id: ProjectId::new("project-workspace").expect("project id"),
        workspace_id: WorkspaceId::new("default").expect("workspace id"),
        name: "Workspace backup project".to_owned(),
        goal: VideoGoalSpec::new("Workspace backup goal"),
        head_revision_id: RevisionId::new("rev-workspace").expect("revision id"),
        head_revision_number: 1,
        aggregate_version: 1,
        state: ProjectState::Active,
        metadata_version: 1,
        recycled_from_state: None,
        created_at_ms: NOW,
        updated_at_ms: NOW,
    }
}

fn sample_revision() -> CoreResult<Revision> {
    let composition = Composition::empty(Canvas::new(640, 360, Color::default())?)?;
    Ok(Revision {
        revision_id: RevisionId::new("rev-workspace")?,
        project_id: ProjectId::new("project-workspace")?,
        revision_number: 1,
        parent_revision_id: None,
        composition,
        adopted_artifacts: Vec::new(),
        command_digest: None,
        idempotency_key: None,
        pack_document_pins: Vec::new(),
        created_at_ms: NOW,
        actor: "tester".to_owned(),
    })
}

fn write_source(path: &Path, bytes: &[u8]) -> CoreResult<()> {
    fs::write(path, bytes)
        .map_err(|error| CoreError::new(ErrorCode::Io, format!("write test source: {error}")))
}

#[test]
fn workspace_backup_and_restore_round_trip() -> CoreResult<()> {
    let temp = TempDir::new("workspace-backup-round-trip");
    let workspace_root = temp.path().join("workspace").join(".autov");
    let database_path = workspace_root.join("autov.db");
    let project = sample_project();
    let revision = sample_revision()?;
    {
        let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;
        unit_of_work.transaction(&mut |repositories| {
            repositories.projects().insert_project(&project)?;
            repositories.revisions().insert_revision(&revision)?;
            Ok(())
        })?;
    }
    let mut blobs = FileBlobStore::open(&workspace_root)?;
    let source_path = temp.path().join("source.bin");
    write_source(&source_path, b"workspace blob payload")?;
    let committed = blobs.put_file(&source_path)?;

    let backup_root = temp.path().join("backup");
    let backup_report = backup_workspace(&database_path, &workspace_root, &backup_root)?;
    assert_eq!(backup_report.blob_count, 1);
    assert!(backup_root.join("autov.db").is_file());
    assert!(backup_root.join("workspace.json").is_file());
    assert!(backup_root.join("manifest.json").is_file());

    let restored_root = temp.path().join("restored").join(".autov");
    let restore_report = restore_workspace(&backup_root, &restored_root)?;
    assert_eq!(restore_report.blob_count, 1);
    assert_eq!(
        restore_report.database_schema_version,
        backup_report.database_schema_version
    );
    let mut restored_database = SqliteUnitOfWork::open(restored_root.join("autov.db"))?;
    restored_database.transaction(&mut |repositories| {
        assert_eq!(
            repositories
                .projects()
                .get_project(&project.project_id)?
                .map(|item| item.name),
            Some(project.name.clone())
        );
        assert_eq!(
            repositories
                .revisions()
                .get_revision(&revision.revision_id)?
                .map(|item| item.revision_id),
            Some(revision.revision_id.clone())
        );
        Ok(())
    })?;
    let restored_blobs = FileBlobStore::open(&restored_root)?;
    assert!(restored_blobs.validate(&committed.content_hash)?);
    Ok(())
}

#[test]
fn restore_workspace_rejects_corrupt_database_snapshot_before_writing() -> CoreResult<()> {
    let temp = TempDir::new("workspace-restore-corrupt-database");
    let workspace_root = temp.path().join("workspace").join(".autov");
    let database_path = workspace_root.join("autov.db");
    {
        let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;
        unit_of_work.transaction(&mut |repositories| {
            repositories.projects().insert_project(&sample_project())?;
            repositories
                .revisions()
                .insert_revision(&sample_revision()?)?;
            Ok(())
        })?;
    }
    let mut blobs = FileBlobStore::open(&workspace_root)?;
    let source_path = temp.path().join("source.bin");
    write_source(&source_path, b"workspace blob payload")?;
    blobs.put_file(&source_path)?;
    let backup_root = temp.path().join("backup");
    backup_workspace(&database_path, &workspace_root, &backup_root)?;
    fs::write(backup_root.join("autov.db"), b"corrupted database snapshot")
        .map_err(|error| CoreError::new(ErrorCode::Io, format!("corrupt backup db: {error}")))?;
    let restored_root = temp.path().join("restored").join(".autov");
    let error = restore_workspace(&backup_root, &restored_root)
        .expect_err("corrupt database snapshot must be rejected");
    assert_eq!(error.code, ErrorCode::BlobCorrupt);
    assert!(!restored_root.exists());
    Ok(())
}

#[test]
fn restore_workspace_reports_missing_blob_without_writing_or_deleting_backup() -> CoreResult<()> {
    let temp = TempDir::new("workspace-restore-missing-blob");
    let workspace_root = temp.path().join("workspace").join(".autov");
    let database_path = workspace_root.join("autov.db");
    {
        let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;
        unit_of_work.transaction(&mut |repositories| {
            repositories.projects().insert_project(&sample_project())?;
            repositories
                .revisions()
                .insert_revision(&sample_revision()?)?;
            Ok(())
        })?;
    }
    let mut blobs = FileBlobStore::open(&workspace_root)?;
    let first_source = temp.path().join("first.bin");
    let second_source = temp.path().join("second.bin");
    write_source(&first_source, b"first workspace blob")?;
    write_source(&second_source, b"second workspace blob")?;
    let first = blobs.put_file(&first_source)?;
    let second = blobs.put_file(&second_source)?;
    let backup_root = temp.path().join("backup");
    backup_workspace(&database_path, &workspace_root, &backup_root)?;
    let removed = backup_root.join("blobs").join(first.content_hash.as_str());
    fs::remove_file(&removed)
        .map_err(|error| CoreError::new(ErrorCode::Io, format!("remove backup blob: {error}")))?;
    let remaining = backup_root.join("blobs").join(second.content_hash.as_str());
    let restored_root = temp.path().join("restored").join(".autov");
    let error = restore_workspace(&backup_root, &restored_root)
        .expect_err("missing backup blob must be reported");
    assert_eq!(error.code, ErrorCode::BlobMissing);
    assert!(!restored_root.exists());
    assert!(remaining.is_file(), "restorable backup data must remain");
    Ok(())
}

#[test]
fn restore_workspace_rejects_blob_manifest_path_traversal_before_writing() -> CoreResult<()> {
    let temp = TempDir::new("workspace-restore-blob-manifest-traversal");
    let workspace_root = temp.path().join("workspace").join(".autov");
    let database_path = workspace_root.join("autov.db");
    {
        let mut unit_of_work = SqliteUnitOfWork::open(&database_path)?;
        unit_of_work.transaction(&mut |repositories| {
            repositories.projects().insert_project(&sample_project())?;
            repositories
                .revisions()
                .insert_revision(&sample_revision()?)?;
            Ok(())
        })?;
    }
    let mut blobs = FileBlobStore::open(&workspace_root)?;
    let source_path = temp.path().join("source.bin");
    write_source(&source_path, b"workspace blob payload")?;
    blobs.put_file(&source_path)?;
    let backup_root = temp.path().join("backup");
    backup_workspace(&database_path, &workspace_root, &backup_root)?;

    let manifest_path = backup_root.join("manifest.json");
    let mut manifest: serde_json::Value = serde_json::from_slice(
        &fs::read(&manifest_path)
            .map_err(|error| CoreError::new(ErrorCode::Io, format!("read manifest: {error}")))?,
    )
    .map_err(|error| CoreError::new(ErrorCode::Io, format!("parse manifest: {error}")))?;
    let record = manifest
        .get_mut("body")
        .and_then(|body| body.get_mut("blobs"))
        .and_then(serde_json::Value::as_array_mut)
        .and_then(|blobs| blobs.first_mut())
        .ok_or_else(|| CoreError::new(ErrorCode::Io, "backup manifest has no blob record"))?;
    record["content_hash"] = serde_json::json!("../../escaped-backup-blob");
    let body = manifest
        .get("body")
        .ok_or_else(|| CoreError::new(ErrorCode::Io, "backup manifest has no body"))?;

    #[derive(serde::Serialize)]
    struct ManifestBlob {
        content_hash: String,
        byte_len: u64,
    }
    #[derive(serde::Serialize)]
    struct ManifestBody {
        schema_version: u32,
        created_at_ms: i64,
        blobs: Vec<ManifestBlob>,
    }
    let mut serialized_blobs = Vec::new();
    for blob in body
        .get("blobs")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| CoreError::new(ErrorCode::Io, "backup manifest blobs are not an array"))?
    {
        serialized_blobs.push(ManifestBlob {
            content_hash: blob
                .get("content_hash")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| CoreError::new(ErrorCode::Io, "blob hash is missing"))?
                .to_owned(),
            byte_len: blob
                .get("byte_len")
                .and_then(serde_json::Value::as_u64)
                .ok_or_else(|| CoreError::new(ErrorCode::Io, "blob length is missing"))?,
        });
    }
    let serialized_body = ManifestBody {
        schema_version: body
            .get("schema_version")
            .and_then(serde_json::Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(|| CoreError::new(ErrorCode::Io, "manifest schema version is missing"))?,
        created_at_ms: body
            .get("created_at_ms")
            .and_then(serde_json::Value::as_i64)
            .ok_or_else(|| CoreError::new(ErrorCode::Io, "manifest timestamp is missing"))?,
        blobs: serialized_blobs,
    };
    let recomputed = ContentHash::from_bytes(
        &serde_json::to_vec(&serialized_body)
            .map_err(|error| CoreError::new(ErrorCode::Io, format!("encode body: {error}")))?,
    );
    manifest["manifest_hash"] = serde_json::json!(recomputed.as_str());
    fs::write(
        &manifest_path,
        serde_json::to_vec_pretty(&manifest)
            .map_err(|error| CoreError::new(ErrorCode::Io, format!("encode manifest: {error}")))?,
    )
    .map_err(|error| CoreError::new(ErrorCode::Io, format!("write manifest: {error}")))?;

    let restored_root = temp.path().join("restored").join(".autov");
    let escaped_blob = temp.path().join("escaped-backup-blob");
    let error = restore_workspace(&backup_root, &restored_root)
        .expect_err("a manifest path segment must never be used as a blob path");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert!(
        error.message.contains("invalid blob backup manifest"),
        "unexpected error message: {}",
        error.message
    );
    assert!(!restored_root.exists());
    assert!(!escaped_blob.exists());
    Ok(())
}

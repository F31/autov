use autov_contracts::content::{Artifact, ArtifactKind};
use autov_contracts::ids::ArtifactId;
use autov_contracts::ports::{BlobStore, UnitOfWork};
use autov_core::transaction::within_transaction;
use autov_infra::blob::BlobState;
use autov_infra::{FileBlobStore, SqliteUnitOfWork};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path =
            std::env::temp_dir().join(format!("autov-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&path)?;
        Ok(Self { path })
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn write_source(
    root: &Path,
    name: &str,
    bytes: &[u8],
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let path = root.join(name);
    std::fs::write(&path, bytes)?;
    Ok(path)
}

#[test]
fn staging_orphans_missing_and_corrupt_blobs_are_detected_and_quarantined() {
    let dir = TestDir::new("c03-blob").expect("temp dir");
    let db = dir.path.join("autov.db");
    let mut uow = SqliteUnitOfWork::open(&db).expect("open sqlite");
    let mut blobs = FileBlobStore::open(dir.path.join("blobs")).expect("blob store");

    let mut artifacts = Vec::new();
    let mut hashes = Vec::new();
    for index in 0..3 {
        let source = write_source(
            &dir.path,
            &format!("source-{index}.bin"),
            format!("payload-{index}").as_bytes(),
        )
        .expect("source file");
        let committed = blobs.put_file(&source).expect("store blob");
        assert!(blobs
            .validate(&committed.content_hash)
            .expect("validate blob"));
        hashes.push(committed.content_hash.clone());
        artifacts.push(Artifact {
            artifact_id: ArtifactId::new(format!("artifact-{index}")).expect("id"),
            content_hash: committed.content_hash,
            media_type: "application/octet-stream".to_owned(),
            byte_len: committed.byte_len,
            kind: ArtifactKind::Other,
            created_at_ms: 100 + index as i64,
        });
    }
    uow.transaction(&mut |repositories| {
        for artifact in &artifacts {
            repositories.content().insert_artifact(artifact)?;
        }
        Ok(())
    })
    .expect("register artifacts");

    // Simulate a crash after Blob publish but before DB registration.
    let orphan_source = write_source(&dir.path, "orphan.bin", b"orphan-bytes").expect("orphan");
    let _orphan = blobs.put_file(&orphan_source).expect("orphan blob");
    // Simulate a crash after staging started but before publish.
    std::fs::write(
        blobs.staging_dir().join("leftover.part"),
        b"unfinished staging data",
    )
    .expect("staging leftover");
    // A registered blob went missing and another registered blob was corrupted.
    let missing_hash = hashes[1].clone();
    let corrupt_hash = hashes[2].clone();
    std::fs::remove_file(blobs.path_for(&missing_hash).expect("missing path"))
        .expect("remove registered blob");
    std::fs::write(
        blobs.path_for(&corrupt_hash).expect("corrupt path"),
        b"corrupted bytes",
    )
    .expect("corrupt registered blob");

    let report = blobs.recover(&hashes).expect("recover blob store");
    assert!(report.verified.contains(&hashes[0]));
    assert!(report.missing.contains(&missing_hash));
    assert!(report.corrupt.contains(&corrupt_hash));
    assert!(
        report.quarantined_blobs.len() >= 2,
        "orphan and corrupt blobs are preserved"
    );
    assert!(!report.quarantined_staging.is_empty());
    assert_eq!(
        blobs.inspect(&missing_hash).expect("inspect missing"),
        BlobState::Missing
    );
    assert!(!blobs.validate(&missing_hash).expect("validate missing"));
    assert!(!blobs.validate(&corrupt_hash).expect("validate corrupt"));

    // Registration metadata is not silently rewritten by Blob recovery.
    for artifact in &artifacts {
        let stored = within_transaction(&mut uow, |repositories| {
            repositories.content().get_artifact(&artifact.artifact_id)
        })
        .expect("read artifact")
        .expect("artifact remains");
        assert_eq!(stored.content_hash, artifact.content_hash);
    }
}

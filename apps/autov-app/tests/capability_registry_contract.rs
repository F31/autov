use autov_contracts::capability::{CapabilityHealth, CapabilityId, FileSource};
use autov_contracts::content::ContentHash;
use autov_contracts::ids::{LeaseId, WorkspaceId};
use autov_contracts::job::{AttemptState, JobNodeAttempt, JobState, Lease};
use autov_core::capability_registry::{
    build_registry_snapshot, current_registry_snapshot, latest_registry_snapshot,
    list_registry_snapshots, persist_registry_snapshot,
};
use autov_core::compiler::compile_probe;
use autov_core::plan::{create_plan, start_job};
use autov_core::plan_support::{all_capability_snapshot, available_provider_builds};
use autov_core::transaction::within_transaction;
use autov_infra::SqliteUnitOfWork;
use std::collections::BTreeSet;
use std::path::PathBuf;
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

    fn database(&self) -> PathBuf {
        self.path.join("autov.db")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn workspace_id() -> WorkspaceId {
    WorkspaceId::new("default").expect("workspace id")
}

fn probe_source() -> FileSource {
    FileSource {
        path: "source.mp4".to_owned(),
        content_hash: ContentHash::from_bytes(b"source"),
        byte_len: 6,
    }
}

fn installed_default() -> BTreeSet<String> {
    available_provider_builds(false, false)
        .into_keys()
        .collect()
}

#[test]
fn registry_intersects_declared_capabilities_with_installed_providers(
) -> Result<(), Box<dyn std::error::Error>> {
    let declared = all_capability_snapshot()?;
    let busy = BTreeSet::from([CapabilityId::MediaProbe]);
    let snapshot =
        build_registry_snapshot(&declared, &installed_default(), &busy, "test-device", 1_000)?;
    let health = |capability: CapabilityId| {
        snapshot
            .entries
            .iter()
            .find(|entry| entry.capability_id == capability)
            .expect("capability entry")
            .health
    };
    assert_eq!(
        health(CapabilityId::Scene2DRender),
        CapabilityHealth::Available
    );
    assert_eq!(health(CapabilityId::MediaProbe), CapabilityHealth::Busy);
    assert_eq!(
        health(CapabilityId::MediaCompose),
        CapabilityHealth::Available
    );
    assert_eq!(
        health(CapabilityId::SourceFetch),
        CapabilityHealth::NotInstalled
    );
    assert_eq!(
        health(CapabilityId::ContentImport),
        CapabilityHealth::NotInstalled
    );
    assert!(snapshot.supports("scene2d.render"));
    assert!(!snapshot.supports("source.fetch"));
    assert!(!snapshot.supports("unknown.capability"));
    let source_fetch = snapshot
        .entries
        .iter()
        .find(|entry| entry.capability_id == CapabilityId::SourceFetch)
        .expect("source fetch entry");
    assert!(source_fetch.features.contains("network"));
    assert!(snapshot
        .entries
        .iter()
        .all(|entry| entry.device_class == "test-device"
            && entry.probe_at_ms == 1_000
            && entry.valid_until_ms.is_some()));
    assert_eq!(snapshot.declared_snapshot_hash, declared.snapshot_hash()?);
    assert_eq!(snapshot.snapshot_hash()?, snapshot.snapshot_hash()?);
    let changed = build_registry_snapshot(
        &declared,
        &installed_default(),
        &BTreeSet::new(),
        "test-device",
        1_000,
    )?;
    assert_ne!(snapshot.snapshot_hash()?, changed.snapshot_hash()?);
    Ok(())
}

#[test]
fn current_registry_marks_active_lease_capability_busy() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("capability-registry-busy")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let plan = create_plan(&mut uow, compile_probe(&workspace_id(), &probe_source())?)?;
    let started = start_job(&mut uow, &plan.plan_id, "test", "registry-busy", &[], 1_000)?;
    let node_id = "probe-1";
    let lease_id = LeaseId::new("lease-registry-busy")?;
    let expected_version = started.job.aggregate_version;
    let mut job = started.job;
    job.state = JobState::Running;
    job.aggregate_version = job.aggregate_version.saturating_add(1);
    within_transaction(&mut uow, |repositories| {
        repositories.jobs().update_job_cas(&job, expected_version)
    })?;
    within_transaction(&mut uow, |repositories| {
        repositories.jobs().insert_attempt(&JobNodeAttempt {
            job_id: job.job_id.clone(),
            plan_node_id: autov_contracts::ids::NodeId::new(node_id)?,
            attempt_no: 1,
            state: AttemptState::Running,
            lease_epoch: 1,
            lease_ref: Some(lease_id.clone()),
            checkpoint_ref: None,
            result_refs: Vec::new(),
            error: None,
            started_at_ms: Some(1_000),
            ended_at_ms: None,
        })?;
        repositories.jobs().insert_lease(&Lease {
            lease_id: lease_id.clone(),
            job_id: job.job_id.clone(),
            plan_node_id: autov_contracts::ids::NodeId::new(node_id)?,
            attempt_no: 1,
            lease_epoch: 1,
            expires_at_ms: 10_000,
        })
    })?;
    let declared = all_capability_snapshot()?;
    let snapshot = current_registry_snapshot(
        &mut uow,
        &declared,
        &installed_default(),
        "test-device",
        5_000,
    )?;
    assert_eq!(
        snapshot
            .entries
            .iter()
            .find(|entry| entry.capability_id == CapabilityId::MediaProbe)
            .expect("media probe entry")
            .health,
        CapabilityHealth::Busy
    );
    persist_registry_snapshot(&mut uow, &snapshot)?;
    let latest = latest_registry_snapshot(&mut uow)?.expect("latest snapshot");
    assert_eq!(latest.snapshot_hash()?, snapshot.snapshot_hash()?);
    let listed = list_registry_snapshots(&mut uow)?;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].snapshot_hash()?, snapshot.snapshot_hash()?);
    Ok(())
}

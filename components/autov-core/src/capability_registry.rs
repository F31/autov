//! Capability registry and health snapshots. Entries combine the declared
//! capability catalog with the providers actually installed in this Host;
//! entries absent from the installed set are reported as not installed, never
//! silently treated as supported.

use crate::plan_support::provider_id_for_capability;
use crate::transaction::within_transaction;
use autov_contracts::capability::{
    CapabilityDescriptor, CapabilityHealth, CapabilityId, CapabilityRegistryEntry,
    CapabilityRegistrySnapshot, CapabilitySnapshot, CAPABILITY_REGISTRY_SCHEMA_VERSION,
};
use autov_contracts::error::{CoreError, CoreResult};
use autov_contracts::ports::UnitOfWork;
use std::collections::BTreeSet;

const SNAPSHOT_VALIDITY_MS: i64 = 5 * 60 * 1000;

pub fn build_registry_snapshot(
    declared: &CapabilitySnapshot,
    installed_provider_ids: &BTreeSet<String>,
    busy_capabilities: &BTreeSet<CapabilityId>,
    device_class: &str,
    now_ms: i64,
) -> CoreResult<CapabilityRegistrySnapshot> {
    if now_ms <= 0 {
        return Err(CoreError::validation(
            "capability registry observation time must be positive",
        ));
    }
    if device_class.trim().is_empty() {
        return Err(CoreError::validation(
            "capability registry device class must not be empty",
        ));
    }
    let declared_hash = declared.snapshot_hash()?;
    let mut entries = Vec::new();
    for descriptor in &declared.capabilities {
        let provider_id = provider_id_for_capability(descriptor.capability_id);
        let build = declared
            .provider_builds
            .iter()
            .find(|build| build.provider_id == provider_id)
            .ok_or_else(|| {
                CoreError::validation(format!(
                    "declared capability {} has no provider build for {provider_id}",
                    descriptor.capability_id.as_str()
                ))
            })?;
        let health = if !installed_provider_ids.contains(provider_id) {
            CapabilityHealth::NotInstalled
        } else if busy_capabilities.contains(&descriptor.capability_id) {
            CapabilityHealth::Busy
        } else {
            CapabilityHealth::Available
        };
        entries.push(CapabilityRegistryEntry {
            capability_id: descriptor.capability_id,
            provider_id: build.provider_id.clone(),
            provider_version: build.version.clone(),
            build_hash: build.build_hash.clone(),
            health,
            features: features_for(descriptor),
            video_encoders: None,
            device_class: device_class.to_owned(),
            probe_at_ms: now_ms,
            valid_until_ms: now_ms.checked_add(SNAPSHOT_VALIDITY_MS),
        });
    }
    let snapshot = CapabilityRegistrySnapshot {
        schema_version: CAPABILITY_REGISTRY_SCHEMA_VERSION,
        captured_at_ms: now_ms,
        device_class: device_class.to_owned(),
        declared_snapshot_hash: declared_hash,
        entries,
    };
    snapshot.validate()?;
    Ok(snapshot)
}

pub fn attach_video_encoder_report(
    mut snapshot: CapabilityRegistrySnapshot,
    report: &autov_contracts::media_encoder::VideoEncoderCapabilityReport,
) -> CoreResult<CapabilityRegistrySnapshot> {
    let Some(entry) = snapshot
        .entries
        .iter_mut()
        .find(|entry| entry.capability_id == CapabilityId::MediaOps)
    else {
        return Err(CoreError::new(
            autov_contracts::error::ErrorCode::UnsupportedCapability,
            "capability registry has no media.ops entry for encoder report",
        ));
    };
    entry.video_encoders = Some(report.clone());
    snapshot.validate()?;
    Ok(snapshot)
}

/// Builds the current snapshot and marks capabilities whose Plan nodes hold an
/// active lease as busy. Missing optional providers remain visible as
/// `NotInstalled`.
pub fn current_registry_snapshot(
    uow: &mut dyn UnitOfWork,
    declared: &CapabilitySnapshot,
    installed_provider_ids: &BTreeSet<String>,
    device_class: &str,
    now_ms: i64,
) -> CoreResult<CapabilityRegistrySnapshot> {
    within_transaction(uow, |repositories| {
        let mut busy = BTreeSet::new();
        for lease in repositories.jobs().list_active_leases()? {
            let Some(job) = repositories.jobs().get_job(&lease.job_id)? else {
                continue;
            };
            let Some(plan) = repositories.plans().get_plan(&job.plan_id)? else {
                continue;
            };
            if let Some(node) = plan
                .contract
                .graph
                .nodes
                .iter()
                .find(|node| node.node_id == lease.plan_node_id)
            {
                busy.insert(node.capability);
            }
        }
        build_registry_snapshot(
            declared,
            installed_provider_ids,
            &busy,
            device_class,
            now_ms,
        )
    })
}

pub fn persist_registry_snapshot(
    uow: &mut dyn UnitOfWork,
    snapshot: &CapabilityRegistrySnapshot,
) -> CoreResult<()> {
    within_transaction(uow, |repositories| {
        repositories
            .capabilities()
            .insert_capability_snapshot(snapshot)
    })
}

pub fn latest_registry_snapshot(
    uow: &mut dyn UnitOfWork,
) -> CoreResult<Option<CapabilityRegistrySnapshot>> {
    within_transaction(uow, |repositories| {
        repositories.capabilities().latest_capability_snapshot()
    })
}

pub fn list_registry_snapshots(
    uow: &mut dyn UnitOfWork,
) -> CoreResult<Vec<CapabilityRegistrySnapshot>> {
    within_transaction(uow, |repositories| {
        repositories.capabilities().list_capability_snapshots()
    })
}

fn features_for(descriptor: &CapabilityDescriptor) -> BTreeSet<String> {
    let mut features = BTreeSet::new();
    if descriptor.supports_cancel {
        features.insert("cancel".to_owned());
    }
    match descriptor.capability_id {
        CapabilityId::Scene2DRender => {
            features.insert("frame_sequence".to_owned());
        }
        CapabilityId::MediaProbe => {
            features.insert("stream_probe".to_owned());
        }
        CapabilityId::MediaCompose => {
            features.insert("frame_encode".to_owned());
        }
        CapabilityId::MediaOps => {
            features.insert("media_ops".to_owned());
        }
        CapabilityId::SourceFetch => {
            features.insert("network".to_owned());
        }
        CapabilityId::ContentImport => {
            features.insert("local_file".to_owned());
        }
    }
    features
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan_support::{all_capability_snapshot, default_provider_builds};
    use autov_contracts::media_encoder::{
        VideoEncoderCapabilityReport, VideoEncoderKind, VideoEncoderProbe,
    };

    #[test]
    fn attach_video_encoder_report_updates_media_ops_snapshot_hash() {
        let declared = all_capability_snapshot().expect("declared capabilities");
        let installed = default_provider_builds()
            .into_keys()
            .collect::<BTreeSet<_>>();
        let snapshot = build_registry_snapshot(
            &declared,
            &installed,
            &BTreeSet::new(),
            "test-device",
            1_000,
        )
        .expect("registry snapshot");
        let report = VideoEncoderCapabilityReport {
            software_default: "libopenh264".to_owned(),
            software_listed: true,
            software_probe_ok: true,
            encoders: vec![VideoEncoderProbe {
                encoder: "libopenh264".to_owned(),
                kind: VideoEncoderKind::Software,
                listed: true,
                encode_probe_ok: Some(true),
                detail: None,
            }],
        };
        let attached =
            attach_video_encoder_report(snapshot.clone(), &report).expect("attach encoder report");
        let entry = attached
            .entries
            .iter()
            .find(|entry| entry.capability_id == CapabilityId::MediaOps)
            .expect("media.ops registry entry");
        assert_eq!(entry.video_encoders, Some(report));
        assert_ne!(
            attached.snapshot_hash().expect("attached snapshot hash"),
            snapshot.snapshot_hash().expect("original snapshot hash")
        );
    }
}

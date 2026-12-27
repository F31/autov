use autov_contracts::capability::{
    CapabilityDescriptor, CapabilityHealth, CapabilityId, CapabilityRegistryEntry,
    CapabilityRegistrySnapshot, CapabilitySnapshot, ProviderBuild,
    CAPABILITY_REGISTRY_SCHEMA_VERSION,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::observation::{
    CapabilityDisclosureBody, CapabilityDisclosureLevel, CapabilityDisclosureRequest,
};
use autov_core::capability_disclosure::capability_disclosure;

fn build_hash() -> ContentHash {
    ContentHash::from_bytes(b"source-fetch-build-1")
}

fn declared() -> CapabilitySnapshot {
    CapabilitySnapshot {
        schema_version: 1,
        capabilities: vec![CapabilityDescriptor {
            capability_id: CapabilityId::SourceFetch,
            version: "1".to_owned(),
            input_type: "SourceFetchRequest".to_owned(),
            output_type: "SourceFetchResult".to_owned(),
            supports_cancel: true,
        }],
        provider_builds: vec![ProviderBuild {
            provider_id: "source-fetch".to_owned(),
            version: "1".to_owned(),
            build_hash: build_hash(),
        }],
    }
}

fn registry(declared: &CapabilitySnapshot, health: CapabilityHealth) -> CapabilityRegistrySnapshot {
    CapabilityRegistrySnapshot {
        schema_version: CAPABILITY_REGISTRY_SCHEMA_VERSION,
        captured_at_ms: 1_000,
        device_class: "windows-test".to_owned(),
        declared_snapshot_hash: declared.snapshot_hash().expect("declared snapshot hash"),
        entries: vec![CapabilityRegistryEntry {
            capability_id: CapabilityId::SourceFetch,
            provider_id: "source-fetch".to_owned(),
            provider_version: "1".to_owned(),
            build_hash: build_hash(),
            health,
            features: ["cancel", "network"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            video_encoders: None,
            device_class: "windows-test".to_owned(),
            probe_at_ms: 1_000,
            valid_until_ms: Some(2_000),
        }],
    }
}

fn request(
    level: CapabilityDisclosureLevel,
    expected_version: Option<&str>,
    expected_build_hash: Option<ContentHash>,
) -> CapabilityDisclosureRequest {
    CapabilityDisclosureRequest {
        capability_id: CapabilityId::SourceFetch,
        level,
        expected_version: expected_version.map(str::to_owned),
        expected_build_hash,
    }
}

#[test]
fn l0_l1_and_l2_disclose_the_current_catalog() {
    let declared = declared();
    let registry = registry(&declared, CapabilityHealth::Available);
    let l0 = capability_disclosure(
        &declared,
        &registry,
        &request(CapabilityDisclosureLevel::L0, None, None),
    )
    .expect("L0 disclosure");
    assert_eq!(l0.contract.version, "1");
    assert_eq!(l0.contract.health, CapabilityHealth::Available);
    match l0.body {
        CapabilityDisclosureBody::L0 { purpose } => {
            assert!(purpose.contains("direct-link source"));
        }
        other => panic!("expected L0 body, got {other:?}"),
    }

    let l1 = capability_disclosure(
        &declared,
        &registry,
        &request(CapabilityDisclosureLevel::L1, None, None),
    )
    .expect("L1 disclosure");
    match l1.body {
        CapabilityDisclosureBody::L1 {
            input_type,
            output_type,
            supports_cancel,
            ..
        } => {
            assert_eq!(input_type, "SourceFetchRequest");
            assert_eq!(output_type, "SourceFetchResult");
            assert!(supports_cancel);
        }
        other => panic!("expected L1 body, got {other:?}"),
    }

    let l2 = capability_disclosure(
        &declared,
        &registry,
        &request(CapabilityDisclosureLevel::L2, None, None),
    )
    .expect("L2 disclosure");
    match l2.body {
        CapabilityDisclosureBody::L2 { full_schema } => {
            assert!(full_schema.is_object());
            assert!(full_schema.get("properties").is_some());
            assert!(full_schema
                .get("properties")
                .and_then(|properties| properties.get("url"))
                .is_some());
        }
        other => panic!("expected L2 body, got {other:?}"),
    }
}

#[test]
fn request_pins_version_and_build_hash() {
    let declared = declared();
    let registry = registry(&declared, CapabilityHealth::Available);
    let stale_version = capability_disclosure(
        &declared,
        &registry,
        &request(CapabilityDisclosureLevel::L0, Some("2"), Some(build_hash())),
    )
    .expect_err("version mismatch must fail");
    assert_eq!(stale_version.code, ErrorCode::ValidationFailed);
    assert_eq!(
        stale_version
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("stale_version"))
    );

    let stale_hash = capability_disclosure(
        &declared,
        &registry,
        &request(
            CapabilityDisclosureLevel::L1,
            Some("1"),
            Some(ContentHash::from_bytes(b"other-build")),
        ),
    )
    .expect_err("build hash mismatch must fail");
    assert_eq!(stale_hash.code, ErrorCode::ValidationFailed);
    assert_eq!(
        stale_hash
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("stale_build_hash"))
    );
}

#[test]
fn undeclared_capability_and_catalog_mismatch_are_rejected() {
    let declared = declared();
    let registry = registry(&declared, CapabilityHealth::NotInstalled);
    let error = capability_disclosure(
        &declared,
        &registry,
        &CapabilityDisclosureRequest {
            capability_id: CapabilityId::MediaProbe,
            level: CapabilityDisclosureLevel::L0,
            expected_version: None,
            expected_build_hash: None,
        },
    )
    .expect_err("undeclared capability must fail");
    assert_eq!(error.code, ErrorCode::NotFound);

    let mut mismatched = registry;
    mismatched.declared_snapshot_hash = ContentHash::from_bytes(b"other-catalog");
    let error = capability_disclosure(
        &declared,
        &mismatched,
        &request(CapabilityDisclosureLevel::L0, None, None),
    )
    .expect_err("catalog mismatch must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("declared_snapshot_mismatch"))
    );
}

#[test]
fn not_installed_health_is_preserved_in_the_disclosure() {
    let declared = declared();
    let registry = registry(&declared, CapabilityHealth::NotInstalled);
    let disclosure = capability_disclosure(
        &declared,
        &registry,
        &request(CapabilityDisclosureLevel::L0, None, None),
    )
    .expect("L0 disclosure for not-installed capability");
    assert_eq!(disclosure.contract.health, CapabilityHealth::NotInstalled);
}

use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::PackId;
use autov_contracts::pack_lifecycle::{
    probe_capability_pack_compatibility, verify_capability_pack_release,
    CapabilityPackInstallRecord, CapabilityPackLifecycleState, CapabilityPackSupplyChain,
    HostSkillInstallRecord,
};
use std::collections::BTreeSet;

fn supply_chain() -> CapabilityPackSupplyChain {
    CapabilityPackSupplyChain {
        license_identifier: "Apache-2.0".to_owned(),
        license_notice: Some("notice".to_owned()),
        sbom_hash: ContentHash::from_bytes(b"sbom"),
    }
}

#[test]
fn host_skill_install_record_uses_the_same_lifecycle() {
    let mut skill = HostSkillInstallRecord::install(
        "autov-video".to_owned(),
        "1.0.0".to_owned(),
        ContentHash::from_bytes(b"skill"),
        supply_chain(),
        2_000,
    )
    .expect("skill install");
    assert_eq!(skill.state, CapabilityPackLifecycleState::Enabled);
    skill
        .transition(CapabilityPackLifecycleState::Disabled, 2_100)
        .expect("disable skill");
    skill
        .transition(CapabilityPackLifecycleState::Enabled, 2_200)
        .expect("enable skill");
    let error = HostSkillInstallRecord::install(
        " ".to_owned(),
        "1.0.0".to_owned(),
        ContentHash::from_bytes(b"skill"),
        supply_chain(),
        2_000,
    )
    .expect_err("skill id required");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    skill
        .transition(CapabilityPackLifecycleState::Disabled, 2_300)
        .expect("disable skill");
    let error = skill
        .transition(CapabilityPackLifecycleState::Enabled, 2_200)
        .expect_err("time must not go backwards");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

#[test]
fn capability_pack_compatibility_and_release_hashes_are_checked() {
    let required = ["3d.pack".to_owned(), "gltf".to_owned()]
        .into_iter()
        .collect::<BTreeSet<_>>();
    let available = ["3d.pack".to_owned()].into_iter().collect::<BTreeSet<_>>();
    let report = probe_capability_pack_compatibility(&required, &available);
    assert!(!report.compatible);
    assert!(report.missing_features.contains("gltf"));
    let supported = probe_capability_pack_compatibility(&required, &required);
    assert!(supported.compatible);

    let manifest = ContentHash::from_bytes(b"manifest");
    let sbom = ContentHash::from_bytes(b"sbom");
    verify_capability_pack_release("1.0.0", "1.0.0", &manifest, &manifest, &sbom, &sbom)
        .expect("exact release verifies");
    let error =
        verify_capability_pack_release("1.0.0", "1.0.1", &manifest, &manifest, &sbom, &sbom)
            .expect_err("version mismatch rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    let error = verify_capability_pack_release(
        "1.0.0",
        "1.0.0",
        &manifest,
        &ContentHash::from_bytes(b"tampered"),
        &sbom,
        &sbom,
    )
    .expect_err("content hash mismatch rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    let error = verify_capability_pack_release(
        "1.0.0",
        "1.0.0",
        &manifest,
        &manifest,
        &sbom,
        &ContentHash::from_bytes(b"other-sbom"),
    )
    .expect_err("SBOM mismatch rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

#[test]
fn capability_pack_supply_chain_files_are_verified() {
    let sbom_bytes = b"{\"bomFormat\":\"CycloneDX\"}";
    let chain = CapabilityPackSupplyChain {
        license_identifier: "Apache-2.0".to_owned(),
        license_notice: None,
        sbom_hash: ContentHash::from_bytes(sbom_bytes),
    };
    chain
        .verify_files(b"Apache License 2.0", sbom_bytes)
        .expect("matching supply chain files verify");
    let error = chain
        .verify_files(b"   ", sbom_bytes)
        .expect_err("empty license rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    let error = chain
        .verify_files(b"Apache License 2.0", b"tampered sbom")
        .expect_err("tampered SBOM rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

#[test]
fn capability_pack_lifecycle_is_reversible_until_uninstalled() {
    let mut record = CapabilityPackInstallRecord::install(
        PackId::new("pack-three-d").expect("pack id"),
        "1.0.0".to_owned(),
        ContentHash::from_bytes(b"manifest"),
        supply_chain(),
        1_000,
    )
    .expect("install record");
    assert_eq!(record.state, CapabilityPackLifecycleState::Enabled);
    record
        .transition(CapabilityPackLifecycleState::Disabled, 1_100)
        .expect("disable");
    record
        .transition(CapabilityPackLifecycleState::Enabled, 1_200)
        .expect("re-enable");
    record
        .transition(CapabilityPackLifecycleState::Uninstalled, 1_300)
        .expect("uninstall");
    let error = record
        .transition(CapabilityPackLifecycleState::Enabled, 1_400)
        .expect_err("uninstalled pack is terminal");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

#[test]
fn capability_pack_supply_chain_requires_license_and_positive_time() {
    let error = CapabilityPackSupplyChain {
        license_identifier: " ".to_owned(),
        license_notice: None,
        sbom_hash: ContentHash::from_bytes(b"sbom"),
    }
    .validate()
    .expect_err("license is required");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    let error = CapabilityPackInstallRecord::install(
        PackId::new("pack-three-d").expect("pack id"),
        "1.0.0".to_owned(),
        ContentHash::from_bytes(b"manifest"),
        supply_chain(),
        0,
    )
    .expect_err("time must be positive");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

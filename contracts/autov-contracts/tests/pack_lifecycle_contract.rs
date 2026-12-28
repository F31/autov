use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::PackId;
use autov_contracts::pack_lifecycle::{
    CapabilityPackInstallRecord, CapabilityPackLifecycleState, CapabilityPackSupplyChain,
};

fn supply_chain() -> CapabilityPackSupplyChain {
    CapabilityPackSupplyChain {
        license_identifier: "Apache-2.0".to_owned(),
        license_notice: Some("notice".to_owned()),
        sbom_hash: ContentHash::from_bytes(b"sbom"),
    }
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

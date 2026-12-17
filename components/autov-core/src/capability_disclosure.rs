//! Adapters that project the current declared capability catalog and registry
//! entries into L0/L1 disclosure contracts. L2 remains unavailable until a
//! provider exports its complete parameter schema; this adapter never
//! fabricates one from type names.

use autov_contracts::capability::{CapabilityId, CapabilityRegistrySnapshot, CapabilitySnapshot};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::observation::{
    CapabilityContractRef, CapabilityDisclosure, CapabilityDisclosureBody,
    CapabilityDisclosureLevel, CapabilityDisclosureRequest,
};

pub fn capability_disclosure(
    declared: &CapabilitySnapshot,
    registry: &CapabilityRegistrySnapshot,
    request: &CapabilityDisclosureRequest,
) -> CoreResult<CapabilityDisclosure> {
    request.validate()?;
    registry.validate()?;
    let declared_hash = declared.snapshot_hash()?;
    if registry.declared_snapshot_hash != declared_hash {
        return Err(rejected(
            ErrorCode::ValidationFailed,
            "capability registry was built from a different declared catalog",
            "declared_snapshot_mismatch",
        ));
    }
    let descriptor = declared
        .capabilities
        .iter()
        .find(|descriptor| descriptor.capability_id == request.capability_id)
        .ok_or_else(|| {
            rejected(
                ErrorCode::NotFound,
                "requested capability is not declared",
                "capability_not_declared",
            )
        })?;
    let entry = registry
        .entries
        .iter()
        .find(|entry| entry.capability_id == request.capability_id)
        .ok_or_else(|| {
            rejected(
                ErrorCode::NotFound,
                "requested capability has no registry entry",
                "capability_not_registered",
            )
        })?;
    let contract = CapabilityContractRef {
        capability_id: request.capability_id,
        version: descriptor.version.clone(),
        build_hash: entry.build_hash.clone(),
        health: entry.health,
    };
    let body = match request.level {
        CapabilityDisclosureLevel::L0 => CapabilityDisclosureBody::L0 {
            purpose: capability_purpose(request.capability_id).to_owned(),
        },
        CapabilityDisclosureLevel::L1 => CapabilityDisclosureBody::L1 {
            summary: capability_purpose(request.capability_id).to_owned(),
            input_type: descriptor.input_type.clone(),
            output_type: descriptor.output_type.clone(),
            supports_cancel: descriptor.supports_cancel,
        },
        CapabilityDisclosureLevel::L2 => {
            return Err(rejected(
                ErrorCode::UnsupportedOperation,
                "L2 full parameter schema is not exported by the current provider contract",
                "l2_schema_unavailable",
            ));
        }
    };
    let disclosure = CapabilityDisclosure { contract, body };
    disclosure.validate()?;
    request.validate_against(&disclosure)?;
    Ok(disclosure)
}

fn capability_purpose(capability_id: CapabilityId) -> &'static str {
    match capability_id {
        CapabilityId::Scene2DRender => {
            "Render a reviewed 2D composition into deterministic frame sequences"
        }
        CapabilityId::MediaProbe => "Probe a media source and report stream metadata",
        CapabilityId::MediaCompose => "Encode rendered frames into a video media artifact",
        CapabilityId::SourceFetch => "Fetch an authorized direct-link source into managed staging",
        CapabilityId::ContentImport => "Import a local source file into managed content",
    }
}

fn rejected(code: ErrorCode, message: &str, reason: &str) -> CoreError {
    CoreError::new(code, message)
        .with_stage("capability.disclosure")
        .with_details(serde_json::json!({ "reason": reason }))
}

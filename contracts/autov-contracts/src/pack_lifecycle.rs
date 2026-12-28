use crate::content::ContentHash;
use crate::error::{CoreError, CoreResult};
use crate::ids::PackId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CapabilityPackSupplyChain {
    pub license_identifier: String,
    #[serde(default)]
    pub license_notice: Option<String>,
    pub sbom_hash: ContentHash,
}

impl CapabilityPackSupplyChain {
    pub fn validate(&self) -> CoreResult<()> {
        if self.license_identifier.trim().is_empty() {
            return Err(CoreError::validation(
                "capability pack requires a non-empty license identifier",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityPackLifecycleState {
    Enabled,
    Disabled,
    Uninstalled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CapabilityPackInstallRecord {
    pub pack_id: PackId,
    pub version: String,
    pub content_hash: ContentHash,
    pub supply_chain: CapabilityPackSupplyChain,
    pub state: CapabilityPackLifecycleState,
    pub installed_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CapabilityPackCompatibilityReport {
    pub compatible: bool,
    pub missing_features: BTreeSet<String>,
}

pub fn probe_capability_pack_compatibility(
    required_features: &BTreeSet<String>,
    available_features: &BTreeSet<String>,
) -> CapabilityPackCompatibilityReport {
    let missing_features = required_features
        .difference(available_features)
        .cloned()
        .collect::<BTreeSet<_>>();
    CapabilityPackCompatibilityReport {
        compatible: missing_features.is_empty(),
        missing_features,
    }
}

pub fn verify_capability_pack_release(
    expected_version: &str,
    actual_version: &str,
    expected_content_hash: &ContentHash,
    actual_content_hash: &ContentHash,
    expected_sbom_hash: &ContentHash,
    actual_sbom_hash: &ContentHash,
) -> CoreResult<()> {
    if expected_version.trim().is_empty()
        || expected_version != actual_version
        || expected_content_hash != actual_content_hash
        || expected_sbom_hash != actual_sbom_hash
    {
        return Err(CoreError::validation(
            "capability pack release version, content hash, or SBOM hash does not match",
        ));
    }
    Ok(())
}

impl CapabilityPackInstallRecord {
    pub fn install(
        pack_id: PackId,
        version: String,
        content_hash: ContentHash,
        supply_chain: CapabilityPackSupplyChain,
        now_ms: i64,
    ) -> CoreResult<Self> {
        if version.trim().is_empty() || now_ms <= 0 {
            return Err(CoreError::validation(
                "capability pack install requires version and positive time",
            ));
        }
        supply_chain.validate()?;
        Ok(Self {
            pack_id,
            version,
            content_hash,
            supply_chain,
            state: CapabilityPackLifecycleState::Enabled,
            installed_at_ms: now_ms,
            updated_at_ms: now_ms,
        })
    }

    pub fn transition(
        &mut self,
        next: CapabilityPackLifecycleState,
        now_ms: i64,
    ) -> CoreResult<()> {
        if now_ms < self.updated_at_ms {
            return Err(CoreError::validation(
                "capability pack transition time must not go backwards",
            ));
        }
        let allowed = match (self.state, next) {
            (CapabilityPackLifecycleState::Enabled, CapabilityPackLifecycleState::Enabled)
            | (CapabilityPackLifecycleState::Disabled, CapabilityPackLifecycleState::Disabled)
            | (
                CapabilityPackLifecycleState::Uninstalled,
                CapabilityPackLifecycleState::Uninstalled,
            ) => true,
            (
                CapabilityPackLifecycleState::Enabled,
                CapabilityPackLifecycleState::Disabled | CapabilityPackLifecycleState::Uninstalled,
            ) => true,
            (
                CapabilityPackLifecycleState::Disabled,
                CapabilityPackLifecycleState::Enabled | CapabilityPackLifecycleState::Uninstalled,
            ) => true,
            (CapabilityPackLifecycleState::Uninstalled, _) => false,
        };
        if !allowed {
            return Err(CoreError::validation(
                "capability pack lifecycle transition is not allowed",
            ));
        }
        self.state = next;
        self.updated_at_ms = now_ms;
        Ok(())
    }
}

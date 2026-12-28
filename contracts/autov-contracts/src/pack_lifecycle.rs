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

    pub fn verify_files(&self, license_bytes: &[u8], sbom_bytes: &[u8]) -> CoreResult<()> {
        self.validate()?;
        let license_text = std::str::from_utf8(license_bytes).map_err(|_| {
            CoreError::validation("capability pack license file must be valid UTF-8")
        })?;
        if license_text.trim().is_empty() {
            return Err(CoreError::validation(
                "capability pack license file must not be empty",
            ));
        }
        if ContentHash::from_bytes(sbom_bytes) != self.sbom_hash {
            return Err(CoreError::validation(
                "capability pack SBOM bytes do not match supply chain hash",
            ));
        }
        Ok(())
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityPackLifecycleState {
    #[default]
    Enabled,
    Disabled,
    Uninstalled,
}

impl CapabilityPackLifecycleState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Enabled => "enabled",
            Self::Disabled => "disabled",
            Self::Uninstalled => "uninstalled",
        }
    }
}

pub fn transition_capability_pack_lifecycle(
    current: CapabilityPackLifecycleState,
    next: CapabilityPackLifecycleState,
) -> CoreResult<CapabilityPackLifecycleState> {
    use CapabilityPackLifecycleState as State;
    let allowed = matches!(
        (current, next),
        (
            State::Enabled,
            State::Enabled | State::Disabled | State::Uninstalled
        ) | (
            State::Disabled,
            State::Disabled | State::Enabled | State::Uninstalled
        ) | (State::Uninstalled, State::Uninstalled)
    );
    if !allowed {
        return Err(CoreError::validation(
            "capability pack lifecycle transition is not allowed",
        ));
    }
    Ok(next)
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
pub struct HostSkillInstallRecord {
    pub skill_id: String,
    pub version: String,
    pub content_hash: ContentHash,
    pub supply_chain: CapabilityPackSupplyChain,
    pub state: CapabilityPackLifecycleState,
    pub installed_at_ms: i64,
    pub updated_at_ms: i64,
}

impl HostSkillInstallRecord {
    pub fn install(
        skill_id: String,
        version: String,
        content_hash: ContentHash,
        supply_chain: CapabilityPackSupplyChain,
        now_ms: i64,
    ) -> CoreResult<Self> {
        if skill_id.trim().is_empty()
            || skill_id.len() > 128
            || version.trim().is_empty()
            || now_ms <= 0
        {
            return Err(CoreError::validation(
                "host skill install requires skill id, version, and positive time",
            ));
        }
        supply_chain.validate()?;
        Ok(Self {
            skill_id,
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
                "host skill transition time must not go backwards",
            ));
        }
        self.state = transition_capability_pack_lifecycle(self.state, next)?;
        self.updated_at_ms = now_ms;
        Ok(())
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.skill_id.trim().is_empty()
            || self.skill_id.len() > 128
            || self.version.trim().is_empty()
            || self.installed_at_ms <= 0
            || self.updated_at_ms < self.installed_at_ms
        {
            return Err(CoreError::validation(
                "host skill install record is invalid",
            ));
        }
        self.supply_chain.validate()
    }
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
        self.state = transition_capability_pack_lifecycle(self.state, next)?;
        self.updated_at_ms = now_ms;
        Ok(())
    }
}

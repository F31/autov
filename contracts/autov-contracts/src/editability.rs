//! Bounded E1/E2/E3 editability declarations for reviewed components.
//!
//! Editability is expressed as an explicit operation set. Levels summarize
//! which kinds of operations a component supports but never replace the
//! operation checks: every actual command is validated against the declared
//! operations and the component template/slot schema.

use crate::error::{CoreError, CoreResult, ErrorCode};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditabilityLevel {
    E1,
    E2,
    E3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentEditOperation {
    SetSlot,
    SetDataRef,
    SetStyleOverride,
    SetAnimationIntent,
    OverrideTransform,
    OverrideOpacity,
    OverrideText,
    OverrideColor,
    OverrideWidth,
    OverrideHeight,
    OverrideCornerRadius,
    OverrideAsset,
}

impl ComponentEditOperation {
    /// E1 covers direct object properties and data binding; E2 covers public
    /// parameter edits that re-expand the fixed template.
    pub const fn is_e1(self) -> bool {
        matches!(
            self,
            Self::SetDataRef
                | Self::OverrideTransform
                | Self::OverrideOpacity
                | Self::OverrideText
                | Self::OverrideColor
                | Self::OverrideWidth
                | Self::OverrideHeight
                | Self::OverrideCornerRadius
                | Self::OverrideAsset
        )
    }

    pub const fn is_e2(self) -> bool {
        matches!(
            self,
            Self::SetSlot | Self::SetStyleOverride | Self::SetAnimationIntent
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ComponentEditability {
    #[serde(default)]
    pub levels: BTreeSet<EditabilityLevel>,
    #[serde(default)]
    pub operations: BTreeSet<ComponentEditOperation>,
}

impl ComponentEditability {
    pub fn has_operation(&self, operation: ComponentEditOperation) -> bool {
        self.operations.contains(&operation)
    }

    /// Component packs are fixed template references (E2) and may additionally
    /// expose E1 object-level operations. E3 media-only objects are represented
    /// by native fixed media and are not claimed by component packs in this
    /// slice.
    pub fn validate(&self) -> CoreResult<()> {
        if self.levels.is_empty() {
            return Err(editability_error(
                "component editability must declare at least one level",
                "editability_levels_missing",
            ));
        }
        if self.levels.contains(&EditabilityLevel::E3) {
            return Err(editability_error(
                "component packs cannot claim E3 media-only editability",
                "editability_level_unsupported",
            ));
        }
        if !self.levels.contains(&EditabilityLevel::E2) {
            return Err(editability_error(
                "component editability must include E2 template/parameter editability",
                "editability_missing_e2",
            ));
        }
        let has_e1 = self.operations.iter().any(|operation| operation.is_e1());
        if self.levels.contains(&EditabilityLevel::E1) != has_e1 {
            return Err(editability_error(
                "editability level E1 must match the declared object-level operations",
                "editability_level_mismatch",
            ));
        }
        Ok(())
    }

    /// Effective operations for legacy manifests that predate the declaration:
    /// only previously available parameter/data edits are granted, never the
    /// newer manual-override operations.
    pub fn legacy(operations: impl IntoIterator<Item = ComponentEditOperation>) -> Self {
        let operations = operations.into_iter().collect::<BTreeSet<_>>();
        let mut levels = BTreeSet::new();
        levels.insert(EditabilityLevel::E2);
        if operations.iter().any(|operation| operation.is_e1()) {
            levels.insert(EditabilityLevel::E1);
        }
        Self { levels, operations }
    }
}

fn editability_error(message: &str, reason: &str) -> CoreError {
    CoreError::new(ErrorCode::ValidationFailed, message)
        .with_stage("component.editability")
        .with_details(serde_json::json!({ "reason": reason }))
}

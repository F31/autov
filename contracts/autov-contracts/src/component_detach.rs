//! Component detach preview and loss-report contract.
//!
//! Detach materializes one component instance into native layers and
//! animations. It is a semantic change: parameterization, pack version
//! tracking, data binding and component-scoped semantic targets are not
//! carried by the native objects. The preview is immutable evidence for an
//! explicit confirmation before the new Revision is committed; the old
//! Revision remains independently expandable.

use crate::component::ComponentInstance;
use crate::composition::{Animation, Layer, ManualLock};
use crate::content::ContentHash;
use crate::illustration::IllustrationKind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComponentDetachPreview {
    pub instance: ComponentInstance,
    pub layers: Vec<Layer>,
    pub animations: Vec<Animation>,
    #[serde(default)]
    pub removed_manual_locks: Vec<ManualLock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub illustration: Option<IllustrationKind>,
    #[serde(default)]
    pub losses: Vec<ComponentDetachLoss>,
    pub preview_hash: ContentHash,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComponentDetachLoss {
    pub kind: ComponentDetachLossKind,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentDetachLossKind {
    SlotParameterization,
    DatasetBinding,
    PackVersionPin,
    StableSubobjectMapping,
    EditabilityLevel,
    ComponentManualLocks,
    ManualOverrides,
    StyleOverride,
    AnimationIntent,
}

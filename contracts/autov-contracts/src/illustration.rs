//! Presentation markers for bounded illustrative content.
//!
//! 2.5D is a subset of the 2D renderer, not real depth. The marker records
//! that a component or composition is an explicitly illustrative 2.5D
//! composition so plans, previews and samples do not misrepresent it as real
//! 3D or as a 3D acceptance result.

use serde::{Deserialize, Serialize};

pub const FEATURE_2_5D: &str = "2.5d";

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum IllustrationKind {
    #[serde(rename = "isometric_2_5d")]
    Isometric2p5d,
}

impl IllustrationKind {
    /// Short marker for UI and sample metadata.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Isometric2p5d => "2.5D isometric illustration",
        }
    }

    /// Notice that exported samples must carry for this illustration kind.
    pub const fn notice(self) -> &'static str {
        match self {
            Self::Isometric2p5d => "2.5D illustration only; not real 3D depth or 3D acceptance",
        }
    }

    /// An illustration marker never claims real 3D capability.
    pub const fn is_real_3d(self) -> bool {
        false
    }
}

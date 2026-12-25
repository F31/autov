use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};

/// A rectangle in normalized canvas coordinates: `[x, x + width) × [y, y + height)`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NormalizedRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl NormalizedRect {
    pub fn validate(&self) -> CoreResult<()> {
        if [self.x, self.y, self.width, self.height]
            .iter()
            .any(|value| !value.is_finite())
        {
            return Err(CoreError::validation(
                "normalized rectangle values must be finite",
            ));
        }
        if self.x < 0.0
            || self.y < 0.0
            || self.width <= 0.0
            || self.height <= 0.0
            || self.x + self.width > 1.0
            || self.y + self.height > 1.0
        {
            return Err(CoreError::validation(
                "normalized rectangle must be inside the unit canvas with positive size",
            ));
        }
        Ok(())
    }
}

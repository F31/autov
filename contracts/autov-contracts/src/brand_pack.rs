//! Versioned BrandPack manifest contract.
//!
//! Brand packs are declarative style/resource declarations. They never carry
//! executable code or network access and are separate from ComponentPack.

use crate::canonical::canonical_hash;
use crate::capability::FontResource;
use crate::component_pack::{ComponentPackLicense, MAX_COMPONENT_PACK_MANIFEST_BYTES};
use crate::composition::Color;
use crate::content::{AssetRef, ContentHash};
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::PackId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const BRAND_PACK_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplatePackPin {
    pub pack_id: PackId,
    pub version: String,
    pub template_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrandSafeArea {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrandSubtitleStyle {
    pub font_family: String,
    pub font_size: f32,
    pub color: Color,
    pub outline_color: Color,
    pub outline_width: f32,
    pub safe_area: BrandSafeArea,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrandCoverRule {
    pub width: u32,
    pub height: u32,
    pub safe_area: BrandSafeArea,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrandPackManifest {
    pub schema_version: u32,
    pub pack_id: PackId,
    pub version: String,
    pub license: ComponentPackLicense,
    #[serde(default)]
    pub allowed_features: BTreeSet<String>,
    pub logo: AssetRef,
    pub colors: Vec<Color>,
    pub fonts: Vec<FontResource>,
    #[serde(default)]
    pub intro: Vec<TemplatePackPin>,
    #[serde(default)]
    pub outro: Vec<TemplatePackPin>,
    pub subtitle: BrandSubtitleStyle,
    pub cover: BrandCoverRule,
    pub safe_area: BrandSafeArea,
}

impl BrandPackManifest {
    pub fn from_json_bytes(bytes: &[u8]) -> CoreResult<Self> {
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_COMPONENT_PACK_MANIFEST_BYTES {
            return Err(CoreError::new(
                ErrorCode::InvalidInput,
                "brand pack manifest exceeds the local registration limit",
            )
            .with_stage("brand.pack"));
        }
        let manifest: Self = serde_json::from_slice(bytes).map_err(|error| {
            CoreError::validation(format!(
                "brand pack manifest JSON could not be parsed: {error}"
            ))
            .with_stage("brand.pack")
        })?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != BRAND_PACK_SCHEMA_VERSION {
            return Err(CoreError::new(
                ErrorCode::UnsupportedSchemaVersion,
                format!(
                    "brand pack schema version {} is not supported; expected {}",
                    self.schema_version, BRAND_PACK_SCHEMA_VERSION
                ),
            )
            .with_stage("brand.pack"));
        }
        if self.version.trim().is_empty()
            || self.version.len() > 64
            || self.version.chars().any(|value| value.is_control())
        {
            return Err(CoreError::validation(
                "brand pack version must be a non-empty bounded string",
            ));
        }
        self.license.validate()?;
        for feature in &self.allowed_features {
            crate::ids::validate_identifier(feature).map_err(|_| {
                CoreError::validation("brand pack features must be bounded ASCII identifiers")
            })?;
        }
        if self.colors.is_empty() || self.fonts.is_empty() {
            return Err(CoreError::validation(
                "brand pack must declare at least one color and one font",
            ));
        }
        for font in &self.fonts {
            if font.family.trim().is_empty() || font.path.trim().is_empty() {
                return Err(CoreError::validation(
                    "brand pack font family and path must not be empty",
                ));
            }
        }
        for pin in self.intro.iter().chain(&self.outro) {
            if pin.version.trim().is_empty() || pin.template_id.trim().is_empty() {
                return Err(CoreError::validation(
                    "brand pack template pins require version and template_id",
                ));
            }
        }
        self.safe_area.validate()?;
        self.subtitle.safe_area.validate()?;
        self.cover.safe_area.validate()?;
        if !self.subtitle.font_size.is_finite()
            || self.subtitle.font_size <= 0.0
            || !self.subtitle.outline_width.is_finite()
            || self.subtitle.outline_width < 0.0
            || self.subtitle.font_family.trim().is_empty()
        {
            return Err(CoreError::validation(
                "brand subtitle style requires a positive font size and non-negative outline width",
            ));
        }
        if self.cover.width == 0 || self.cover.height == 0 {
            return Err(CoreError::validation(
                "brand cover dimensions must be positive",
            ));
        }
        Ok(())
    }

    pub fn canonical_hash(&self) -> CoreResult<ContentHash> {
        self.validate()?;
        ContentHash::new(canonical_hash(self)?)
    }
}

impl BrandSafeArea {
    pub fn validate(&self) -> CoreResult<()> {
        let values = [self.top, self.right, self.bottom, self.left];
        if values
            .iter()
            .any(|value| !value.is_finite() || !(0.0..=1.0).contains(value))
            || self.left + self.right > 1.0
            || self.top + self.bottom > 1.0
        {
            return Err(CoreError::validation(
                "brand safe area must be finite fractions within 0..=1 and not overlap",
            ));
        }
        Ok(())
    }
}

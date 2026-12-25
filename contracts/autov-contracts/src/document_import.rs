use crate::content::{AssetRef, ContentHash};
use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const DOCUMENT_IMPORT_REPORT_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentSourceKind {
    Pdf,
    Pptx,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentStructureSupport {
    Full,
    Partial,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentVisualSupport {
    Available,
    Degraded,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentTextSupport {
    Full,
    Partial,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentSemanticsSupport {
    Full,
    Subset,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentAnimationSupport {
    Full,
    Subset,
    Ignored,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentNotesSupport {
    Full,
    Partial,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentSupport {
    pub structure: DocumentStructureSupport,
    pub visual: DocumentVisualSupport,
    pub text: DocumentTextSupport,
    pub semantics: DocumentSemanticsSupport,
    pub animation: DocumentAnimationSupport,
    pub notes: DocumentNotesSupport,
}

/// A page is never called fully editable unless every page object has a
/// verified native mapping. Mixed pages use a residual background that has
/// already removed the converted objects, so original text cannot ghost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentPageMode {
    VisualOnly,
    Mixed,
    EditableSubset,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentRepresentationKind {
    Thumbnail,
    Proxy,
    FullResolution,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentPageRepresentation {
    pub kind: DocumentRepresentationKind,
    pub blob_hash: ContentHash,
    pub width_px: u32,
    pub height_px: u32,
    pub media_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentRendererEvidence {
    pub name: String,
    pub version: String,
    pub build_hash: ContentHash,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentImportLossKind {
    ComplexObjectFlattened,
    MissingFont,
    AnimationDowngraded,
    ExternalLink,
    UnsupportedMedia,
    UnsupportedFeature,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentImportLoss {
    pub kind: DocumentImportLossKind,
    pub pointer: String,
    pub detail: String,
    #[serde(default)]
    pub recovery: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentAudioReference {
    pub asset: AssetRef,
    #[serde(default)]
    pub offset_ms: Option<u64>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentPageTiming {
    pub start_ms: u64,
    #[serde(default)]
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentObjectKind {
    Text,
    Shape,
    Image,
    Group,
    Table,
    Chart,
    SmartArt,
    OleObject,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentObjectEditability {
    NativeEditable,
    VisualOnly,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentIndexRange {
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentObjectSourceRef {
    pub package_part: String,
    pub shape_id: String,
    #[serde(default)]
    pub shape_name: Option<String>,
    #[serde(default)]
    pub paragraph_range: Option<DocumentIndexRange>,
    #[serde(default)]
    pub run_range: Option<DocumentIndexRange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentPageObject {
    pub object_id: String,
    pub kind: DocumentObjectKind,
    pub editability: DocumentObjectEditability,
    pub source_ref: DocumentObjectSourceRef,
    #[serde(default)]
    pub losses: Vec<DocumentImportLoss>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentPageRecord {
    pub page_index: u32,
    pub source_page_number: u32,
    pub width_points: u32,
    pub height_points: u32,
    /// Hash of the source page content. This is not a rendered page image.
    pub source_content_hash: ContentHash,
    pub page_mode: DocumentPageMode,
    #[serde(default)]
    pub representations: Vec<DocumentPageRepresentation>,
    /// For Mixed/EditableSubset pages, the visual background with converted
    /// objects removed. It is derived from the original but never replaces it.
    #[serde(default)]
    pub residual_background_blob_hash: Option<ContentHash>,
    #[serde(default)]
    pub objects: Vec<DocumentPageObject>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub audio: Vec<DocumentAudioReference>,
    #[serde(default)]
    pub timing: Option<DocumentPageTiming>,
    #[serde(default)]
    pub losses: Vec<DocumentImportLoss>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentImportReport {
    pub schema_version: u32,
    pub source_kind: DocumentSourceKind,
    pub source_asset: AssetRef,
    pub source_media_type: String,
    pub parser: String,
    #[serde(default)]
    pub renderer: Option<DocumentRendererEvidence>,
    pub pages: Vec<DocumentPageRecord>,
    #[serde(default)]
    pub losses: Vec<DocumentImportLoss>,
    #[serde(default)]
    pub external_links: Vec<String>,
    pub support: DocumentSupport,
}

impl DocumentImportReport {
    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != DOCUMENT_IMPORT_REPORT_SCHEMA_VERSION {
            return Err(CoreError::validation(
                "document import report has an unsupported schema version",
            ));
        }
        if self.parser.trim().is_empty() || self.source_media_type.trim().is_empty() {
            return Err(CoreError::validation(
                "document import report requires parser and source media type",
            ));
        }
        if self.support.structure == DocumentStructureSupport::Failed && !self.pages.is_empty() {
            return Err(CoreError::validation(
                "a failed document structure report cannot contain pages",
            ));
        }
        if self.support.structure != DocumentStructureSupport::Failed && self.pages.is_empty() {
            return Err(CoreError::validation(
                "document import report must contain at least one page",
            ));
        }
        if self.support.visual != DocumentVisualSupport::Unavailable && self.renderer.is_none() {
            return Err(CoreError::validation(
                "visual support requires document renderer evidence",
            ));
        }
        if let Some(renderer) = &self.renderer {
            if renderer.name.trim().is_empty() || renderer.version.trim().is_empty() {
                return Err(CoreError::validation(
                    "document renderer evidence requires name and version",
                ));
            }
        }
        let any_representation = self
            .pages
            .iter()
            .any(|page| !page.representations.is_empty());
        if self.support.visual == DocumentVisualSupport::Available && !any_representation {
            return Err(CoreError::validation(
                "available visual support requires at least one page representation",
            ));
        }
        if self.support.visual == DocumentVisualSupport::Unavailable && any_representation {
            return Err(CoreError::validation(
                "unavailable visual support cannot contain page representations",
            ));
        }
        let mut has_animation_loss = false;
        for (index, page) in self.pages.iter().enumerate() {
            if page.page_index != index as u32 {
                return Err(CoreError::validation(
                    "document page indexes must be contiguous from zero",
                ));
            }
            if page.source_page_number == 0 {
                return Err(CoreError::validation(
                    "document source page numbers must be one-based",
                ));
            }
            if page.width_points == 0 || page.height_points == 0 {
                return Err(CoreError::validation(
                    "document page dimensions must be positive",
                ));
            }
            if self.renderer.is_none() && !page.representations.is_empty() {
                return Err(CoreError::validation(
                    "page representations require renderer evidence",
                ));
            }
            for representation in &page.representations {
                if representation.width_px == 0
                    || representation.height_px == 0
                    || representation.media_type.trim().is_empty()
                {
                    return Err(CoreError::validation(
                        "document page representation requires positive pixel size and media type",
                    ));
                }
            }
            let mut object_ids = BTreeSet::new();
            for object in &page.objects {
                if !object_ids.insert(object.object_id.as_str()) {
                    return Err(CoreError::validation(
                        "document page object ids must be unique per page",
                    ));
                }
                if object.object_id.trim().is_empty()
                    || object.source_ref.package_part.trim().is_empty()
                    || object.source_ref.shape_id.trim().is_empty()
                {
                    return Err(CoreError::validation(
                        "document page object requires id and stable source mapping",
                    ));
                }
                for range in [
                    object.source_ref.paragraph_range,
                    object.source_ref.run_range,
                ]
                .into_iter()
                .flatten()
                {
                    if range.start > range.end {
                        return Err(CoreError::validation(
                            "document object source ranges must be ordered",
                        ));
                    }
                }
                for loss in &object.losses {
                    validate_loss(loss)?;
                }
            }
            validate_page_mode(page)?;
            for loss in &page.losses {
                validate_loss(loss)?;
                if matches!(
                    loss.kind,
                    DocumentImportLossKind::AnimationDowngraded
                        | DocumentImportLossKind::UnsupportedFeature
                ) {
                    has_animation_loss = true;
                }
            }
            for audio in &page.audio {
                if audio.duration_ms == Some(0) {
                    return Err(CoreError::validation(
                        "document audio references must have positive duration",
                    ));
                }
            }
        }
        for loss in &self.losses {
            validate_loss(loss)?;
        }
        if self.support.semantics == DocumentSemanticsSupport::Full
            && self.pages.iter().any(|page| {
                page.objects
                    .iter()
                    .any(|object| object.editability != DocumentObjectEditability::NativeEditable)
            })
        {
            return Err(CoreError::validation(
                "full semantic support cannot include non-native objects",
            ));
        }
        if has_animation_loss && self.support.animation == DocumentAnimationSupport::Full {
            return Err(CoreError::validation(
                "animation loss report cannot claim full animation support",
            ));
        }
        Ok(())
    }
}

fn validate_page_mode(page: &DocumentPageRecord) -> CoreResult<()> {
    let native_count = page
        .objects
        .iter()
        .filter(|object| object.editability == DocumentObjectEditability::NativeEditable)
        .count();
    match page.page_mode {
        DocumentPageMode::VisualOnly => {
            if native_count > 0 {
                return Err(CoreError::validation(
                    "VisualOnly page cannot contain native editable objects",
                ));
            }
        }
        DocumentPageMode::Mixed => {
            if native_count == 0 || page.residual_background_blob_hash.is_none() {
                return Err(CoreError::validation(
                    "Mixed page requires residual background and native editable objects",
                ));
            }
        }
        DocumentPageMode::EditableSubset => {
            if native_count == 0 {
                return Err(CoreError::validation(
                    "EditableSubset page requires native editable objects",
                ));
            }
        }
        DocumentPageMode::Unsupported => {
            if native_count > 0 || !page.representations.is_empty() {
                return Err(CoreError::validation(
                    "Unsupported page cannot contain native objects or visual representations",
                ));
            }
        }
    }
    Ok(())
}

fn validate_loss(loss: &DocumentImportLoss) -> CoreResult<()> {
    if loss.pointer.trim().is_empty() || loss.detail.trim().is_empty() {
        return Err(CoreError::validation(
            "document import loss requires pointer and detail",
        ));
    }
    Ok(())
}

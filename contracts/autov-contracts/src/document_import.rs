use crate::content::{AssetRef, ContentHash};
use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};

pub const DOCUMENT_IMPORT_REPORT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentSourceKind {
    Pdf,
    Pptx,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentPageMode {
    VisualOnly,
    Editable,
    Mixed,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentPageRecord {
    pub page_index: u32,
    pub source_page_number: u32,
    pub width_points: u32,
    pub height_points: u32,
    pub page_blob_hash: ContentHash,
    pub page_mode: DocumentPageMode,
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
    pub full_support: bool,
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
        if self.pages.is_empty() {
            return Err(CoreError::validation(
                "document import report must contain at least one page",
            ));
        }
        if let Some(renderer) = &self.renderer {
            if renderer.name.trim().is_empty() || renderer.version.trim().is_empty() {
                return Err(CoreError::validation(
                    "document renderer evidence requires name and version",
                ));
            }
        }
        let mut has_page_loss = false;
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
            for loss in &page.losses {
                validate_loss(loss)?;
                has_page_loss = true;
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
        if self.full_support
            && (self.renderer.is_none()
                || !self.losses.is_empty()
                || has_page_loss
                || !self.external_links.is_empty())
        {
            return Err(CoreError::validation(
                "full document support cannot be claimed without reliable renderer and zero losses/external links",
            ));
        }
        Ok(())
    }
}

fn validate_loss(loss: &DocumentImportLoss) -> CoreResult<()> {
    if loss.pointer.trim().is_empty() || loss.detail.trim().is_empty() {
        return Err(CoreError::validation(
            "document import loss requires pointer and detail",
        ));
    }
    Ok(())
}

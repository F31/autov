use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const DOCUMENT_CONTENT_REPORT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentContentKind {
    Pdf,
    Pptx,
    Docx,
}

impl DocumentContentKind {
    pub const fn media_type(self) -> &'static str {
        match self {
            Self::Pdf => "application/pdf",
            Self::Pptx => {
                "application/vnd.openxmlformats-officedocument.presentationml.presentation"
            }
            Self::Docx => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        }
    }

    pub const fn format_name(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Pptx => "pptx",
            Self::Docx => "docx",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentContentLossKind {
    UnsupportedFormat,
    UnsupportedObject,
    UnsupportedMedia,
    ExternalLink,
    MissingText,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentContentLoss {
    pub kind: DocumentContentLossKind,
    pub pointer: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentContentLocator {
    #[serde(default)]
    pub page_number: Option<u32>,
    #[serde(default)]
    pub paragraph_index: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentOutlineNode {
    pub node_id: String,
    pub title: String,
    pub level: u32,
    pub locator: DocumentContentLocator,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentTextBlock {
    pub block_id: String,
    pub text: String,
    pub locator: DocumentContentLocator,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentNote {
    pub note_id: String,
    pub page_number: u32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentContentReport {
    pub schema_version: u32,
    pub source_kind: DocumentContentKind,
    pub source_media_type: String,
    pub parser: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub outline: Vec<DocumentOutlineNode>,
    #[serde(default)]
    pub text_blocks: Vec<DocumentTextBlock>,
    #[serde(default)]
    pub notes: Vec<DocumentNote>,
    #[serde(default)]
    pub losses: Vec<DocumentContentLoss>,
}

impl DocumentContentReport {
    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != DOCUMENT_CONTENT_REPORT_SCHEMA_VERSION {
            return Err(CoreError::validation(
                "document content report has an unsupported schema version",
            ));
        }
        if self.parser.trim().is_empty() || self.source_media_type.trim().is_empty() {
            return Err(CoreError::validation(
                "document content report requires parser and source media type",
            ));
        }
        if let Some(title) = &self.title {
            if title.trim().is_empty() {
                return Err(CoreError::validation(
                    "document content title must not be empty when present",
                ));
            }
        }
        if self.outline.is_empty()
            && self.text_blocks.is_empty()
            && self.notes.is_empty()
            && self.losses.is_empty()
        {
            return Err(CoreError::validation(
                "document content report must contain extracted content or a loss",
            ));
        }
        let mut outline_ids = BTreeSet::new();
        let mut previous_level = 0_u32;
        for node in &self.outline {
            if node.node_id.trim().is_empty() || node.title.trim().is_empty() || node.level == 0 {
                return Err(CoreError::validation(
                    "outline nodes require id, title and a positive level",
                ));
            }
            if !outline_ids.insert(node.node_id.as_str()) {
                return Err(CoreError::validation(
                    "document outline node ids must be unique",
                ));
            }
            if previous_level > 0 && node.level > previous_level + 1 {
                return Err(CoreError::validation(
                    "document outline levels cannot skip a parent level",
                ));
            }
            previous_level = node.level;
            validate_locator(&node.locator)?;
        }
        let mut block_ids = BTreeSet::new();
        for block in &self.text_blocks {
            if block.block_id.trim().is_empty() || block.text.trim().is_empty() {
                return Err(CoreError::validation(
                    "text blocks require id and non-empty text",
                ));
            }
            if !block_ids.insert(block.block_id.as_str()) {
                return Err(CoreError::validation(
                    "document text block ids must be unique",
                ));
            }
            validate_locator(&block.locator)?;
        }
        let mut note_ids = BTreeSet::new();
        for note in &self.notes {
            if note.note_id.trim().is_empty()
                || note.text.trim().is_empty()
                || note.page_number == 0
            {
                return Err(CoreError::validation(
                    "notes require id, text and a one-based page number",
                ));
            }
            if !note_ids.insert(note.note_id.as_str()) {
                return Err(CoreError::validation("document note ids must be unique"));
            }
        }
        for loss in &self.losses {
            if loss.pointer.trim().is_empty() || loss.detail.trim().is_empty() {
                return Err(CoreError::validation(
                    "document content loss requires pointer and detail",
                ));
            }
        }
        Ok(())
    }
}

fn validate_locator(locator: &DocumentContentLocator) -> CoreResult<()> {
    if locator.page_number.is_none() && locator.paragraph_index.is_none() {
        return Err(CoreError::validation(
            "document content locator needs page or paragraph position",
        ));
    }
    if locator.page_number == Some(0) {
        return Err(CoreError::validation(
            "document content page numbers are one-based",
        ));
    }
    Ok(())
}

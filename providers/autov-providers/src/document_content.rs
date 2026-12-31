//! Bounded content-only extraction for PDF, DOCX and PPTX.
//!
//! There is no page renderer here: output is text/outline/notes with source
//! locators and content losses. Slide visual fidelity, page images, animation
//! and original-object editability are intentionally out of Base scope.

use autov_contracts::document_content::{
    DocumentContentKind, DocumentContentLocator, DocumentContentLoss, DocumentContentLossKind,
    DocumentContentReport, DocumentNote, DocumentOutlineNode, DocumentTextBlock,
    DOCUMENT_CONTENT_REPORT_SCHEMA_VERSION,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::DocumentContentAdapter;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::BTreeSet;
use std::io::{Cursor, Read};
use std::str::FromStr;
use std::sync::Arc;
use zip::ZipArchive;

pub const DOCUMENT_CONTENT_PARSER: &str = "autov-document-content@1";
pub(crate) const MAX_DOCUMENT_BYTES: usize = 64 * 1024 * 1024;
/// Public upper bound for a local content-import source.
pub const MAX_DOCUMENT_CONTENT_SOURCE_BYTES: usize = MAX_DOCUMENT_BYTES;
const MAX_XML_ENTRY_BYTES: u64 = 4 * 1024 * 1024;
const MAX_PDF_TEXT_BYTES: usize = 8 * 1024 * 1024;
const MAX_PAGES: usize = 256;
const MAX_PARAGRAPHS_PER_SLIDE: usize = 512;
const MAX_ZIP_ENTRIES: usize = 2048;

fn parse_document_content(
    source_kind: DocumentContentKind,
    bytes: &[u8],
) -> CoreResult<DocumentContentReport> {
    if bytes.is_empty() || bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(content_error(
            "document source bytes are empty or exceed the content import limit",
        ));
    }
    let mut report = match source_kind {
        DocumentContentKind::Pdf => extract_pdf(bytes)?,
        DocumentContentKind::Pptx => extract_pptx(bytes)?,
        DocumentContentKind::Docx => extract_docx(bytes)?,
    };
    report.source_kind = source_kind;
    report.source_media_type = match source_kind {
        DocumentContentKind::Pdf => "application/pdf",
        DocumentContentKind::Pptx => {
            "application/vnd.openxmlformats-officedocument.presentationml.presentation"
        }
        DocumentContentKind::Docx => {
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        }
    }
    .to_owned();
    report.parser = DOCUMENT_CONTENT_PARSER.to_owned();
    report.validate()?;
    Ok(report)
}

fn extract_pdf(bytes: &[u8]) -> CoreResult<DocumentContentReport> {
    let document = lopdf::Document::load_mem(bytes)
        .map_err(|error| content_error(format!("could not parse PDF: {error}")))?;
    if document.is_encrypted() {
        return Err(content_error(
            "encrypted PDF is not supported by the content-only importer",
        ));
    }
    let pages = document.get_pages();
    if pages.is_empty() {
        return Err(content_error("PDF page tree has no pages"));
    }
    if pages.len() > MAX_PAGES {
        return Err(content_error(format!(
            "PDF page count {} exceeds the content import limit {MAX_PAGES}",
            pages.len()
        )));
    }
    let mut text_blocks = Vec::new();
    let mut losses = Vec::new();
    for (page_index, page_number) in pages.keys().copied().enumerate() {
        let text = match document.extract_text_with_limit(&[page_number], MAX_PDF_TEXT_BYTES) {
            Ok(text) => text,
            Err(error) => {
                losses.push(DocumentContentLoss {
                    kind: DocumentContentLossKind::MissingText,
                    pointer: format!("/pages/{page_index}/text"),
                    detail: format!("PDF text extraction failed: {error}"),
                });
                continue;
            }
        };
        let mut has_text = false;
        for (paragraph_index, line) in text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .enumerate()
        {
            has_text = true;
            text_blocks.push(DocumentTextBlock {
                block_id: format!("pdf-page-{page_number}-paragraph-{paragraph_index}"),
                text: line.to_owned(),
                locator: DocumentContentLocator {
                    page_number: Some(page_number),
                    paragraph_index: Some(
                        u32::try_from(paragraph_index)
                            .map_err(|_| content_error("PDF paragraph index overflow"))?,
                    ),
                },
            });
        }
        if !has_text {
            losses.push(DocumentContentLoss {
                kind: DocumentContentLossKind::MissingText,
                pointer: format!("/pages/{page_index}/text"),
                detail: "no extractable text was found; OCR/scan fallback is not part of Base"
                    .to_owned(),
            });
        }
    }
    Ok(DocumentContentReport {
        schema_version: DOCUMENT_CONTENT_REPORT_SCHEMA_VERSION,
        source_kind: DocumentContentKind::Pdf,
        source_media_type: String::new(),
        parser: String::new(),
        title: None,
        outline: Vec::new(),
        text_blocks,
        notes: Vec::new(),
        losses,
    })
}

fn extract_pptx(bytes: &[u8]) -> CoreResult<DocumentContentReport> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| content_error(format!("could not open PPTX package: {error}")))?;
    if archive.is_empty() || archive.len() > MAX_ZIP_ENTRIES {
        return Err(content_error(
            "PPTX package has no entries or exceeds the entry limit",
        ));
    }
    let names: BTreeSet<String> = archive
        .file_names()
        .map(|name| {
            name.map(|name| name.into_owned())
                .map_err(|error| content_error(format!("could not enumerate ZIP entries: {error}")))
        })
        .collect::<CoreResult<_>>()?;
    let presentation = read_required_zip_text(&mut archive, &names, "ppt/presentation.xml")?;
    let presentation_rels =
        read_required_zip_text(&mut archive, &names, "ppt/_rels/presentation.xml.rels")?;
    let relationships = parse_relationships(&presentation_rels)?;
    let slide_ids = parse_presentation_slide_rids(&presentation)?;
    if slide_ids.is_empty() {
        return Err(content_error("PPTX presentation has no slides"));
    }
    if slide_ids.len() > MAX_PAGES {
        return Err(content_error(format!(
            "PPTX slide count {} exceeds the content import limit {MAX_PAGES}",
            slide_ids.len()
        )));
    }
    let mut outline = Vec::new();
    let mut text_blocks = Vec::new();
    let mut notes = Vec::new();
    let mut losses = Vec::new();
    let mut title = None;
    let mut paragraph_id = 0_u32;
    let mut previous_outline_level = 0_u32;
    for (slide_index, slide_id) in slide_ids.iter().enumerate() {
        let relationship = relationships
            .iter()
            .find(|relationship| &relationship.id == slide_id)
            .ok_or_else(|| {
                content_error(format!("PPTX slide relationship {slide_id} is missing"))
            })?;
        let slide_number = u32::try_from(slide_index + 1)
            .map_err(|_| content_error("PPTX slide number overflow"))?;
        let slide_path = resolve_zip_target("ppt", &relationship.target)?;
        let slide_xml = read_required_zip_text(&mut archive, &names, &slide_path)?;
        let slide_paragraphs = parse_slide_paragraphs(&slide_xml)?;
        if slide_paragraphs.len() > MAX_PARAGRAPHS_PER_SLIDE {
            return Err(content_error(
                "PPTX slide exceeds the paragraph extraction limit",
            ));
        }
        let slide_dir = parent_part_dir(&slide_path);
        let mut has_slide_text = false;
        for paragraph in slide_paragraphs {
            has_slide_text = true;
            let block = DocumentTextBlock {
                block_id: format!("pptx-slide-{slide_number}-paragraph-{paragraph_id}"),
                text: paragraph.text.clone(),
                locator: DocumentContentLocator {
                    page_number: Some(slide_number),
                    paragraph_index: Some(paragraph_id),
                },
            };
            let desired_level = if paragraph.title {
                1
            } else {
                2 + paragraph.level
            };
            let level = if previous_outline_level == 0 {
                desired_level
            } else {
                desired_level.min(previous_outline_level + 1)
            };
            previous_outline_level = level;
            let outline_title = paragraph.text.trim().to_owned();
            if paragraph.title && title.is_none() && !outline_title.is_empty() {
                title = Some(outline_title.clone());
            }
            outline.push(DocumentOutlineNode {
                node_id: format!("pptx-slide-{slide_number}-outline-{paragraph_id}"),
                title: outline_title,
                level,
                locator: DocumentContentLocator {
                    page_number: Some(slide_number),
                    paragraph_index: Some(paragraph_id),
                },
            });
            text_blocks.push(block);
            paragraph_id = paragraph_id
                .checked_add(1)
                .ok_or_else(|| content_error("PPTX paragraph id overflow"))?;
        }
        let slide_rels_path = relationships_part_path(&slide_path);
        let mut note_index = 0_u32;
        if let Some(slide_rels_xml) =
            read_optional_zip_text(&mut archive, &names, &slide_rels_path)?
        {
            for relation in parse_relationships(&slide_rels_xml)? {
                if relation.kind.ends_with("/notesSlide") {
                    let notes_path = resolve_zip_target(slide_dir, &relation.target)?;
                    if let Some(notes_xml) =
                        read_optional_zip_text(&mut archive, &names, &notes_path)?
                    {
                        let text = extract_all_text(&notes_xml)?;
                        if !text.trim().is_empty() {
                            notes.push(DocumentNote {
                                note_id: format!("pptx-slide-{slide_number}-notes-{note_index}"),
                                page_number: slide_number,
                                text,
                            });
                            note_index += 1;
                        }
                    }
                }
                if relation.target_mode.as_deref() == Some("External") {
                    losses.push(DocumentContentLoss {
                        kind: DocumentContentLossKind::ExternalLink,
                        pointer: format!("/pages/{slide_index}/relationships/{}", relation.id),
                        detail: format!(
                            "external relationship is not fetched: {}",
                            relation.target
                        ),
                    });
                }
                if relation.kind.ends_with("/audio") || relation.kind.ends_with("/video") {
                    losses.push(DocumentContentLoss {
                        kind: DocumentContentLossKind::UnsupportedMedia,
                        pointer: format!("/pages/{slide_index}/relationships/{}", relation.id),
                        detail: format!(
                            "embedded media relationship {} is not imported as content",
                            relation.target
                        ),
                    });
                }
                if relation.kind.ends_with("/oleObject") {
                    losses.push(DocumentContentLoss {
                        kind: DocumentContentLossKind::UnsupportedObject,
                        pointer: format!("/pages/{slide_index}/relationships/{}", relation.id),
                        detail: "embedded OLE object is not extracted and is never executed"
                            .to_owned(),
                    });
                }
            }
        }
        if !has_slide_text {
            losses.push(DocumentContentLoss {
                kind: DocumentContentLossKind::MissingText,
                pointer: format!("/pages/{slide_index}/text"),
                detail: "no extractable text was found on this slide".to_owned(),
            });
        }
    }
    Ok(DocumentContentReport {
        schema_version: DOCUMENT_CONTENT_REPORT_SCHEMA_VERSION,
        source_kind: DocumentContentKind::Pptx,
        source_media_type: String::new(),
        parser: String::new(),
        title,
        outline,
        text_blocks,
        notes,
        losses,
    })
}

fn extract_docx(bytes: &[u8]) -> CoreResult<DocumentContentReport> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| content_error(format!("could not open DOCX package: {error}")))?;
    if archive.is_empty() || archive.len() > MAX_ZIP_ENTRIES {
        return Err(content_error(
            "DOCX package has no entries or exceeds the entry limit",
        ));
    }
    let names: BTreeSet<String> = archive
        .file_names()
        .map(|name| {
            name.map(|name| name.into_owned())
                .map_err(|error| content_error(format!("could not enumerate ZIP entries: {error}")))
        })
        .collect::<CoreResult<_>>()?;
    let document_xml = read_required_zip_text(&mut archive, &names, "word/document.xml")?;
    let paragraphs = parse_docx_paragraphs(&document_xml)?;
    let mut title = None;
    let mut outline = Vec::new();
    let mut text_blocks = Vec::new();
    let mut losses = Vec::new();
    let mut previous_outline_level = 0_u32;
    for (paragraph_index, paragraph) in paragraphs.into_iter().enumerate() {
        if paragraph.text.trim().is_empty() {
            continue;
        }
        let paragraph_index = u32::try_from(paragraph_index)
            .map_err(|_| content_error("DOCX paragraph index overflow"))?;
        let locator = DocumentContentLocator {
            page_number: None,
            paragraph_index: Some(paragraph_index),
        };
        text_blocks.push(DocumentTextBlock {
            block_id: format!("docx-paragraph-{paragraph_index}"),
            text: paragraph.text.clone(),
            locator: locator.clone(),
        });
        if let Some(level) = paragraph.outline_level {
            let level = if previous_outline_level == 0 {
                level
            } else {
                level.min(previous_outline_level + 1)
            };
            previous_outline_level = level;
            outline.push(DocumentOutlineNode {
                node_id: format!("docx-outline-{paragraph_index}"),
                title: paragraph.text.clone(),
                level,
                locator,
            });
        }
        if title.is_none() && paragraph.title_style {
            title = Some(paragraph.text);
        }
    }
    if title.is_none() {
        title = outline.first().map(|node| node.title.clone());
    }
    if names.contains("word/comments.xml") {
        losses.push(DocumentContentLoss {
            kind: DocumentContentLossKind::UnsupportedObject,
            pointer: "/comments".to_owned(),
            detail: "DOCX comments are not extracted in the Base content subset".to_owned(),
        });
    }
    if names.contains("word/footnotes.xml") || names.contains("word/endnotes.xml") {
        losses.push(DocumentContentLoss {
            kind: DocumentContentLossKind::UnsupportedObject,
            pointer: "/footnotes".to_owned(),
            detail: "DOCX footnotes/endnotes are not extracted in the Base content subset"
                .to_owned(),
        });
    }
    if text_blocks.is_empty() && losses.is_empty() {
        losses.push(DocumentContentLoss {
            kind: DocumentContentLossKind::MissingText,
            pointer: "/document".to_owned(),
            detail: "no extractable text was found in the DOCX body".to_owned(),
        });
    }
    Ok(DocumentContentReport {
        schema_version: DOCUMENT_CONTENT_REPORT_SCHEMA_VERSION,
        source_kind: DocumentContentKind::Docx,
        source_media_type: String::new(),
        parser: String::new(),
        title,
        outline,
        text_blocks,
        notes: Vec::new(),
        losses,
    })
}

struct DocxParagraph {
    text: String,
    outline_level: Option<u32>,
    title_style: bool,
}

fn parse_docx_paragraphs(xml: &str) -> CoreResult<Vec<DocxParagraph>> {
    let mut reader = Reader::from_str(xml);
    let mut buffer = Vec::new();
    let mut paragraphs = Vec::new();
    let mut current_text = String::new();
    let mut current_style: Option<String> = None;
    let mut current_outline: Option<u32> = None;
    let mut inside_paragraph = false;
    let mut inside_text = false;
    loop {
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|error| content_error(format!("invalid DOCX XML: {error}")))?;
        match event {
            Event::Start(element) => match element.local_name().as_ref() {
                "p" => {
                    inside_paragraph = true;
                    current_text.clear();
                    current_style = None;
                    current_outline = None;
                }
                "pStyle" if inside_paragraph => {
                    current_style = attribute_local_value(&element, "val")?;
                }
                "outlineLvl" if inside_paragraph => {
                    if let Some(value) = attribute_local_value(&element, "val")? {
                        current_outline =
                            Some(u32::from_str(&value).map_err(|_| {
                                content_error("DOCX outline level is not an integer")
                            })?);
                    }
                }
                "t" if inside_paragraph => inside_text = true,
                _ => {}
            },
            Event::Empty(element) => match element.local_name().as_ref() {
                "pStyle" if inside_paragraph => {
                    current_style = attribute_local_value(&element, "val")?;
                }
                "outlineLvl" if inside_paragraph => {
                    if let Some(value) = attribute_local_value(&element, "val")? {
                        current_outline =
                            Some(u32::from_str(&value).map_err(|_| {
                                content_error("DOCX outline level is not an integer")
                            })?);
                    }
                }
                _ => {}
            },
            Event::Text(text) if inside_text => {
                let value = quick_xml::escape::unescape(text.as_ref())
                    .map_err(|error| content_error(format!("invalid DOCX text: {error}")))?;
                current_text.push_str(&value);
            }
            Event::End(element) => match element.local_name().as_ref() {
                "t" => inside_text = false,
                "p" if inside_paragraph => {
                    let text = current_text.trim().to_owned();
                    if !text.is_empty() {
                        let level = current_outline
                            .map(|value| value + 1)
                            .or_else(|| current_style.as_deref().and_then(heading_level));
                        let title_style = current_style
                            .as_deref()
                            .is_some_and(|style| style.eq_ignore_ascii_case("Title"));
                        paragraphs.push(DocxParagraph {
                            text,
                            outline_level: level,
                            title_style,
                        });
                    }
                    inside_paragraph = false;
                    inside_text = false;
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    Ok(paragraphs)
}

fn heading_level(style: &str) -> Option<u32> {
    let lower = style.to_ascii_lowercase();
    lower
        .strip_prefix("heading")
        .and_then(|digits| digits.trim().parse::<u32>().ok())
        .filter(|level| *level > 0)
}

struct Relationship {
    id: String,
    target: String,
    kind: String,
    target_mode: Option<String>,
}

struct ExtractedParagraph {
    text: String,
    level: u32,
    title: bool,
}

fn parse_slide_paragraphs(xml: &str) -> CoreResult<Vec<ExtractedParagraph>> {
    let mut reader = Reader::from_str(xml);
    let mut buffer = Vec::new();
    let mut shapes: Vec<(Option<String>, Vec<(String, u32)>)> = Vec::new();
    let mut loose: Vec<(String, u32)> = Vec::new();
    let mut current_shape: Option<(Option<String>, Vec<(String, u32)>)> = None;
    let mut current_placeholder: Option<String> = None;
    let mut current_paragraph: Option<(String, u32)> = None;
    let mut in_text = false;
    loop {
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|error| content_error(format!("invalid PPTX slide XML: {error}")))?;
        match event {
            Event::Start(element) => match element.local_name().as_ref() {
                "sp" => {
                    current_shape = Some((None, Vec::new()));
                    current_placeholder = None;
                }
                "ph" => {
                    current_placeholder = attribute_value(&element, "type")?;
                }
                "p" => {
                    current_paragraph = Some((String::new(), 0));
                }
                "pPr" => {
                    if let Some(paragraph) = current_paragraph.as_mut() {
                        if let Some(value) = attribute_value(&element, "lvl")? {
                            paragraph.1 = u32::from_str(&value).map_err(|_| {
                                content_error("PPTX paragraph level is not an integer")
                            })?;
                        }
                    }
                }
                "t" => in_text = true,
                _ => {}
            },
            Event::Empty(element) => match element.local_name().as_ref() {
                "ph" => {
                    current_placeholder = attribute_value(&element, "type")?;
                }
                "pPr" => {
                    if let Some(paragraph) = current_paragraph.as_mut() {
                        if let Some(value) = attribute_value(&element, "lvl")? {
                            paragraph.1 = u32::from_str(&value).map_err(|_| {
                                content_error("PPTX paragraph level is not an integer")
                            })?;
                        }
                    }
                }
                _ => {}
            },
            Event::Text(text) if in_text => {
                if let Some(paragraph) = current_paragraph.as_mut() {
                    let value = quick_xml::escape::unescape(text.as_ref())
                        .map_err(|error| content_error(format!("invalid XML text: {error}")))?;
                    paragraph.0.push_str(&value);
                }
            }
            Event::End(element) => match element.local_name().as_ref() {
                "t" => in_text = false,
                "p" => {
                    if let Some((text, level)) = current_paragraph.take() {
                        let text = text.trim().to_owned();
                        if !text.is_empty() {
                            if let Some(shape) = current_shape.as_mut() {
                                shape.1.push((text, level));
                            } else {
                                loose.push((text, level));
                            }
                        }
                    }
                }
                "sp" => {
                    if let Some(mut shape) = current_shape.take() {
                        shape.0 = current_placeholder.take();
                        if !shape.1.is_empty() {
                            shapes.push(shape);
                        }
                    }
                    current_placeholder = None;
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    let mut paragraphs = Vec::new();
    for (placeholder_type, shape_paragraphs) in shapes {
        let title = matches!(placeholder_type.as_deref(), Some("title" | "ctrTitle"));
        for (text, level) in shape_paragraphs {
            paragraphs.push(ExtractedParagraph { text, level, title });
        }
    }
    for (text, level) in loose {
        paragraphs.push(ExtractedParagraph {
            text,
            level,
            title: false,
        });
    }
    Ok(paragraphs)
}

fn extract_all_text(xml: &str) -> CoreResult<String> {
    let mut reader = Reader::from_str(xml);
    let mut buffer = Vec::new();
    let mut inside_text = false;
    let mut output = String::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element)) => {
                if element.local_name().as_ref() == "t" {
                    inside_text = true;
                }
            }
            Ok(Event::End(element)) => {
                if element.local_name().as_ref() == "t" {
                    inside_text = false;
                }
            }
            Ok(Event::Text(text)) if inside_text => {
                let value = quick_xml::escape::unescape(text.as_ref())
                    .map_err(|error| content_error(format!("invalid XML text: {error}")))?;
                if !output.is_empty() {
                    output.push('\n');
                }
                output.push_str(value.trim());
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => return Err(content_error(format!("invalid PPTX XML text: {error}"))),
        }
        buffer.clear();
    }
    Ok(output)
}

fn parse_relationships(xml: &str) -> CoreResult<Vec<Relationship>> {
    let mut reader = Reader::from_str(xml);
    let mut buffer = Vec::new();
    let mut relationships = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element)) | Ok(Event::Empty(element)) => {
                if element.local_name().as_ref() == "Relationship" {
                    let id = attribute_value(&element, "Id")?;
                    let target = attribute_value(&element, "Target")?;
                    let kind = attribute_value(&element, "Type")?;
                    let target_mode = attribute_value(&element, "TargetMode")?;
                    if let (Some(id), Some(target), Some(kind)) = (id, target, kind) {
                        relationships.push(Relationship {
                            id,
                            target,
                            kind,
                            target_mode,
                        });
                    }
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => {
                return Err(content_error(format!(
                    "invalid PPTX relationship XML: {error}"
                )))
            }
        }
        buffer.clear();
    }
    Ok(relationships)
}

fn parse_presentation_slide_rids(xml: &str) -> CoreResult<Vec<String>> {
    let mut reader = Reader::from_str(xml);
    let mut buffer = Vec::new();
    let mut ids = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element)) | Ok(Event::Empty(element)) => {
                if element.local_name().as_ref() == "sldId" {
                    if let Some(id) = attribute_value(&element, "r:id")? {
                        ids.push(id);
                    }
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => {
                return Err(content_error(format!(
                    "invalid PPTX presentation XML: {error}"
                )))
            }
        }
        buffer.clear();
    }
    Ok(ids)
}

fn attribute_value(element: &BytesStart<'_>, name: &str) -> CoreResult<Option<String>> {
    for attribute in element.attributes() {
        let attribute =
            attribute.map_err(|error| content_error(format!("invalid XML attribute: {error}")))?;
        if attribute.key.as_ref() == name {
            let value = attribute
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map_err(|error| content_error(format!("invalid XML attribute value: {error}")))?;
            return Ok(Some(value.into_owned()));
        }
    }
    Ok(None)
}

fn attribute_local_value(element: &BytesStart<'_>, name: &str) -> CoreResult<Option<String>> {
    for attribute in element.attributes() {
        let attribute =
            attribute.map_err(|error| content_error(format!("invalid XML attribute: {error}")))?;
        if attribute.key.local_name().as_ref() == name {
            let value = attribute
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map_err(|error| content_error(format!("invalid XML attribute value: {error}")))?;
            return Ok(Some(value.into_owned()));
        }
    }
    Ok(None)
}

fn read_required_zip_text(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    names: &BTreeSet<String>,
    name: &str,
) -> CoreResult<String> {
    read_optional_zip_text(archive, names, name)?
        .ok_or_else(|| content_error(format!("PPTX required part {name} is missing")))
}

fn read_optional_zip_text(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    names: &BTreeSet<String>,
    name: &str,
) -> CoreResult<Option<String>> {
    if !names.contains(name) {
        return Ok(None);
    }
    let mut entry = archive
        .by_name(name)
        .map_err(|error| content_error(format!("could not open PPTX part {name}: {error}")))?;
    if entry.size() > MAX_XML_ENTRY_BYTES {
        return Err(content_error(format!(
            "PPTX part {name} exceeds the XML limit"
        )));
    }
    let mut bytes = Vec::new();
    entry
        .read_to_end(&mut bytes)
        .map_err(|error| content_error(format!("could not read PPTX part {name}: {error}")))?;
    if bytes.len() as u64 > MAX_XML_ENTRY_BYTES {
        return Err(content_error(format!(
            "PPTX part {name} exceeds the XML limit"
        )));
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|error| content_error(format!("PPTX part {name} is not UTF-8 XML: {error}")))
}

fn parent_part_dir(part: &str) -> &str {
    part.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("")
}

fn relationships_part_path(part: &str) -> String {
    let (dir, name) = part.rsplit_once('/').unwrap_or(("", part));
    if dir.is_empty() {
        format!("_rels/{name}.rels")
    } else {
        format!("{dir}/_rels/{name}.rels")
    }
}

fn resolve_zip_target(source_dir: &str, target: &str) -> CoreResult<String> {
    if target.is_empty() {
        return Err(content_error("PPTX relationship target is empty"));
    }
    let mut parts: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        source_dir
            .split('/')
            .filter(|part| !part.is_empty())
            .collect()
    };
    for part in target.trim_start_matches('/').split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop().ok_or_else(|| {
                    content_error("PPTX relationship target escapes package root")
                })?;
            }
            part => parts.push(part),
        }
    }
    if parts.is_empty() {
        return Err(content_error(
            "PPTX relationship target resolves to empty path",
        ));
    }
    Ok(parts.join("/"))
}

pub struct PdfDocumentContentAdapter;

impl DocumentContentAdapter for PdfDocumentContentAdapter {
    fn kind(&self) -> DocumentContentKind {
        DocumentContentKind::Pdf
    }

    fn parser(&self) -> &'static str {
        DOCUMENT_CONTENT_PARSER
    }

    fn extract(&self, bytes: &[u8]) -> CoreResult<DocumentContentReport> {
        parse_document_content(DocumentContentKind::Pdf, bytes)
    }
}

pub struct PptxDocumentContentAdapter;

impl DocumentContentAdapter for PptxDocumentContentAdapter {
    fn kind(&self) -> DocumentContentKind {
        DocumentContentKind::Pptx
    }

    fn parser(&self) -> &'static str {
        DOCUMENT_CONTENT_PARSER
    }

    fn extract(&self, bytes: &[u8]) -> CoreResult<DocumentContentReport> {
        parse_document_content(DocumentContentKind::Pptx, bytes)
    }
}

pub struct DocxDocumentContentAdapter;

impl DocumentContentAdapter for DocxDocumentContentAdapter {
    fn kind(&self) -> DocumentContentKind {
        DocumentContentKind::Docx
    }

    fn parser(&self) -> &'static str {
        DOCUMENT_CONTENT_PARSER
    }

    fn extract(&self, bytes: &[u8]) -> CoreResult<DocumentContentReport> {
        parse_document_content(DocumentContentKind::Docx, bytes)
    }
}

pub struct DocumentContentExtractor {
    adapters: Vec<Arc<dyn DocumentContentAdapter>>,
}

impl DocumentContentExtractor {
    pub fn new(adapters: Vec<Arc<dyn DocumentContentAdapter>>) -> Self {
        Self { adapters }
    }

    pub fn default_adapters() -> Self {
        Self {
            adapters: vec![
                Arc::new(PdfDocumentContentAdapter),
                Arc::new(PptxDocumentContentAdapter),
                Arc::new(DocxDocumentContentAdapter),
            ],
        }
    }

    pub fn extract(
        &self,
        kind: DocumentContentKind,
        bytes: &[u8],
    ) -> CoreResult<DocumentContentReport> {
        let adapter = self
            .adapters
            .iter()
            .find(|adapter| adapter.kind() == kind)
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::UnsupportedCapability,
                    format!("no document content adapter for {kind:?}"),
                )
                .with_stage("provider.document_content")
            })?;
        let report = adapter.extract(bytes)?;
        if report.parser != adapter.parser() {
            return Err(CoreError::new(
                ErrorCode::Internal,
                "document content adapter returned a mismatched parser identifier",
            )
            .with_stage("provider.document_content"));
        }
        report.validate()?;
        Ok(report)
    }

    pub fn extract_detected(&self, bytes: &[u8]) -> CoreResult<Option<DocumentContentReport>> {
        match detect_document_content_kind(bytes) {
            Some(kind) => self.extract(kind, bytes).map(Some),
            None => Ok(None),
        }
    }
}

pub fn extract_document_content(
    kind: DocumentContentKind,
    bytes: &[u8],
) -> CoreResult<DocumentContentReport> {
    DocumentContentExtractor::default_adapters().extract(kind, bytes)
}

pub fn detect_document_content_kind(bytes: &[u8]) -> Option<DocumentContentKind> {
    if bytes.starts_with(b"%PDF-") {
        return Some(DocumentContentKind::Pdf);
    }
    if !bytes.starts_with(b"PK\x03\x04") {
        return None;
    }
    let archive = ZipArchive::new(Cursor::new(bytes)).ok()?;
    let names: BTreeSet<String> = archive
        .file_names()
        .map(|name| {
            name.map(|name| name.into_owned())
                .map_err(|error| content_error(format!("could not enumerate ZIP entries: {error}")))
        })
        .collect::<CoreResult<_>>()
        .ok()?;
    if names.contains("word/document.xml") {
        Some(DocumentContentKind::Docx)
    } else if names.contains("ppt/presentation.xml") {
        Some(DocumentContentKind::Pptx)
    } else {
        None
    }
}

fn content_error(message: impl Into<String>) -> CoreError {
    CoreError::validation(message).with_stage("provider.document_content")
}

use autov_contracts::content::{AssetRef, ContentHash};
use autov_contracts::document_content::{
    DocumentContentKind, DocumentContentLossKind, DocumentContentReport,
};
use autov_contracts::ids::AssetId;
use autov_providers::document_content::{extract_document_content, DOCUMENT_CONTENT_PARSER};
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, Stream};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn source_asset() -> AssetRef {
    AssetRef {
        asset_id: AssetId::new("asset-document-content").expect("asset id"),
        content_hash: ContentHash::from_bytes(b"source bytes"),
    }
}

fn build_pptx() -> Vec<u8> {
    let parts = [
        (
            "ppt/presentation.xml",
            r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst><p:sldId id="256" r:id="rId2"/><p:sldId id="257" r:id="rId3"/></p:sldIdLst></p:presentation>"#,
        ),
        (
            "ppt/_rels/presentation.xml.rels",
            r#"<Relationships xmlns="r"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide2.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/></Relationships>"#,
        ),
        (
            "ppt/slides/slide2.xml",
            r#"<p:sld xmlns:p="p" xmlns:a="a"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Agenda</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:pPr lvl="0"/><a:r><a:t>First point</a:t></a:r></a:p><a:p><a:pPr lvl="1"/><a:r><a:t>Nested detail</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#,
        ),
        (
            "ppt/slides/slide1.xml",
            r#"<p:sld xmlns:p="p"><p:cSld><p:spTree/></p:cSld></p:sld>"#,
        ),
        (
            "ppt/slides/_rels/slide2.xml.rels",
            r#"<Relationships xmlns="r"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide2.xml"/><Relationship Id="rId8" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/audio" Target="../media/audio1.mp3"/><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject" Target="embeddings/oleObject1.bin"/><Relationship Id="rId10" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.invalid/source" TargetMode="External"/></Relationships>"#,
        ),
        (
            "ppt/notesSlides/notesSlide2.xml",
            r#"<p:notes xmlns:p="p" xmlns:a="a"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Speaker note text</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:notes>"#,
        ),
    ];
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in parts {
        writer
            .start_file(name, SimpleFileOptions::default())
            .expect("start zip file");
        writer
            .write_all(content.as_bytes())
            .expect("write zip file");
    }
    writer.finish().expect("finish zip").into_inner()
}

fn build_pdf() -> Vec<u8> {
    let mut document = Document::with_version("1.5");
    let pages_id = document.new_object_id();
    let mut font = Dictionary::new();
    font.set("Type", Object::Name(b"Font".to_vec()));
    font.set("Subtype", Object::Name(b"Type1".to_vec()));
    font.set("BaseFont", Object::Name(b"Courier".to_vec()));
    let font_id = document.add_object(Object::Dictionary(font));
    let mut fonts = Dictionary::new();
    fonts.set("F1", Object::Reference(font_id));
    let mut resources = Dictionary::new();
    resources.set("Font", Object::Dictionary(fonts));
    let resources_id = document.add_object(Object::Dictionary(resources));
    let content = Content {
        operations: vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![72.into(), 720.into()]),
            Operation::new("Tj", vec![Object::string_literal("Hello PDF content")]),
            Operation::new("ET", vec![]),
        ],
    };
    let content_id = document.add_object(Stream::new(
        Dictionary::new(),
        content.encode().expect("encode pdf content"),
    ));
    let mut page = Dictionary::new();
    page.set("Type", Object::Name(b"Page".to_vec()));
    page.set("Parent", Object::Reference(pages_id));
    page.set("Contents", Object::Reference(content_id));
    let page_id = document.add_object(Object::Dictionary(page));
    let mut pages = Dictionary::new();
    pages.set("Type", Object::Name(b"Pages".to_vec()));
    pages.set("Kids", Object::Array(vec![Object::Reference(page_id)]));
    pages.set("Count", 1_i64);
    pages.set("Resources", Object::Reference(resources_id));
    pages.set(
        "MediaBox",
        Object::Array(vec![0.into(), 0.0.into(), 595.into(), 842.into()]),
    );
    document.set_object(pages_id, Object::Dictionary(pages));
    let mut catalog = Dictionary::new();
    catalog.set("Type", Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", Object::Reference(pages_id));
    let catalog_id = document.add_object(Object::Dictionary(catalog));
    document.trailer.set("Root", Object::Reference(catalog_id));
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("save pdf fixture");
    bytes
}

fn assert_content_report(report: &DocumentContentReport) {
    assert!(report.validate().is_ok());
    assert_eq!(report.parser, DOCUMENT_CONTENT_PARSER);
    assert_eq!(report.source_asset, source_asset());
}

#[test]
fn pptx_content_uses_presentation_order_outline_notes_and_reports_losses() {
    let report = extract_document_content(DocumentContentKind::Pptx, source_asset(), &build_pptx())
        .expect("extract pptx content");
    assert_content_report(&report);
    assert_eq!(report.title.as_deref(), Some("Agenda"));
    let outline: Vec<_> = report
        .outline
        .iter()
        .map(|node| (node.title.as_str(), node.level))
        .collect();
    assert_eq!(
        outline,
        vec![("Agenda", 1), ("First point", 2), ("Nested detail", 3)]
    );
    assert!(report
        .text_blocks
        .iter()
        .any(|block| block.text == "First point" && block.locator.page_number == Some(1)));
    assert_eq!(report.notes.len(), 1);
    assert_eq!(report.notes[0].page_number, 1);
    assert_eq!(report.notes[0].text, "Speaker note text");
    assert!(report.losses.iter().any(|loss| {
        loss.kind == DocumentContentLossKind::MissingText && loss.pointer == "/pages/1/text"
    }));
    assert!(report.losses.iter().any(|loss| {
        loss.kind == DocumentContentLossKind::ExternalLink
            && loss.pointer == "/pages/0/relationships/rId10"
    }));
    assert!(report.losses.iter().any(|loss| {
        loss.kind == DocumentContentLossKind::UnsupportedMedia
            && loss.pointer == "/pages/0/relationships/rId8"
    }));
    assert!(report.losses.iter().any(|loss| {
        loss.kind == DocumentContentLossKind::UnsupportedObject
            && loss.pointer == "/pages/0/relationships/rId9"
    }));
}

#[test]
fn pdf_content_extracts_text_per_page_with_page_locator() {
    let report = extract_document_content(DocumentContentKind::Pdf, source_asset(), &build_pdf())
        .expect("extract pdf content");
    assert_content_report(&report);
    assert!(report.losses.is_empty());
    assert!(report
        .text_blocks
        .iter()
        .any(|block| block.text.contains("Hello PDF content")
            && block.locator.page_number == Some(1)));
    assert!(report
        .text_blocks
        .iter()
        .all(|block| block.locator.paragraph_index.is_some()));
}

#[test]
fn malformed_or_truncated_sources_are_rejected() {
    let mut pptx = build_pptx();
    pptx.truncate(pptx.len() / 2);
    assert!(extract_document_content(DocumentContentKind::Pptx, source_asset(), &pptx).is_err());
    assert!(
        extract_document_content(DocumentContentKind::Pdf, source_asset(), b"not a pdf").is_err()
    );
    assert!(extract_document_content(DocumentContentKind::Pdf, source_asset(), &[]).is_err());
}

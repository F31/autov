use autov_contracts::document_content::{
    DocumentContentKind, DocumentContentLossKind, DocumentContentReport,
};
use autov_providers::document_content::{
    extract_document_content, DOCUMENT_CONTENT_PARSER, MAX_DOCUMENT_CONTENT_SOURCE_BYTES,
};
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, Stream};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const OFFICE_SECURITY_MACRO_MARKER: &str = "AUTOV_SECURITY_FIXTURE_MACRO_SHOULD_NOT_RUN";

fn office_security_fixture(name: &str) -> Vec<u8> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../experiments/g03_docs/fixtures/office_security")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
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
}

#[test]
fn pptx_content_uses_presentation_order_outline_notes_and_reports_losses() {
    let report = extract_document_content(DocumentContentKind::Pptx, &build_pptx())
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
    let report = extract_document_content(DocumentContentKind::Pdf, &build_pdf())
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
    assert!(extract_document_content(DocumentContentKind::Pptx, &pptx).is_err());
    assert!(extract_document_content(DocumentContentKind::Pdf, b"not a pdf").is_err());
    assert!(extract_document_content(DocumentContentKind::Pdf, &[]).is_err());
}

fn build_docx() -> Vec<u8> {
    let parts = [
        (
            "word/document.xml",
            r#"<w:document xmlns:w="w"><w:body><w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t>Course</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Section A</w:t></w:r></w:p><w:p><w:pPr><w:outlineLvl w:val="1"/></w:pPr><w:r><w:t>Subsection</w:t></w:r></w:p><w:p><w:r><w:t>Body text</w:t></w:r></w:p></w:body></w:document>"#,
        ),
        (
            "word/comments.xml",
            r#"<w:comments xmlns:w="w"><w:comment w:id="0"><w:p><w:r><w:t>A comment</w:t></w:r></w:p></w:comment></w:comments>"#,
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

#[test]
fn docx_content_extracts_title_headings_body_and_comments_loss() {
    let report = extract_document_content(DocumentContentKind::Docx, &build_docx())
        .expect("extract docx content");
    assert_content_report(&report);
    assert_eq!(report.source_kind, DocumentContentKind::Docx);
    assert_eq!(report.title.as_deref(), Some("Course"));
    let outline: Vec<_> = report
        .outline
        .iter()
        .map(|node| (node.title.as_str(), node.level))
        .collect();
    assert_eq!(outline, vec![("Section A", 1), ("Subsection", 2)]);
    assert!(report
        .text_blocks
        .iter()
        .any(|block| block.text == "Body text"
            && block.locator.page_number.is_none()
            && block.locator.paragraph_index.is_some()));
    assert!(report.losses.iter().any(|loss| {
        loss.kind == DocumentContentLossKind::UnsupportedObject && loss.pointer == "/comments"
    }));
}

#[test]
fn deterministic_document_mutations_return_validated_reports_or_structured_errors() {
    let cases = [
        (DocumentContentKind::Pdf, build_pdf()),
        (DocumentContentKind::Pptx, build_pptx()),
        (DocumentContentKind::Docx, build_docx()),
    ];
    for (kind, original) in cases {
        let mut inputs = vec![
            Vec::new(),
            vec![0_u8; 64],
            original[..(original.len() / 8).max(1)].to_vec(),
            original[..original.len() / 2].to_vec(),
            original[..original.len() - 1].to_vec(),
        ];
        let mut seed = 0x5eed_u64 ^ original.len() as u64;
        for _ in 0..64 {
            let mut mutated = original.clone();
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let index = (seed as usize) % mutated.len();
            let byte = ((seed >> 32) as u8).max(1);
            mutated[index] ^= byte;
            inputs.push(mutated);
        }
        for input in inputs {
            match extract_document_content(kind, &input) {
                Ok(report) => {
                    assert_content_report(&report);
                    assert_eq!(report.source_kind, kind);
                }
                Err(error) => {
                    assert!(!error.message.trim().is_empty());
                }
            }
        }
    }
}

fn extended_document_mutations(original: &[u8], rounds: usize) -> Vec<Vec<u8>> {
    let mut inputs = vec![
        Vec::new(),
        vec![0_u8; (original.len() / 4).max(1)],
        original[..(original.len() / 16).max(1)].to_vec(),
    ];
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64 ^ original.len() as u64;
    for _ in 0..rounds {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let mut mutated = original.to_vec();
        match (seed >> 60) & 3 {
            0 => {
                if !mutated.is_empty() {
                    let length = (seed >> 8) as usize % mutated.len();
                    mutated.truncate(length);
                }
            }
            1 => {
                if !mutated.is_empty() {
                    let flips = 1 + ((seed >> 16) as usize % 4);
                    for index in 0..flips {
                        let position = ((seed >> (24 + index * 8)) as usize) % mutated.len();
                        let mask = ((seed >> (32 + index * 4)) as u8).max(1);
                        mutated[position] ^= mask;
                    }
                }
            }
            2 => {
                let position = if mutated.is_empty() {
                    0
                } else {
                    (seed as usize) % mutated.len()
                };
                let count = 1 + ((seed >> 24) as usize % 8);
                let value = ((seed >> 32) & 0xff) as u8;
                mutated.splice(position..position, std::iter::repeat(value).take(count));
            }
            _ => {
                if mutated.len() > 1 {
                    let start = (seed as usize) % mutated.len();
                    let length = 1 + ((seed >> 24) as usize % (mutated.len() - start));
                    mutated.drain(start..(start + length).min(mutated.len()));
                } else {
                    mutated.clear();
                }
            }
        }
        inputs.push(mutated);
    }
    inputs
}

#[test]
fn extended_deterministic_fuzz_document_mutations_stay_structured() {
    for (kind, original) in [
        (DocumentContentKind::Pdf, build_pdf()),
        (DocumentContentKind::Pptx, build_pptx()),
        (DocumentContentKind::Docx, build_docx()),
    ] {
        for input in extended_document_mutations(&original, 256) {
            match extract_document_content(kind, &input) {
                Ok(report) => {
                    assert_content_report(&report);
                    assert_eq!(report.source_kind, kind);
                }
                Err(error) => {
                    assert!(!error.message.trim().is_empty());
                }
            }
        }
    }
}

#[test]
fn malformed_office_xml_inside_valid_zip_returns_structured_results() {
    fn build_zip(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in parts {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .expect("start zip file");
            writer
                .write_all(content.as_bytes())
                .expect("write zip file");
        }
        writer.finish().expect("finish zip").into_inner()
    }
    let cases = [
        (
            DocumentContentKind::Docx,
            build_zip(&[("word/document.xml", "<w:document><w:body><w:p>")]),
        ),
        (
            DocumentContentKind::Docx,
            build_zip(&[("word/document.xml", "not xml")]),
        ),
        (
            DocumentContentKind::Docx,
            build_zip(&[("word/document.xml", "<not-document/>")]),
        ),
        (
            DocumentContentKind::Docx,
            build_zip(&[("word/comments.xml", "<w:comments/>")]),
        ),
        (
            DocumentContentKind::Pptx,
            build_zip(&[("ppt/presentation.xml", "<p:presentation><p:sldIdLst>")]),
        ),
        (
            DocumentContentKind::Pptx,
            build_zip(&[("ppt/presentation.xml", "not xml")]),
        ),
        (
            DocumentContentKind::Pptx,
            build_zip(&[("ppt/slides/slide1.xml", "<p:sld>")]),
        ),
    ];
    for (kind, bytes) in cases {
        match extract_document_content(kind, &bytes) {
            Ok(report) => {
                assert_content_report(&report);
                assert_eq!(report.source_kind, kind);
            }
            Err(error) => {
                assert!(!error.message.trim().is_empty());
            }
        }
    }
}

#[test]
fn compressed_oversized_office_xml_entry_is_rejected_before_parsing() {
    const MAX_XML_ENTRY_BYTES: usize = 4 * 1024 * 1024;
    let oversized_slide = format!(
        "<p:sld xmlns:p=\"p\">{}</p:sld>",
        "x".repeat(MAX_XML_ENTRY_BYTES + 1)
    );
    let parts = [
        (
            "ppt/presentation.xml",
            r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst><p:sldId id="256" r:id="rId2"/></p:sldIdLst></p:presentation>"#,
        ),
        (
            "ppt/_rels/presentation.xml.rels",
            r#"<Relationships xmlns="r"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/></Relationships>"#,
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
    writer
        .start_file(
            "ppt/slides/slide1.xml",
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
        )
        .expect("start oversized slide");
    writer
        .write_all(oversized_slide.as_bytes())
        .expect("write oversized slide");
    let bytes = writer.finish().expect("finish zip").into_inner();
    assert!(bytes.len() < MAX_XML_ENTRY_BYTES);
    let error = extract_document_content(DocumentContentKind::Pptx, &bytes)
        .expect_err("oversized compressed XML entry must be rejected before parsing");
    assert!(error.message.contains("exceeds the XML limit"));
}

#[test]
fn pptx_resource_limit_samples_are_rejected_before_parsing() {
    fn build_zip(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in parts {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .expect("start zip file");
            writer
                .write_all(content.as_bytes())
                .expect("write zip file");
        }
        writer.finish().expect("finish zip").into_inner()
    }
    let mut many_entries = Vec::with_capacity(2049);
    for index in 0..2049 {
        many_entries.push((format!("filler/{index}.txt"), String::new()));
    }
    let many_parts = many_entries
        .iter()
        .map(|(name, content)| (name.as_str(), content.as_str()))
        .collect::<Vec<_>>();
    let entry_error = extract_document_content(DocumentContentKind::Pptx, &build_zip(&many_parts))
        .expect_err("ZIP entry count limit must reject");
    assert!(entry_error.message.contains("entry limit"));

    let slide_ids = (0..257)
        .map(|index| format!(r#"<p:sldId id="{}" r:id="rId{}"/>"#, 256 + index, index))
        .collect::<String>();
    let many_slides = format!(
        r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst>{slide_ids}</p:sldIdLst></p:presentation>"#
    );
    let empty_rels = r#"<Relationships xmlns="r"></Relationships>"#;
    let slide_error = extract_document_content(
        DocumentContentKind::Pptx,
        &build_zip(&[
            ("ppt/presentation.xml", many_slides.as_str()),
            ("ppt/_rels/presentation.xml.rels", empty_rels),
        ]),
    )
    .expect_err("slide count limit must reject");
    assert!(slide_error.message.contains("slide count 257"));
    assert!(slide_error.message.contains("256"));

    let paragraphs = (0..513)
        .map(|index| format!(r#"<a:p><a:r><a:t>paragraph-{index}</a:t></a:r></a:p>"#))
        .collect::<String>();
    let slide = format!(
        r#"<p:sld xmlns:p="p" xmlns:a="a"><p:cSld><p:spTree><p:sp><p:txBody>{paragraphs}</p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#
    );
    let presentation = r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst><p:sldId id="256" r:id="rId2"/></p:sldIdLst></p:presentation>"#;
    let slide_rels = r#"<Relationships xmlns="r"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/></Relationships>"#;
    let paragraph_error = extract_document_content(
        DocumentContentKind::Pptx,
        &build_zip(&[
            ("ppt/presentation.xml", presentation),
            ("ppt/_rels/presentation.xml.rels", slide_rels),
            ("ppt/slides/slide1.xml", slide.as_str()),
        ]),
    )
    .expect_err("paragraph count limit must reject");
    assert!(paragraph_error
        .message
        .contains("paragraph extraction limit"));
}

#[test]
fn macro_enabled_pptm_fixture_ignores_vba_payload() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../experiments/g03_docs/fixtures/pptm_macro_indicator.pptm");
    let bytes = std::fs::read(&path).expect("read macro-enabled PPTM fixture");
    assert!(
        bytes.starts_with(b"PK"),
        "PPTM must be an OOXML ZIP package"
    );
    let report = extract_document_content(DocumentContentKind::Pptx, &bytes)
        .expect("extract macro-enabled PPTM text");
    assert_content_report(&report);
    assert_eq!(report.source_kind, DocumentContentKind::Pptx);
    let serialized = serde_json::to_string(&report).expect("serialize PPTM report");
    assert!(
        !serialized.contains("G03 SYNTHETIC NON-EXECUTABLE VBA PROJECT PLACEHOLDER"),
        "VBA payload bytes must not leak into the extracted report"
    );
}

#[test]
fn pptx_external_entity_payload_is_not_resolved() {
    let marker = "XXE_PPTX_MARKER_4c8e";
    let marker_path = std::env::temp_dir().join(format!(
        "autov-pptx-xxe-marker-{}-{}.txt",
        std::process::id(),
        marker
    ));
    std::fs::write(&marker_path, marker).expect("write external entity marker");
    let file_url = format!(
        "file:///{}",
        marker_path.to_string_lossy().replace('\\', "/")
    );
    let slide_xml = format!(
        r#"<!DOCTYPE p:sld [<!ENTITY xxe SYSTEM "{file_url}">]><p:sld xmlns:p="p" xmlns:a="a"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>&xxe;</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#
    );
    let presentation = r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst><p:sldId id="256" r:id="rId2"/></p:sldIdLst></p:presentation>"#;
    let rels = r#"<Relationships xmlns="r"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/></Relationships>"#;
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in [
        ("ppt/presentation.xml", presentation),
        ("ppt/_rels/presentation.xml.rels", rels),
        ("ppt/slides/slide1.xml", slide_xml.as_str()),
    ] {
        writer
            .start_file(name, SimpleFileOptions::default())
            .expect("start zip file");
        writer
            .write_all(content.as_bytes())
            .expect("write zip file");
    }
    let bytes = writer.finish().expect("finish zip").into_inner();
    let outcome = extract_document_content(DocumentContentKind::Pptx, &bytes);
    let rendered = match &outcome {
        Ok(report) => format!("{report:?}"),
        Err(error) => format!("{error:?}"),
    };
    assert!(
        !rendered.contains(marker),
        "external entity content must not be resolved into the PPTX extraction result"
    );
    let _ = std::fs::remove_file(&marker_path);
}

#[test]
fn local_import_office_security_fixtures_never_leak_macros_or_decrypt() {
    use autov_contracts::capability::{FileSource, LocalImportRequest};
    use autov_contracts::content::ContentHash;
    use autov_contracts::ports::{CancelToken, LocalImportProvider};
    use autov_providers::LocalFileImportProvider;
    use std::time::{SystemTime, UNIX_EPOCH};

    let provider = LocalFileImportProvider::new(None, None);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "autov-office-security-import-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).expect("temp root");
    let request =
        |bytes: &[u8], path: &std::path::Path, destination: &std::path::Path| LocalImportRequest {
            source: FileSource {
                path: path.to_string_lossy().into_owned(),
                content_hash: ContentHash::from_bytes(bytes),
                byte_len: bytes.len() as u64,
            },
            destination_dir: destination.to_string_lossy().into_owned(),
            max_bytes: bytes.len() as u64,
            purpose: autov_contracts::capability::SourceFetchPurpose::ImportForEditing,
            access_right_confirmed: true,
            use_right_confirmed: true,
            declarant: "fixture".to_owned(),
            acquired_at_ms: Some(1),
            dataset: None,
        };
    for (kind, name) in [
        (DocumentContentKind::Docx, "docm_executable_macro.docm"),
        (DocumentContentKind::Pptx, "pptm_executable_macro.pptm"),
    ] {
        let bytes = office_security_fixture(name);
        let source_path = root.join(name);
        std::fs::write(&source_path, &bytes).expect("write Office fixture copy");
        let destination = root.join(format!("out-{name}"));
        let result = provider
            .import_local(
                &request(&bytes, &source_path, &destination),
                &CancelToken::default(),
            )
            .expect("macro-enabled document import");
        assert_eq!(result.media_type, kind.media_type());
        let report = result
            .format_report
            .document_content_report
            .expect("document content report");
        let serialized = serde_json::to_string(&report).expect("serialize report");
        assert!(!serialized.contains(OFFICE_SECURITY_MACRO_MARKER));
    }
    let encrypted_name = "pptx_encrypted_password.pptx";
    let encrypted_bytes = office_security_fixture(encrypted_name);
    let encrypted_path = root.join(encrypted_name);
    std::fs::write(&encrypted_path, &encrypted_bytes).expect("write encrypted fixture copy");
    let error = provider
        .import_local(
            &request(
                &encrypted_bytes,
                &encrypted_path,
                &root.join("out-encrypted"),
            ),
            &CancelToken::default(),
        )
        .expect_err("encrypted Office import must be rejected");
    assert!(!error.message.trim().is_empty());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn executable_macro_office_fixtures_ignore_vba_payload() {
    for (kind, name) in [
        (DocumentContentKind::Docx, "docm_executable_macro.docm"),
        (DocumentContentKind::Pptx, "pptm_executable_macro.pptm"),
    ] {
        let report = extract_document_content(kind, &office_security_fixture(name))
            .unwrap_or_else(|error| panic!("extract {name}: {error:?}"));
        assert_content_report(&report);
        assert_eq!(report.source_kind, kind);
        assert!(
            report
                .text_blocks
                .iter()
                .any(|block| block.text.contains("AUTOV security fixture")),
            "{name} must still yield its ordinary document text"
        );
        let serialized = serde_json::to_string(&report).expect("serialize macro fixture report");
        assert!(
            !serialized.contains(OFFICE_SECURITY_MACRO_MARKER),
            "{name} VBA macro code must not leak into the extracted report"
        );
    }
}

#[test]
fn encrypted_office_pptx_fixture_is_rejected_without_decryption() {
    let error = extract_document_content(
        DocumentContentKind::Pptx,
        &office_security_fixture("pptx_encrypted_password.pptx"),
    )
    .expect_err("encrypted PowerPoint container must be rejected");
    assert!(!error.message.trim().is_empty());
}

#[test]
fn unified_extractor_detects_docx_pptx_pdf_and_dispatches_adapters() {
    use autov_providers::document_content::{
        detect_document_content_kind, DocumentContentExtractor,
    };
    let extractor = DocumentContentExtractor::default_adapters();
    for (kind, bytes) in [
        (DocumentContentKind::Pdf, build_pdf()),
        (DocumentContentKind::Pptx, build_pptx()),
        (DocumentContentKind::Docx, build_docx()),
    ] {
        assert_eq!(detect_document_content_kind(&bytes), Some(kind));
        let report = extractor
            .extract_detected(&&bytes)
            .expect("detect content")
            .expect("known document");
        assert_eq!(report.source_kind, kind);
        assert_eq!(report.parser, DOCUMENT_CONTENT_PARSER);
    }
    let empty = DocumentContentExtractor::new(Vec::new());
    let error = empty
        .extract(DocumentContentKind::Pdf, &&build_pdf())
        .expect_err("missing adapter");
    assert_eq!(
        error.code,
        autov_contracts::error::ErrorCode::UnsupportedCapability
    );
}

#[test]
fn local_import_provider_returns_document_content_reports() {
    use autov_contracts::capability::{FileSource, LocalImportRequest};
    use autov_contracts::content::ContentHash;
    use autov_contracts::ports::{CancelToken, LocalImportProvider};
    use autov_providers::LocalFileImportProvider;
    use std::time::{SystemTime, UNIX_EPOCH};

    let provider = LocalFileImportProvider::new(None, None);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "autov-document-content-import-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).expect("temp root");
    for (kind, bytes) in [
        (DocumentContentKind::Pdf, build_pdf()),
        (DocumentContentKind::Pptx, build_pptx()),
        (DocumentContentKind::Docx, build_docx()),
    ] {
        let path = root.join(format!("input.{}", kind.format_name()));
        std::fs::write(&path, &bytes).expect("write fixture");
        let request = LocalImportRequest {
            source: FileSource {
                path: path.to_string_lossy().into_owned(),
                content_hash: ContentHash::from_bytes(&bytes),
                byte_len: bytes.len() as u64,
            },
            destination_dir: root.join(kind.format_name()).to_string_lossy().into_owned(),
            max_bytes: bytes.len() as u64,
            purpose: autov_contracts::capability::SourceFetchPurpose::ImportForEditing,
            access_right_confirmed: true,
            use_right_confirmed: true,
            declarant: "fixture".to_owned(),
            acquired_at_ms: Some(1),
            dataset: None,
        };
        let result = provider
            .import_local(&request, &CancelToken::default())
            .expect("local document import");
        assert_eq!(result.media_type, kind.media_type());
        assert_eq!(result.format_report.detected_format, kind.format_name());
        assert!(result.derivatives.is_empty());
        let report = result
            .format_report
            .document_content_report
            .expect("document content report");
        assert_eq!(report.source_kind, kind);
        assert!(report.validate().is_ok());
    }
    let _ = std::fs::remove_dir_all(root);
}

fn build_pdf_with_page_count(page_count: usize) -> Vec<u8> {
    let mut document = Document::with_version("1.5");
    let pages_id = document.new_object_id();
    let mut kids = Vec::with_capacity(page_count);
    for _ in 0..page_count {
        let mut page = Dictionary::new();
        page.set("Type", Object::Name(b"Page".to_vec()));
        page.set("Parent", Object::Reference(pages_id));
        let page_id = document.add_object(Object::Dictionary(page));
        kids.push(Object::Reference(page_id));
    }
    let mut pages = Dictionary::new();
    pages.set("Type", Object::Name(b"Pages".to_vec()));
    pages.set("Kids", Object::Array(kids));
    pages.set("Count", page_count as i64);
    pages.set(
        "MediaBox",
        Object::Array(vec![0.into(), 0.into(), 595.into(), 842.into()]),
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

fn build_encrypted_pdf() -> Vec<u8> {
    use lopdf::encryption::{EncryptionState, EncryptionVersion, Permissions};
    let mut document = Document::load_mem(&build_pdf()).expect("load plain pdf");
    document.trailer.set(
        "ID",
        Object::Array(vec![
            Object::string_literal(b"ABC"),
            Object::string_literal(b"DEF"),
        ]),
    );
    let version = EncryptionVersion::V1 {
        document: &document,
        owner_password: "owner-secret",
        user_password: "user-secret",
        permissions: Permissions::all(),
    };
    let state = EncryptionState::try_from(version).expect("encryption state");
    document.encrypt(&state).expect("encrypt pdf");
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("save encrypted pdf");
    bytes
}

fn report_fingerprint(report: &DocumentContentReport) -> String {
    autov_contracts::canonical::canonical_hash(report).expect("canonical report hash")
}

#[test]
fn encrypted_pdf_is_rejected_by_content_only_importer() {
    let error = extract_document_content(DocumentContentKind::Pdf, &build_encrypted_pdf())
        .expect_err("encrypted PDF must be rejected");
    assert!(error.message.contains("encrypted PDF"));
    assert_eq!(
        error.code,
        autov_contracts::error::ErrorCode::ValidationFailed
    );
}

#[test]
fn pdf_page_limit_is_reported_as_a_bound_not_a_crash() {
    let error = extract_document_content(DocumentContentKind::Pdf, &build_pdf_with_page_count(257))
        .expect_err("page limit must reject");
    assert!(error.message.contains("257"));
    assert!(error.message.contains("256"));
}

#[test]
fn g03_document_content_fixture_report_hashes_are_reproducible() {
    let pdf = extract_document_content(DocumentContentKind::Pdf, &build_pdf()).expect("pdf");
    let docx = extract_document_content(DocumentContentKind::Docx, &build_docx()).expect("docx");
    let pptx = extract_document_content(DocumentContentKind::Pptx, &build_pptx()).expect("pptx");
    assert_eq!(
        report_fingerprint(&pdf),
        "6edbe1463e11824f4a5b383c214bc59772b96875046f997383acc14be70d745a"
    );
    assert_eq!(
        report_fingerprint(&docx),
        "2b67c78850947f072de6647545255985f1e03b8b73fffb80109f35f6c84bc0e0"
    );
    assert_eq!(
        report_fingerprint(&pptx),
        "fe1bfb5cf4953084c9ddf578fd6be679efe65110269087c0e755bf1a0a5d1bd3"
    );
}

#[test]
fn oversized_document_is_rejected_before_parsing() {
    let bytes = vec![b'x'; MAX_DOCUMENT_CONTENT_SOURCE_BYTES + 1];
    let error =
        extract_document_content(DocumentContentKind::Pdf, &bytes).expect_err("oversized source");
    assert!(error.message.contains("exceed the content import limit"));
}

#[test]
fn docx_vba_payload_does_not_change_extracted_content() {
    fn build_zip(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in parts {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .expect("start zip file");
            writer
                .write_all(content.as_bytes())
                .expect("write zip file");
        }
        writer.finish().expect("finish zip").into_inner()
    }
    let base_parts = [(
        "word/document.xml",
        r#"<w:document xmlns:w="w"><w:body><w:p><w:r><w:t>Macro-safe body</w:t></w:r></w:p></w:body></w:document>"#,
    )];
    let baseline = extract_document_content(DocumentContentKind::Docx, &build_zip(&base_parts))
        .expect("extract baseline docx");
    let mut with_vba = base_parts.to_vec();
    with_vba.push((
        "word/_rels/document.xml.rels",
        r#"<Relationships xmlns="r"><Relationship Id="rId1" Type="http://schemas.microsoft.com/office/2006/relationships/vbaProject" Target="vbaProject.bin"/></Relationships>"#,
    ));
    with_vba.push(("word/vbaProject.bin", "VBA-MARKER-EXEC-CALC"));
    let report = extract_document_content(DocumentContentKind::Docx, &build_zip(&with_vba))
        .expect("extract docx with vba payload");
    assert_eq!(report, baseline);
    let debug = format!("{report:?}");
    assert!(!debug.contains("VBA-MARKER"));
}

#[test]
fn docx_external_entity_payload_is_not_resolved() {
    let marker = "XXE_MARKER_SECRET_7f3a";
    let marker_path = std::env::temp_dir().join(format!(
        "autov-xxe-marker-{}-{}.txt",
        std::process::id(),
        marker
    ));
    std::fs::write(&marker_path, marker).expect("write external entity marker");
    let file_url = format!(
        "file:///{}",
        marker_path.to_string_lossy().replace('\\', "/")
    );
    let xml = format!(
        r#"<!DOCTYPE w:document [<!ENTITY xxe SYSTEM "{file_url}">]><w:document xmlns:w="w"><w:body><w:p><w:r><w:t>&xxe;</w:t></w:r></w:p></w:body></w:document>"#
    );
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .start_file("word/document.xml", SimpleFileOptions::default())
        .expect("start zip file");
    writer.write_all(xml.as_bytes()).expect("write zip file");
    let bytes = writer.finish().expect("finish zip").into_inner();
    let outcome = extract_document_content(DocumentContentKind::Docx, &bytes);
    let rendered = match &outcome {
        Ok(report) => format!("{report:?}"),
        Err(error) => format!("{error:?}"),
    };
    assert!(
        !rendered.contains(marker),
        "external entity content must not be resolved into the extraction result"
    );
    let _ = std::fs::remove_file(&marker_path);
}

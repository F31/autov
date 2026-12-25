use autov_contracts::content::{AssetRef, ContentHash};
use autov_contracts::document_content::{
    DocumentContentKind, DocumentContentLocator, DocumentContentLoss, DocumentContentLossKind,
    DocumentContentReport, DocumentNote, DocumentOutlineNode, DocumentTextBlock,
    DOCUMENT_CONTENT_REPORT_SCHEMA_VERSION,
};
use autov_contracts::ids::AssetId;

fn sample_report() -> DocumentContentReport {
    DocumentContentReport {
        schema_version: DOCUMENT_CONTENT_REPORT_SCHEMA_VERSION,
        source_kind: DocumentContentKind::Pptx,
        source_asset: AssetRef {
            asset_id: AssetId::new("asset-document-content").expect("asset id"),
            content_hash: ContentHash::from_bytes(b"document bytes"),
        },
        source_media_type:
            "application/vnd.openxmlformats-officedocument.presentationml.presentation".to_owned(),
        parser: "fixture-content-parser@1".to_owned(),
        title: Some("Course outline".to_owned()),
        outline: vec![
            DocumentOutlineNode {
                node_id: "outline-1".to_owned(),
                title: "Introduction".to_owned(),
                level: 1,
                locator: DocumentContentLocator {
                    page_number: Some(1),
                    paragraph_index: None,
                },
            },
            DocumentOutlineNode {
                node_id: "outline-2".to_owned(),
                title: "Details".to_owned(),
                level: 2,
                locator: DocumentContentLocator {
                    page_number: Some(2),
                    paragraph_index: Some(0),
                },
            },
        ],
        text_blocks: vec![DocumentTextBlock {
            block_id: "text-1".to_owned(),
            text: "Body text".to_owned(),
            locator: DocumentContentLocator {
                page_number: Some(1),
                paragraph_index: Some(1),
            },
        }],
        notes: vec![DocumentNote {
            note_id: "note-1".to_owned(),
            page_number: 1,
            text: "Speaker note".to_owned(),
        }],
        losses: Vec::new(),
    }
}

#[test]
fn document_content_report_accepts_structured_text_outline_and_notes() {
    let report = sample_report();
    assert!(report.validate().is_ok());
}

#[test]
fn document_content_report_validates_locations_levels_and_identifiers() {
    let mut page_zero = sample_report();
    page_zero.text_blocks[0].locator.page_number = Some(0);
    assert!(page_zero.validate().is_err());

    let mut skipped_level = sample_report();
    skipped_level.outline[1].level = 3;
    assert!(skipped_level.validate().is_err());

    let mut duplicate = sample_report();
    let repeated = duplicate.text_blocks[0].clone();
    duplicate.text_blocks.push(repeated);
    assert!(duplicate.validate().is_err());

    let mut missing_locator = sample_report();
    missing_locator.text_blocks[0].locator = DocumentContentLocator {
        page_number: None,
        paragraph_index: None,
    };
    assert!(missing_locator.validate().is_err());

    let mut no_content = sample_report();
    no_content.outline.clear();
    no_content.text_blocks.clear();
    no_content.notes.clear();
    assert!(no_content.validate().is_err());

    let mut loss = sample_report();
    loss.losses.push(DocumentContentLoss {
        kind: DocumentContentLossKind::UnsupportedObject,
        pointer: String::new(),
        detail: "unsupported object".to_owned(),
    });
    assert!(loss.validate().is_err());
}

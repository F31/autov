use autov_contracts::content::{AssetRef, ContentHash};
use autov_contracts::document_import::{
    DocumentImportLoss, DocumentImportLossKind, DocumentImportReport, DocumentPageMode,
    DocumentPageRecord, DocumentRendererEvidence, DocumentSourceKind,
    DOCUMENT_IMPORT_REPORT_SCHEMA_VERSION,
};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::AssetId;

fn sample_report() -> DocumentImportReport {
    DocumentImportReport {
        schema_version: DOCUMENT_IMPORT_REPORT_SCHEMA_VERSION,
        source_kind: DocumentSourceKind::Pdf,
        source_asset: AssetRef {
            asset_id: AssetId::new("asset-document-1").expect("asset id"),
            content_hash: ContentHash::from_bytes(b"document source"),
        },
        source_media_type: "application/pdf".to_owned(),
        parser: "fixture-parser@1".to_owned(),
        renderer: Some(DocumentRendererEvidence {
            name: "fixture-renderer".to_owned(),
            version: "1".to_owned(),
            build_hash: ContentHash::from_bytes(b"renderer build"),
        }),
        pages: vec![DocumentPageRecord {
            page_index: 0,
            source_page_number: 1,
            width_points: 960,
            height_points: 540,
            page_blob_hash: ContentHash::from_bytes(b"page blob"),
            page_mode: DocumentPageMode::VisualOnly,
            notes: Some("speaker notes".to_owned()),
            audio: Vec::new(),
            timing: None,
            losses: Vec::new(),
        }],
        losses: Vec::new(),
        external_links: Vec::new(),
        full_support: true,
    }
}

fn loss() -> DocumentImportLoss {
    DocumentImportLoss {
        kind: DocumentImportLossKind::MissingFont,
        pointer: "/pages/0/objects/3/font".to_owned(),
        detail: "font not installed".to_owned(),
        recovery: Some("install the reviewed font or use a declared fallback".to_owned()),
    }
}

#[test]
fn document_report_requires_renderer_and_zero_losses_for_full_support() {
    assert!(sample_report().validate().is_ok());

    let mut no_renderer = sample_report();
    no_renderer.renderer = None;
    assert_eq!(
        no_renderer.validate().expect_err("no renderer").code,
        ErrorCode::ValidationFailed
    );
    let mut report_loss = sample_report();
    report_loss.losses.push(loss());
    assert!(report_loss.validate().is_err());

    let mut page_loss = sample_report();
    page_loss.pages[0].losses.push(loss());
    assert!(page_loss.validate().is_err());

    let mut external = sample_report();
    external
        .external_links
        .push("https://example.invalid".to_owned());
    assert!(external.validate().is_err());
}

#[test]
fn document_report_validates_page_identity_dimensions_and_loss_pointer() {
    let mut report = sample_report();
    report.pages[0].page_index = 1;
    assert!(report.validate().is_err());

    let mut report = sample_report();
    report.pages[0].width_points = 0;
    assert!(report.validate().is_err());

    let mut report = sample_report();
    report.losses.push(DocumentImportLoss {
        pointer: String::new(),
        ..loss()
    });
    assert!(report.validate().is_err());

    let mut report = sample_report();
    report.full_support = false;
    report.losses.push(loss());
    report
        .external_links
        .push("https://example.invalid".to_owned());
    assert!(report.validate().is_ok());
}

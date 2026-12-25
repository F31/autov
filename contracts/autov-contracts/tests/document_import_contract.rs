use autov_contracts::content::{AssetRef, ContentHash};
use autov_contracts::document_import::{
    DocumentAnimationSupport, DocumentImportLoss, DocumentImportLossKind, DocumentImportReport,
    DocumentNotesSupport, DocumentObjectEditability, DocumentObjectKind, DocumentObjectSourceRef,
    DocumentPageMode, DocumentPageObject, DocumentPageRecord, DocumentPageRepresentation,
    DocumentRendererEvidence, DocumentRepresentationKind, DocumentSemanticsSupport,
    DocumentSourceKind, DocumentStructureSupport, DocumentSupport, DocumentTextSupport,
    DocumentVisualSupport, DOCUMENT_IMPORT_REPORT_SCHEMA_VERSION,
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
            source_content_hash: ContentHash::from_bytes(b"source page content"),
            page_mode: DocumentPageMode::VisualOnly,
            representations: vec![DocumentPageRepresentation {
                kind: DocumentRepresentationKind::FullResolution,
                blob_hash: ContentHash::from_bytes(b"rendered page blob"),
                width_px: 1920,
                height_px: 1080,
                media_type: "image/png".to_owned(),
            }],
            residual_background_blob_hash: None,
            objects: Vec::new(),
            notes: Some("speaker notes".to_owned()),
            audio: Vec::new(),
            timing: None,
            losses: Vec::new(),
        }],
        losses: Vec::new(),
        external_links: Vec::new(),
        support: DocumentSupport {
            structure: DocumentStructureSupport::Full,
            visual: DocumentVisualSupport::Available,
            text: DocumentTextSupport::Full,
            semantics: DocumentSemanticsSupport::None,
            animation: DocumentAnimationSupport::Ignored,
            notes: DocumentNotesSupport::Full,
        },
    }
}

fn loss(kind: DocumentImportLossKind, pointer: &str) -> DocumentImportLoss {
    DocumentImportLoss {
        kind,
        pointer: pointer.to_owned(),
        detail: "fixture loss detail".to_owned(),
        recovery: Some("fixture recovery".to_owned()),
    }
}

fn sample_native_object() -> DocumentPageObject {
    DocumentPageObject {
        object_id: "slide1-shape17".to_owned(),
        kind: DocumentObjectKind::Text,
        editability: DocumentObjectEditability::NativeEditable,
        source_ref: DocumentObjectSourceRef {
            package_part: "ppt/slides/slide1.xml".to_owned(),
            shape_id: "17".to_owned(),
            shape_name: Some("Title 1".to_owned()),
            paragraph_range: None,
            run_range: None,
        },
        losses: Vec::new(),
    }
}

#[test]
fn document_report_requires_renderer_and_representation_for_visual_claims() {
    assert!(sample_report().validate().is_ok());

    let mut no_renderer = sample_report();
    no_renderer.renderer = None;
    assert_eq!(
        no_renderer.validate().expect_err("no renderer").code,
        ErrorCode::ValidationFailed
    );

    let mut no_representation = sample_report();
    no_representation.pages[0].representations.clear();
    assert!(no_representation.validate().is_err());

    let mut no_renderer_no_visual = sample_report();
    no_renderer_no_visual.renderer = None;
    no_renderer_no_visual.support.visual = DocumentVisualSupport::Unavailable;
    no_renderer_no_visual.pages[0].representations.clear();
    assert!(no_renderer_no_visual.validate().is_ok());

    let mut external = sample_report();
    external
        .external_links
        .push("https://example.invalid".to_owned());
    external.support.visual = DocumentVisualSupport::Degraded;
    assert!(external.validate().is_ok());
}

#[test]
fn mixed_page_requires_residual_background_and_native_object() {
    let mut mixed = sample_report();
    mixed.pages[0].page_mode = DocumentPageMode::Mixed;
    mixed.pages[0].objects.push(sample_native_object());
    mixed.pages[0].residual_background_blob_hash = Some(ContentHash::from_bytes(b"residual page"));
    mixed.support.semantics = DocumentSemanticsSupport::Subset;
    assert!(mixed.validate().is_ok());

    let mut no_residual = mixed.clone();
    no_residual.pages[0].residual_background_blob_hash = None;
    assert!(no_residual.validate().is_err());

    let mut visual_only = sample_report();
    visual_only.pages[0].objects.push(sample_native_object());
    assert!(visual_only.validate().is_err());

    let mut unsupported = sample_report();
    unsupported.pages[0].page_mode = DocumentPageMode::Unsupported;
    assert!(unsupported.validate().is_err());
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
        ..loss(DocumentImportLossKind::MissingFont, "ignored")
    });
    assert!(report.validate().is_err());

    let mut report = sample_report();
    report
        .losses
        .push(loss(DocumentImportLossKind::MissingFont, "/pages/0/fonts"));
    report.support.visual = DocumentVisualSupport::Degraded;
    report.support.animation = DocumentAnimationSupport::Full;
    report.pages[0].losses.push(loss(
        DocumentImportLossKind::AnimationDowngraded,
        "/pages/0/timing",
    ));
    assert!(report.validate().is_err());
}

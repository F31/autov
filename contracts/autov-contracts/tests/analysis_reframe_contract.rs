use autov_contracts::analysis::{
    AnalysisSourceRef, NormalizedRect, ReframeAspect, ReframePreset, VisualContentKind,
};
use autov_contracts::analysis_reframe::{
    build_multi_aspect_reframe_plans, build_reframe_plan, KeyContentRegion, ReframeDeliveryStatus,
    ReframeDeliveryVariant,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::AssetId;

fn source() -> AnalysisSourceRef {
    AnalysisSourceRef {
        asset_id: AssetId::new("asset-reframe").expect("asset"),
        content_hash: ContentHash::from_bytes(b"source-reframe"),
    }
}

fn region(x: f64, width: f64, kind: VisualContentKind) -> KeyContentRegion {
    KeyContentRegion {
        kind,
        rect: NormalizedRect {
            x,
            y: 0.1,
            width,
            height: 0.8,
        },
        label: "key content".to_owned(),
    }
}

#[test]
fn same_analysis_generates_landscape_and_portrait_preserving_key_content() {
    let regions = vec![region(0.4, 0.2, VisualContentKind::Person)];
    let plans = build_multi_aspect_reframe_plans(source(), "reframe-1", 1_920, 1_080, &regions)
        .expect("multi aspect plans");
    assert_eq!(plans.len(), 2);
    assert_eq!(plans[0].aspect, ReframeAspect::Landscape16x9);
    assert_eq!(plans[1].aspect, ReframeAspect::Portrait9x16);
    assert_eq!(plans[0].preset, ReframePreset::Person);
    for plan in &plans {
        plan.validate_key_content(&regions)
            .expect("covers key content");
        assert!(plan.crop.width > 0.0 && plan.crop.height > 0.0);
    }
    assert!(plans[1].crop.width < plans[0].crop.width);
}

#[test]
fn each_aspect_rejects_key_content_it_cannot_cover() {
    let wide_regions = vec![
        region(0.05, 0.4, VisualContentKind::Screen),
        region(0.55, 0.4, VisualContentKind::Slides),
    ];
    let landscape = build_reframe_plan(
        source(),
        "reframe-wide",
        1_920,
        1_080,
        ReframeAspect::Landscape16x9,
        ReframePreset::Screen,
        &wide_regions,
    )
    .expect("landscape can cover wide content");
    landscape
        .validate_key_content(&wide_regions)
        .expect("landscape");
    let error = build_reframe_plan(
        source(),
        "reframe-wide",
        1_920,
        1_080,
        ReframeAspect::Portrait9x16,
        ReframePreset::Screen,
        &wide_regions,
    )
    .expect_err("portrait cannot cover wide content");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    let mut missing = landscape;
    missing.crop.width = 0.2;
    assert_eq!(
        missing
            .validate_key_content(&wide_regions)
            .expect_err("crop obscuring content rejected")
            .code,
        ErrorCode::ValidationFailed
    );
}

#[test]
fn reframe_delivery_variants_retry_independently() {
    let regions = vec![region(0.4, 0.2, VisualContentKind::Person)];
    let plans = build_multi_aspect_reframe_plans(source(), "reframe-retry", 1_920, 1_080, &regions)
        .expect("plans");
    let mut landscape =
        ReframeDeliveryVariant::new("landscape".to_owned(), plans[0].clone()).expect("variant");
    let mut portrait =
        ReframeDeliveryVariant::new("portrait".to_owned(), plans[1].clone()).expect("variant");
    landscape.mark_succeeded().expect("landscape succeeds");
    portrait
        .mark_failed("encoder busy")
        .expect("portrait fails independently");
    assert_eq!(landscape.status, ReframeDeliveryStatus::Succeeded);
    assert_eq!(landscape.attempts, 0);
    assert_eq!(portrait.status, ReframeDeliveryStatus::Failed);
    assert_eq!(portrait.attempts, 1);
    portrait.retry_failed().expect("portrait retry");
    assert_eq!(portrait.status, ReframeDeliveryStatus::Pending);
    assert_eq!(portrait.last_error, None);
    portrait
        .mark_succeeded()
        .expect("portrait succeeds after retry");
    assert_eq!(portrait.status, ReframeDeliveryStatus::Succeeded);
    assert!(landscape.mark_failed("late failure").is_err());
}

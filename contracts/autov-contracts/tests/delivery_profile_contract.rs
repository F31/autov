use autov_contracts::analysis::ReframeAspect;
use autov_contracts::content::ContentHash;
use autov_contracts::delivery_profile::{
    DeliveryProfile, DeliveryRevision, DeliveryRevisionStatus, DeliveryVariantOverride,
    SubtitlePolicy,
};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{PlanId, ProjectId, RevisionId};

fn profile() -> DeliveryProfile {
    DeliveryProfile {
        profile_id: "delivery-landscape".to_owned(),
        version: "1.0.0".to_owned(),
        width: 1_920,
        height: 1_080,
        fps_num: 30,
        fps_den: 1,
        container: "mp4".to_owned(),
        video_codec: "h264".to_owned(),
        audio_codec: Some("aac".to_owned()),
        subtitle_policy: SubtitlePolicy::Required,
        subtitle_format: Some("srt".to_owned()),
        cover_required: true,
        cover_width: Some(1_280),
        cover_height: Some(720),
    }
}

fn variant(variant_id: &str, aspect: ReframeAspect) -> DeliveryVariantOverride {
    DeliveryVariantOverride {
        variant_id: variant_id.to_owned(),
        aspect,
        width: None,
        height: None,
        subtitle_policy: None,
        cover_required: None,
    }
}

fn revision_id() -> RevisionId {
    RevisionId::new("revision-delivery").expect("revision id")
}

fn project_id() -> ProjectId {
    ProjectId::new("project-delivery").expect("project id")
}

#[test]
fn delivery_profile_is_versioned_hashed_and_validated() {
    let profile = profile();
    profile.validate().expect("valid profile");
    let hash = profile.content_hash().expect("profile hash");
    assert_eq!(hash, profile.content_hash().expect("stable hash"));
    let mut changed = profile.clone();
    changed.width = 1_280;
    changed.height = 720;
    assert_ne!(
        profile.content_hash().unwrap(),
        changed.content_hash().unwrap()
    );
    let mut invalid = profile.clone();
    invalid.width = 1_921;
    assert_eq!(
        invalid.validate().expect_err("odd width").code,
        ErrorCode::ValidationFailed
    );
    let mut invalid = profile.clone();
    invalid.subtitle_format = None;
    assert_eq!(
        invalid
            .validate()
            .expect_err("required subtitles need format")
            .code,
        ErrorCode::ValidationFailed
    );
    let mut no_subtitles = profile;
    no_subtitles.subtitle_policy = SubtitlePolicy::NotApplicable;
    no_subtitles.subtitle_format = None;
    assert!(no_subtitles.validate().is_ok());
}

#[test]
fn delivery_variants_share_composition_revision_and_retry_independently() {
    let profile = profile();
    let mut landscape = DeliveryRevision::from_profile(
        "delivery-rev-landscape".to_owned(),
        project_id(),
        revision_id(),
        &profile,
        &variant("landscape", ReframeAspect::Landscape16x9),
        1_000,
    )
    .expect("landscape delivery");
    let mut portrait = DeliveryRevision::from_profile(
        "delivery-rev-portrait".to_owned(),
        project_id(),
        revision_id(),
        &profile,
        &DeliveryVariantOverride {
            variant_id: "portrait".to_owned(),
            aspect: ReframeAspect::Portrait9x16,
            width: Some(1_080),
            height: Some(1_920),
            subtitle_policy: None,
            cover_required: None,
        },
        1_000,
    )
    .expect("portrait delivery");
    assert_eq!(landscape.revision_id, portrait.revision_id);
    assert_eq!(landscape.revision_id, revision_id());
    assert_ne!(
        landscape.delivery_revision_id,
        portrait.delivery_revision_id
    );
    assert_eq!(portrait.width, 1_080);
    assert_eq!(portrait.height, 1_920);
    landscape
        .bind_plan(PlanId::new("plan-landscape").expect("plan"))
        .expect("bind plan");
    landscape
        .mark_failed("encoder busy")
        .expect("landscape failure");
    assert_eq!(landscape.status, DeliveryRevisionStatus::Failed);
    assert_eq!(landscape.attempts, 1);
    assert_eq!(portrait.status, DeliveryRevisionStatus::Pending);
    portrait
        .mark_succeeded(vec![autov_contracts::content::ArtifactRef {
            artifact_id: autov_contracts::ids::ArtifactId::new("artifact-portrait")
                .expect("artifact"),
            content_hash: ContentHash::from_bytes(b"portrait video"),
        }])
        .expect("portrait success");
    assert_eq!(portrait.status, DeliveryRevisionStatus::Succeeded);
    landscape.retry_failed().expect("landscape retry");
    assert_eq!(landscape.status, DeliveryRevisionStatus::Pending);
    landscape
        .mark_succeeded(vec![autov_contracts::content::ArtifactRef {
            artifact_id: autov_contracts::ids::ArtifactId::new("artifact-landscape")
                .expect("artifact"),
            content_hash: ContentHash::from_bytes(b"landscape video"),
        }])
        .expect("landscape success");
    landscape.validate().expect("valid final revision");
    portrait.validate().expect("valid portrait revision");
}

#[test]
fn delivery_override_cannot_carry_subtitle_content_changes() {
    let json = r#"{"variant_id":"portrait","aspect":"portrait_9x16","subtitle_text":"changed"}"#;
    let parsed = serde_json::from_str::<DeliveryVariantOverride>(json);
    assert!(
        parsed.is_err(),
        "delivery override must not carry subtitle text"
    );
    let invalid = DeliveryVariantOverride {
        variant_id: "portrait".to_owned(),
        aspect: ReframeAspect::Portrait9x16,
        width: Some(1_080),
        height: None,
        subtitle_policy: None,
        cover_required: None,
    };
    assert_eq!(
        invalid.validate().expect_err("partial dims").code,
        ErrorCode::ValidationFailed
    );
}

use autov_contracts::analysis::ReframeAspect;
use autov_contracts::content::ContentHash;
use autov_contracts::delivery::{
    AcceptanceReport, DeliveryStatus, PolicyStatus, ReviewStatus, TechnicalStatus,
};
use autov_contracts::delivery_profile::{
    DeliveryProfile, DeliveryRevision, DeliveryVariantOverride, SubtitlePolicy,
};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{AcceptanceId, JobId, PlanId, ProjectId, RevisionId};
use autov_contracts::publish_kit::{
    PublishItemRole, PublishItemState, PublishMetadata, PublishProvenance,
    PUBLISH_KIT_SCHEMA_VERSION,
};
use autov_core::publish_kit::{
    verify_publish_kit_directory, write_publish_kit, write_publish_metadata_update,
    PublishKitWriteRequest,
};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path =
            std::env::temp_dir().join(format!("autov-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&path)?;
        Ok(Self { path })
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn profile(subtitles: SubtitlePolicy) -> DeliveryProfile {
    DeliveryProfile {
        profile_id: "publish-profile".to_owned(),
        version: "1.0.0".to_owned(),
        width: 1_920,
        height: 1_080,
        fps_num: 30,
        fps_den: 1,
        container: "mp4".to_owned(),
        video_codec: "h264".to_owned(),
        audio_codec: Some("aac".to_owned()),
        subtitle_policy: subtitles,
        subtitle_format: (subtitles == SubtitlePolicy::Required).then(|| "srt".to_owned()),
        cover_required: false,
        cover_width: None,
        cover_height: None,
    }
}

fn delivery(subtitles: SubtitlePolicy) -> Result<DeliveryRevision, Box<dyn std::error::Error>> {
    let profile = profile(subtitles);
    Ok(DeliveryRevision::from_profile(
        "delivery-publish-1".to_owned(),
        ProjectId::new("publish-project")?,
        RevisionId::new("publish-revision")?,
        &profile,
        &DeliveryVariantOverride {
            variant_id: "landscape".to_owned(),
            aspect: ReframeAspect::Landscape16x9,
            width: None,
            height: None,
            subtitle_policy: None,
            cover_required: None,
        },
        1_000,
    )?)
}

fn metadata(title: &str) -> PublishMetadata {
    PublishMetadata {
        schema_version: PUBLISH_KIT_SCHEMA_VERSION,
        title: title.to_owned(),
        description: "Publish kit description".to_owned(),
        tags: vec!["education".to_owned()],
        locale: Some("zh".to_owned()),
    }
}

fn provenance(delivery: &DeliveryRevision) -> PublishProvenance {
    PublishProvenance {
        schema_version: PUBLISH_KIT_SCHEMA_VERSION,
        project_id: delivery.project_id.clone(),
        revision_id: delivery.revision_id.clone(),
        delivery_revision_id: delivery.delivery_revision_id.clone(),
        profile_id: delivery.profile_id.clone(),
        profile_version: delivery.profile_version.clone(),
        profile_hash: delivery.profile_hash.clone(),
        source_artifacts: Vec::new(),
        generated_at_ms: 1_000,
    }
}

fn acceptance(delivery: &DeliveryRevision) -> Result<AcceptanceReport, Box<dyn std::error::Error>> {
    Ok(AcceptanceReport {
        acceptance_id: AcceptanceId::new("acceptance-publish")?,
        job_id: JobId::new("job-publish")?,
        plan_id: PlanId::new("plan-publish")?,
        plan_hash: ContentHash::from_bytes(b"publish plan"),
        project_id: Some(delivery.project_id.clone()),
        revision_id: Some(delivery.revision_id.clone()),
        goal: None,
        required_outputs: Vec::new(),
        technical_status: TechnicalStatus::Passed,
        policy_status: PolicyStatus::NotRequired,
        review_status: ReviewStatus::Pending,
        delivery_status: DeliveryStatus::ReadyForReview,
        losses: Vec::new(),
        warnings: Vec::new(),
        evidence_refs: Vec::new(),
        review: None,
        created_at_ms: 1_000,
        updated_at_ms: 1_000,
    })
}

#[test]
fn publish_kit_writes_versions_reuses_video_and_rejects_empty_subtitles(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = TestDir::new("publish-kit-writer")?;
    let delivery_one = delivery(SubtitlePolicy::Required)?;
    let metadata_one = metadata("Old title");
    let provenance_one = provenance(&delivery_one);
    let acceptance_one = acceptance(&delivery_one)?;
    let video = b"fake video bytes v1";
    let subtitle = b"1\n00:00:00,000 --> 00:00:01,000\nsubtitle\n";
    let manifest_one = write_publish_kit(
        &temp.path,
        &PublishKitWriteRequest {
            delivery_revision: &delivery_one,
            metadata: &metadata_one,
            provenance: &provenance_one,
            acceptance: &acceptance_one,
            video,
            subtitle: Some(subtitle),
            cover: None,
            kit_version: 1,
            generated_at_ms: 2_000,
        },
    )?;
    assert_eq!(manifest_one.kit_version, 1);
    let v1 = temp.path.join("v0001");
    verify_publish_kit_directory(&v1)?;
    assert!(v1.join("video.mp4").exists());
    assert!(v1.join("subtitles.srt").exists());
    assert!(!v1.join("cover.png").exists());
    assert!(v1.join("metadata.json").exists());
    assert!(v1.join("provenance.json").exists());
    assert!(v1.join("acceptance.json").exists());
    let video_hash = ContentHash::from_bytes(video);
    let video_file = manifest_one
        .items
        .iter()
        .find_map(|item| match item {
            PublishItemState::Present(file) if file.role == PublishItemRole::Video => {
                Some(file.clone())
            }
            _ => None,
        })
        .expect("video item");
    assert_eq!(video_file.content_hash, video_hash);
    assert!(manifest_one.items.iter().any(|item| matches!(
        item,
        PublishItemState::NotApplicable {
            role: PublishItemRole::Cover,
            ..
        }
    )));

    let plan = write_publish_metadata_update(&temp.path, 1, 2, &metadata("New title"), 3_000)?;
    assert_eq!(plan.changes.changed_fields, vec!["title"]);
    assert_eq!(plan.changes.from_kit_version, 1);
    assert_eq!(plan.changes.to_kit_version, 2);
    assert!(v1.join("metadata.json").exists(), "old version kept");
    let v2 = temp.path.join("v0002");
    let manifest_two = verify_publish_kit_directory(&v2)?;
    assert!(v2.join("changes.json").exists());
    let video_file_two = manifest_two
        .items
        .iter()
        .find_map(|item| match item {
            PublishItemState::Present(file) if file.role == PublishItemRole::Video => {
                Some(file.clone())
            }
            _ => None,
        })
        .expect("video item v2");
    assert_eq!(video_file_two, video_file);
    let duplicate = write_publish_kit(
        &temp.path,
        &PublishKitWriteRequest {
            delivery_revision: &delivery_one,
            metadata: &metadata_one,
            provenance: &provenance_one,
            acceptance: &acceptance_one,
            video,
            subtitle: Some(subtitle),
            cover: None,
            kit_version: 1,
            generated_at_ms: 4_000,
        },
    )
    .expect_err("existing version immutable");
    assert_eq!(duplicate.code, ErrorCode::AlreadyExists);
    std::fs::write(v2.join("video.mp4"), b"tampered")?;
    assert_eq!(
        verify_publish_kit_directory(&v2)
            .expect_err("tampering detected")
            .code,
        ErrorCode::ValidationFailed
    );

    let no_subtitle_delivery = delivery(SubtitlePolicy::NotApplicable)?;
    let provenance_two = provenance(&no_subtitle_delivery);
    let acceptance_two = acceptance(&no_subtitle_delivery)?;
    let other_root = temp.path.join("no-subtitles");
    let manifest = write_publish_kit(
        &other_root,
        &PublishKitWriteRequest {
            delivery_revision: &no_subtitle_delivery,
            metadata: &metadata_one,
            provenance: &provenance_two,
            acceptance: &acceptance_two,
            video,
            subtitle: None,
            cover: None,
            kit_version: 1,
            generated_at_ms: 5_000,
        },
    )?;
    assert!(!other_root.join("v0001").join("subtitles.srt").exists());
    assert!(manifest.items.iter().any(|item| matches!(
        item,
        PublishItemState::NotApplicable {
            role: PublishItemRole::Subtitle,
            ..
        }
    )));
    Ok(())
}

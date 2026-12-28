use autov_contracts::analysis::ReframeAspect;
use autov_contracts::content::{ArtifactRef, ContentHash};
use autov_contracts::delivery_profile::{
    DeliveryProfile, DeliveryRevisionStatus, DeliveryVariantOverride, SubtitlePolicy,
};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{ArtifactId, ProjectId, RevisionId};
use autov_infra::SqliteUnitOfWork;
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
        std::fs::create_dir_all(path.join(".autov"))?;
        Ok(Self { path })
    }

    fn database(&self) -> PathBuf {
        self.path.join(".autov").join("autov.db")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn profile() -> DeliveryProfile {
    DeliveryProfile {
        profile_id: "delivery-storage".to_owned(),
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

#[test]
fn delivery_profiles_and_variant_revisions_persist_and_retry_independently(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("delivery-profile-persist")?;
    let project_id = ProjectId::new("project-delivery-persist")?;
    let revision_id = RevisionId::new("revision-delivery-persist")?;
    let profile = profile();
    let portrait = DeliveryVariantOverride {
        variant_id: "portrait".to_owned(),
        aspect: ReframeAspect::Portrait9x16,
        width: Some(1_080),
        height: Some(1_920),
        subtitle_policy: None,
        cover_required: None,
    };
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let hash = autov_core::delivery_profile::save_delivery_profile(&mut uow, &profile, 1_000)?;
    assert_eq!(
        autov_core::delivery_profile::save_delivery_profile(&mut uow, &profile, 1_001)?,
        hash
    );
    let stored =
        autov_core::delivery_profile::get_delivery_profile(&mut uow, "delivery-storage", "1.0.0")?
            .expect("profile persisted");
    assert_eq!(stored, profile);
    let mut changed = profile.clone();
    changed.width = 1_280;
    changed.height = 720;
    assert_eq!(
        autov_core::delivery_profile::save_delivery_profile(&mut uow, &changed, 1_002)
            .expect_err("same profile version with different content conflicts")
            .code,
        ErrorCode::AlreadyExists
    );
    let mut delivery = autov_core::delivery_profile::create_delivery_revision(
        &mut uow,
        "delivery-rev-portrait".to_owned(),
        project_id.clone(),
        revision_id.clone(),
        "delivery-storage",
        "1.0.0",
        &portrait,
        2_000,
    )?;
    assert_eq!(delivery.profile_hash, hash);
    assert_eq!(delivery.revision_id, revision_id);
    delivery.mark_failed("encoder unavailable")?;
    let delivery = autov_core::delivery_profile::update_delivery_revision(&mut uow, &delivery)?;
    assert_eq!(delivery.status, DeliveryRevisionStatus::Failed);
    drop(uow);
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let found =
        autov_core::delivery_profile::get_delivery_revision(&mut uow, "delivery-rev-portrait")?
            .expect("revision persisted");
    assert_eq!(found.status, DeliveryRevisionStatus::Failed);
    assert_eq!(found.attempts, 1);
    let listed =
        autov_core::delivery_profile::list_delivery_revisions(&mut uow, &project_id, &revision_id)?;
    assert_eq!(listed.len(), 1);
    let mut retried = found;
    retried.retry_failed()?;
    retried.mark_succeeded(vec![ArtifactRef {
        artifact_id: ArtifactId::new("artifact-delivery")?,
        content_hash: ContentHash::from_bytes(b"delivery output"),
    }])?;
    let retried = autov_core::delivery_profile::update_delivery_revision(&mut uow, &retried)?;
    assert_eq!(retried.status, DeliveryRevisionStatus::Succeeded);
    drop(uow);
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let final_revision =
        autov_core::delivery_profile::get_delivery_revision(&mut uow, "delivery-rev-portrait")?
            .expect("final revision");
    assert_eq!(final_revision.status, DeliveryRevisionStatus::Succeeded);
    assert_eq!(final_revision.artifacts.len(), 1);
    Ok(())
}

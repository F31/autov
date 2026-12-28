use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{ProjectId, RevisionId};
use autov_contracts::publish_kit::{
    changed_metadata_fields, PublishFile, PublishItemRole, PublishItemState, PublishKitManifest,
    PublishMetadata, PUBLISH_KIT_SCHEMA_VERSION,
};

fn file(role: PublishItemRole, name: &str, bytes: u64) -> PublishItemState {
    PublishItemState::Present(PublishFile {
        role,
        file_name: name.to_owned(),
        content_hash: ContentHash::from_bytes(name.as_bytes()),
        byte_len: bytes,
    })
}

fn manifest(items: Vec<PublishItemState>) -> PublishKitManifest {
    PublishKitManifest {
        schema_version: PUBLISH_KIT_SCHEMA_VERSION,
        project_id: ProjectId::new("publish-project").expect("project"),
        revision_id: RevisionId::new("publish-revision").expect("revision"),
        delivery_revision_id: "delivery-rev-1".to_owned(),
        kit_version: 1,
        generated_at_ms: 1_000,
        items,
    }
}

fn complete_items() -> Vec<PublishItemState> {
    vec![
        file(PublishItemRole::Video, "video.mp4", 100),
        file(PublishItemRole::Subtitle, "subtitles.srt", 10),
        file(PublishItemRole::Cover, "cover.png", 20),
        file(PublishItemRole::Metadata, "metadata.json", 30),
        file(PublishItemRole::Provenance, "provenance.json", 40),
        file(PublishItemRole::Acceptance, "acceptance.json", 50),
    ]
}

#[test]
fn complete_publish_manifest_requires_video_and_declared_subtitles() {
    manifest(complete_items())
        .validate()
        .expect("complete manifest");
    let mut missing = manifest(complete_items());
    missing
        .items
        .retain(|item| item.role() != PublishItemRole::Video);
    assert_eq!(
        missing.validate().expect_err("video required").code,
        ErrorCode::ValidationFailed
    );
    let mut no_sub = manifest(vec![
        file(PublishItemRole::Video, "video.mp4", 100),
        PublishItemState::NotApplicable {
            role: PublishItemRole::Subtitle,
            reason: "goal does not request subtitles".to_owned(),
        },
        file(PublishItemRole::Cover, "cover.png", 20),
        file(PublishItemRole::Metadata, "metadata.json", 30),
        file(PublishItemRole::Provenance, "provenance.json", 40),
        file(PublishItemRole::Acceptance, "acceptance.json", 50),
    ]);
    no_sub.validate().expect("explicit not_applicable subtitle");
    no_sub
        .items
        .retain(|item| item.role() != PublishItemRole::Subtitle);
    assert!(no_sub.validate().is_err());
}

#[test]
fn publish_file_names_reject_path_traversal_and_empty_subtitles() {
    let mut items = complete_items();
    items[0] = file(PublishItemRole::Video, "../video.mp4", 100);
    assert_eq!(
        manifest(items)
            .validate()
            .expect_err("traversal rejected")
            .code,
        ErrorCode::ValidationFailed
    );
    let mut items = complete_items();
    items[1] = file(PublishItemRole::Subtitle, "subtitles.srt", 0);
    assert!(manifest(items).validate().is_err());
}

#[test]
fn metadata_changes_are_explicit_and_require_an_actual_change() {
    let previous = PublishMetadata {
        schema_version: PUBLISH_KIT_SCHEMA_VERSION,
        title: "Old".to_owned(),
        description: "Old description".to_owned(),
        tags: vec!["education".to_owned()],
        locale: Some("zh".to_owned()),
    };
    let next = PublishMetadata {
        title: "New".to_owned(),
        description: "New description".to_owned(),
        ..previous.clone()
    };
    assert_eq!(
        changed_metadata_fields(&previous, &next).expect("changed fields"),
        vec!["title", "description"]
    );
    assert_eq!(
        changed_metadata_fields(&previous, &previous)
            .expect_err("no-op metadata update rejected")
            .code,
        ErrorCode::ValidationFailed
    );
}

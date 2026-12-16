use autov_contracts::content::{
    ArtifactKind, ArtifactRef, AssetRef, ContentHash, Representation, RightsRecord, RightsStatus,
};
use autov_contracts::ids::{ArtifactId, AssetId};

#[test]
fn content_hash_requires_sha256_shape_and_normalizes_case() {
    let hash = ContentHash::new("0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef")
        .expect("valid hash");
    assert_eq!(
        hash.as_str(),
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
    );
    assert!(ContentHash::new("abc").is_err());
    assert!(ContentHash::new("z".repeat(64)).is_err());
    assert_eq!(
        ContentHash::from_bytes(b"same bytes"),
        ContentHash::from_bytes(b"same bytes")
    );
    assert_ne!(
        ContentHash::from_bytes(b"same bytes"),
        ContentHash::from_bytes(b"different bytes")
    );
}

#[test]
fn rights_are_conservative_by_default_and_refs_bind_identity_to_hash() {
    let rights = RightsRecord::default();
    assert_eq!(rights.status, RightsStatus::Unknown);
    assert!(!rights.commercial_use);
    assert!(!rights.distribution);
    let asset_a = AssetRef {
        asset_id: AssetId::new("asset-1").expect("id"),
        content_hash: ContentHash::from_bytes(b"a"),
    };
    let asset_b = AssetRef {
        content_hash: ContentHash::from_bytes(b"b"),
        ..asset_a.clone()
    };
    assert_ne!(asset_a, asset_b);
    let artifact_a = ArtifactRef::new(
        ArtifactId::new("artifact-1").expect("id"),
        ContentHash::from_bytes(b"a"),
    );
    let artifact_b = ArtifactRef::new(
        ArtifactId::new("artifact-2").expect("id"),
        ContentHash::from_bytes(b"a"),
    );
    assert_ne!(artifact_a, artifact_b);
}

#[test]
fn representation_metadata_round_trips_and_keeps_the_artifact_hash() {
    let representation = Representation {
        representation_id: "proxy-720p".to_owned(),
        artifact_id: ArtifactId::new("artifact-1").expect("id"),
        content_hash: ContentHash::from_bytes(b"proxy"),
        purpose: "proxy".to_owned(),
        media_type: "video/mp4".to_owned(),
        created_at_ms: 1_700_000_000_000,
    };
    let json = serde_json::to_string(&representation).expect("serialize");
    let decoded: Representation = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, representation);
    assert_eq!(decoded.content_hash, ContentHash::from_bytes(b"proxy"));
    let artifact_kind = ArtifactKind::Thumbnail;
    assert_eq!(
        serde_json::to_string(&artifact_kind).expect("kind"),
        "\"thumbnail\""
    );
}

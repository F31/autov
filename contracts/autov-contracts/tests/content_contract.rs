use autov_contracts::content::{
    ArtifactKind, ArtifactRef, AssetKind, AssetRef, AssetRelation, AssetRelationKind, AssetUsage,
    ContentHash, ContentRetentionRoot, DatasetColumnSpec, DatasetDiagnostic, DatasetDiagnosticCode,
    DatasetImportSpec, DatasetReport, DatasetSnapshot, DatasetValueKind, KnowledgeApplicability,
    KnowledgeKind, KnowledgePack, KnowledgePackEntry, Representation, RepresentationKind,
    RetentionRootKind, RetentionTarget, RightsRecord, RightsStatus, RightsUse,
    DATASET_SNAPSHOT_SCHEMA_VERSION,
};
use autov_contracts::ids::{ArtifactId, AssetId, KnowledgeEntryId};
use serde_json::json;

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
fn content_hash_deserialization_enforces_shape_and_normalizes_case() {
    let uppercase = "0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef";
    let deserialized: ContentHash =
        serde_json::from_str(&format!("\"{uppercase}\"")).expect("valid serialized hash");
    assert_eq!(deserialized.as_str(), uppercase.to_ascii_lowercase());
    let mut invalid = vec![
        String::new(),
        "abc".to_owned(),
        "../../escape".to_owned(),
        "..\\..\\escape".to_owned(),
        "C:\\escape".to_owned(),
        "\\\\server\\share\\escape".to_owned(),
        "file.txt:stream".to_owned(),
        "CON".to_owned(),
        "NUL".to_owned(),
        format!("{}\\escape", "a".repeat(300)),
        "z".repeat(64),
    ];
    invalid.push("0123456789abcdef".repeat(3));
    for invalid in invalid {
        let encoded = serde_json::to_string(&invalid).expect("encode invalid hash");
        let error = serde_json::from_str::<ContentHash>(&encoded)
            .expect_err("invalid serialized content hash must be rejected");
        assert!(!error.to_string().trim().is_empty());
    }
    assert!(
        serde_json::from_str::<ContentHash>("123").is_err(),
        "non-string JSON must not deserialize as a content hash"
    );
}

#[test]
fn rights_are_conservative_by_default_and_refs_bind_identity_to_hash() {
    let rights = RightsRecord::default();
    assert_eq!(rights.status, RightsStatus::Unknown);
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
fn legacy_rights_fields_are_rejected() {
    let legacy = json!({
        "status": "unknown",
        "commercial_use": true,
        "distribution": true
    });
    let result: Result<RightsRecord, _> = serde_json::from_value(legacy);
    assert!(
        result.is_err(),
        "legacy commercial/distribution booleans must not be accepted"
    );
}

#[test]
fn representation_metadata_round_trips_and_keeps_the_artifact_hash() {
    let representation = Representation {
        representation_id: "proxy-720p".to_owned(),
        asset_id: AssetId::new("asset-1").expect("id"),
        artifact_id: Some(ArtifactId::new("artifact-1").expect("id")),
        content_hash: ContentHash::from_bytes(b"proxy"),
        purpose: "proxy".to_owned(),
        media_type: "video/mp4".to_owned(),
        created_at_ms: 1_700_000_000_000,
        representation_kind: autov_contracts::content::RepresentationKind::Proxy,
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

#[test]
fn content_hub_asset_kinds_usage_lineage_and_proxy_rules_round_trip() {
    assert_eq!(
        serde_json::to_string(&AssetKind::SourceAsset).expect("asset kind"),
        "\"source_asset\""
    );
    assert_eq!(
        serde_json::to_string(&AssetKind::MediaAsset).expect("asset kind"),
        "\"media_asset\""
    );
    assert_eq!(
        serde_json::to_string(&AssetKind::DatasetAsset).expect("asset kind"),
        "\"dataset_asset\""
    );
    assert!(RepresentationKind::Original.production_input_allowed());
    assert!(RepresentationKind::Mezzanine.production_input_allowed());
    assert!(!RepresentationKind::Proxy.production_input_allowed());
    assert!(!RepresentationKind::Thumbnail.production_input_allowed());
    assert!(!RepresentationKind::Delivery.production_input_allowed());

    let usage = AssetUsage {
        usage_id: "usage-1".to_owned(),
        asset_id: AssetId::new("asset-1").expect("id"),
        content_hash: ContentHash::from_bytes(b"a"),
        representation_id: None,
        purpose: "test".to_owned(),
        project_id: None,
        revision_id: None,
        created_at_ms: 1,
    };
    usage.validate().expect("valid usage");
    let json = serde_json::to_string(&usage).expect("serialize");
    let decoded: AssetUsage = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, usage);

    let relation = AssetRelation {
        relation_id: "relation-1".to_owned(),
        from_asset_id: AssetId::new("asset-1").expect("id"),
        from_content_hash: ContentHash::from_bytes(b"a"),
        to_asset_id: AssetId::new("asset-2").expect("id"),
        to_content_hash: ContentHash::from_bytes(b"b"),
        relation_kind: AssetRelationKind::ReboundFrom,
        project_id: None,
        revision_id: None,
        created_at_ms: 1,
    };
    relation.validate().expect("valid relation");
    let mut self_relation = relation.clone();
    self_relation.to_asset_id = self_relation.from_asset_id.clone();
    self_relation.to_content_hash = self_relation.from_content_hash.clone();
    assert!(self_relation.validate().is_err());
}

#[test]
fn dataset_schema_requires_a_declared_string_stable_key() {
    let spec = DatasetImportSpec {
        source: "inventory".to_owned(),
        key: "product_id".to_owned(),
        expected_rows: Some(2),
        columns: vec![
            DatasetColumnSpec {
                name: "product_id".to_owned(),
                kind: DatasetValueKind::String,
                unit: None,
                required: true,
            },
            DatasetColumnSpec {
                name: "price".to_owned(),
                kind: DatasetValueKind::Number,
                unit: Some("CNY".to_owned()),
                required: true,
            },
        ],
    };
    spec.validate().expect("valid dataset schema");
    let mut empty_source = spec.clone();
    empty_source.source = " ".to_owned();
    assert!(empty_source.validate().is_err());
    let mut missing_key = spec.clone();
    missing_key.key = "unknown".to_owned();
    assert!(missing_key.validate().is_err());
    let mut numeric_key = spec;
    numeric_key.key = "price".to_owned();
    assert!(numeric_key.validate().is_err());
}

#[test]
fn knowledge_pack_requires_source_rights_and_unique_entries() {
    let entry = KnowledgePackEntry {
        knowledge_id: KnowledgeEntryId::new("k_cache_001").expect("knowledge id"),
        kind: KnowledgeKind::DomainFact,
        locator: "第3页 §缓存".to_owned(),
        title: "缓存命中与版本".to_owned(),
        body: "缓存键必须包含版本信息。".to_owned(),
        tags: vec!["cache".to_owned()],
        keywords: vec!["缓存".to_owned()],
        applicability: KnowledgeApplicability::default(),
        review_ref: Some("review-1".to_owned()),
        version: 1,
        trust_tier: autov_contracts::content::KnowledgeTrustTier::T2,
    };
    let pack = KnowledgePack {
        source_ref: "handbook-2026".to_owned(),
        rights_ref: "rights-local-1".to_owned(),
        entries: vec![entry.clone()],
    };
    pack.validate().expect("valid knowledge pack");
    let mut empty_rights = pack.clone();
    empty_rights.rights_ref = " ".to_owned();
    assert!(empty_rights.validate().is_err());
    let mut duplicate = pack;
    duplicate.entries.push(entry);
    assert!(duplicate.validate().is_err());
}

#[test]
fn rights_unknown_values_and_use_constraints_are_conservative() {
    let conservative = RightsRecord::default();
    for rights_use in [
        RightsUse::Access,
        RightsUse::Use,
        RightsUse::Commercial,
        RightsUse::Distribution,
        RightsUse::Attribution,
    ] {
        assert!(!conservative.permits(rights_use));
        assert!(conservative.check_use(rights_use).is_err());
    }

    let mut rights = RightsRecord {
        access_right: RightsStatus::Declared,
        use_right: RightsStatus::Verified,
        commercial_right: RightsStatus::Declared,
        distribution_right: RightsStatus::Declared,
        attribution_right: RightsStatus::Declared,
        ..RightsRecord::default()
    };
    assert!(rights.permits(RightsUse::Access));
    assert!(rights.permits(RightsUse::Use));
    assert!(rights.permits(RightsUse::Commercial));
    assert!(rights.permits(RightsUse::Distribution));
    assert!(!rights.permits(RightsUse::Attribution));

    rights.attribution = Some("Credit: Example".to_owned());
    assert!(rights.permits(RightsUse::Attribution));
    rights
        .check_uses(&[RightsUse::Access, RightsUse::Use])
        .expect("declared uses");

    rights.commercial_right = RightsStatus::Unknown;
    assert!(!rights.permits(RightsUse::Commercial));
    rights.attribution_right = RightsStatus::Rejected;
    assert!(!rights.permits(RightsUse::Attribution));
}

#[test]
fn delivered_retention_root_must_target_an_artifact() {
    let valid = ContentRetentionRoot {
        target: RetentionTarget::Artifact {
            artifact_id: ArtifactId::new("artifact-1").expect("artifact id"),
        },
        kind: RetentionRootKind::DeliveredArtifact,
        reason: "delivered".to_owned(),
        created_by: "test".to_owned(),
        created_at_ms: 1,
    };
    valid.validate().expect("valid delivered root");
    let invalid = ContentRetentionRoot {
        target: RetentionTarget::Asset {
            asset_id: AssetId::new("asset-1").expect("asset id"),
        },
        ..valid
    };
    assert!(invalid.validate().is_err());
}

fn dataset_snapshot() -> DatasetSnapshot {
    DatasetSnapshot {
        schema_version: DATASET_SNAPSHOT_SCHEMA_VERSION,
        report: DatasetReport {
            source: "inventory".to_owned(),
            source_hash: ContentHash::from_bytes(b"inventory-source"),
            key: "product_id".to_owned(),
            row_count: 2,
            columns: vec![
                DatasetColumnSpec {
                    name: "product_id".to_owned(),
                    kind: DatasetValueKind::String,
                    unit: None,
                    required: true,
                },
                DatasetColumnSpec {
                    name: "price".to_owned(),
                    kind: DatasetValueKind::Number,
                    unit: Some("CNY".to_owned()),
                    required: true,
                },
            ],
            diagnostics: Vec::new(),
        },
        rows: vec![
            json!({ "product_id": "p1", "price": 12.5 }),
            json!({ "product_id": "p2", "price": 7.0 }),
        ],
    }
}

fn snapshot_error_reason(error: &autov_contracts::error::CoreError) -> Option<&str> {
    error
        .details
        .as_ref()
        .and_then(|details| details.get("reason"))
        .and_then(|reason| reason.as_str())
}

#[test]
fn dataset_snapshots_validate_rows_keys_types_and_bounds() {
    let snapshot = dataset_snapshot();
    snapshot.validate().expect("valid dataset snapshot");
    let encoded = serde_json::to_vec(&snapshot).expect("serialize snapshot");
    let decoded: DatasetSnapshot = serde_json::from_slice(&encoded).expect("decode snapshot");
    decoded.validate().expect("round-trip snapshot");

    let mut unsupported = snapshot.clone();
    unsupported.schema_version += 1;
    let error = unsupported
        .validate()
        .expect_err("unsupported dataset snapshot version must fail");
    assert_eq!(
        error.code,
        autov_contracts::error::ErrorCode::UnsupportedSchemaVersion
    );

    let mut row_mismatch = snapshot.clone();
    row_mismatch.report.row_count = 3;
    let error = row_mismatch
        .validate()
        .expect_err("row count must match the report");
    assert_eq!(
        snapshot_error_reason(&error),
        Some("dataset_row_count_mismatch")
    );

    let mut extra = snapshot.clone();
    extra.rows[0]["extra"] = json!(1);
    let error = extra.validate().expect_err("extra columns must fail");
    assert_eq!(snapshot_error_reason(&error), Some("dataset_extra_column"));

    let mut missing = snapshot.clone();
    missing.rows[0]["price"] = serde_json::Value::Null;
    let error = missing
        .validate()
        .expect_err("required values cannot be null");
    assert_eq!(snapshot_error_reason(&error), Some("dataset_missing_value"));

    let mut wrong_type = snapshot.clone();
    wrong_type.rows[0]["product_id"] = json!(1);
    let error = wrong_type.validate().expect_err("types must match");
    assert_eq!(snapshot_error_reason(&error), Some("dataset_invalid_type"));

    let mut duplicate = snapshot.clone();
    duplicate
        .rows
        .push(json!({ "product_id": "p1", "price": 3.0 }));
    duplicate.report.row_count = 3;
    let error = duplicate
        .validate()
        .expect_err("duplicate stable keys must fail");
    assert_eq!(snapshot_error_reason(&error), Some("dataset_duplicate_key"));

    let mut long = snapshot.clone();
    long.rows[0]["product_id"] = json!("x".repeat(65 * 1024));
    let error = long.validate().expect_err("long text must fail");
    assert_eq!(snapshot_error_reason(&error), Some("dataset_text_too_long"));

    let mut diagnosed = snapshot;
    diagnosed.report.diagnostics.push(DatasetDiagnostic {
        code: DatasetDiagnosticCode::MissingValue,
        row: Some(1),
        column: Some("price".to_owned()),
        message: "missing".to_owned(),
    });
    let error = diagnosed
        .validate()
        .expect_err("diagnosed reports must not compile");
    assert_eq!(
        snapshot_error_reason(&error),
        Some("dataset_report_has_diagnostics")
    );
}

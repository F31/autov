use autov_contracts::component::ComponentSlotValue;
use autov_contracts::component_pack::{
    build_component_instance, ComponentDefinition, ComponentPackLicense, ComponentPackManifest,
    ComponentSlotDefinition, ComponentSlotKind, RegisteredComponentPack,
    COMPONENT_PACK_SCHEMA_VERSION,
};
use autov_contracts::content::{AssetRef, ContentHash};
use autov_contracts::error::{CoreError, ErrorCode};
use autov_contracts::ids::{AssetId, ComponentInstanceId, PackId, RevisionId, SceneId};
use autov_contracts::semantic::{SemanticTargetKey, StableTargetRef};
use autov_contracts::semantic_source::{
    component_semantic_declarations, ComponentPackInstanceBinding, ComponentSemanticEntry,
};
use std::collections::{BTreeMap, BTreeSet};

fn text_slot(
    name: &str,
    required: bool,
    max_text_bytes: Option<u32>,
    default: Option<&str>,
) -> ComponentSlotDefinition {
    ComponentSlotDefinition {
        name: name.to_owned(),
        kind: ComponentSlotKind::Text,
        required,
        max_text_bytes,
        minimum: None,
        maximum: None,
        unit: None,
        default: default.map(|text| ComponentSlotValue::Text {
            text: text.to_owned(),
        }),
    }
}

fn manifest() -> ComponentPackManifest {
    ComponentPackManifest {
        schema_version: COMPONENT_PACK_SCHEMA_VERSION,
        pack_id: PackId::new("pack-card").expect("pack id"),
        version: "1.0.0".to_owned(),
        license: ComponentPackLicense {
            identifier: "Apache-2.0".to_owned(),
            notice: Some("Example component pack".to_owned()),
        },
        allowed_features: BTreeSet::from(["2d".to_owned(), "2.5d".to_owned()]),
        components: vec![ComponentDefinition {
            component_id: "card".to_owned(),
            stable_subobjects: vec!["title".to_owned(), "subtitle".to_owned()],
            semantics: vec![ComponentSemanticEntry {
                key: SemanticTargetKey::Slot {
                    name: "title".to_owned(),
                },
                targets: vec!["title".to_owned()],
                locked: false,
            }],
            slots: vec![
                text_slot("title", true, Some(32), Some("Untitled")),
                text_slot("headline", true, Some(64), None),
                ComponentSlotDefinition {
                    name: "count".to_owned(),
                    kind: ComponentSlotKind::Number,
                    required: false,
                    max_text_bytes: None,
                    minimum: Some(0.0),
                    maximum: Some(10.0),
                    unit: Some("items".to_owned()),
                    default: None,
                },
                ComponentSlotDefinition {
                    name: "active".to_owned(),
                    kind: ComponentSlotKind::Boolean,
                    required: false,
                    max_text_bytes: None,
                    minimum: None,
                    maximum: None,
                    unit: None,
                    default: Some(ComponentSlotValue::Boolean { value: true }),
                },
                ComponentSlotDefinition {
                    name: "dataset".to_owned(),
                    kind: ComponentSlotKind::Asset,
                    required: false,
                    max_text_bytes: None,
                    minimum: None,
                    maximum: None,
                    unit: None,
                    default: None,
                },
            ],
            required_features: BTreeSet::from(["2d".to_owned()]),
        }],
    }
}

fn valid_values() -> BTreeMap<String, ComponentSlotValue> {
    BTreeMap::from([
        (
            "headline".to_owned(),
            ComponentSlotValue::Text {
                text: "GPU facts".to_owned(),
            },
        ),
        (
            "count".to_owned(),
            ComponentSlotValue::Number { value: 5.0 },
        ),
    ])
}

fn reason(error: &CoreError) -> Option<&str> {
    error
        .details
        .as_ref()
        .and_then(|details| details.get("reason"))
        .and_then(|reason| reason.as_str())
}

#[test]
fn manifest_round_trips_and_hash_covers_declarations() {
    let manifest = manifest();
    manifest.validate().expect("valid component pack");
    let hash = manifest.content_hash().expect("content hash");

    let encoded = serde_json::to_string(&manifest).expect("serialize manifest");
    let decoded: ComponentPackManifest =
        serde_json::from_str(&encoded).expect("deserialize manifest");
    assert_eq!(decoded, manifest);
    assert_eq!(decoded.content_hash().expect("hash"), hash);

    let semantic = manifest.semantic_manifest().expect("semantic view");
    assert_eq!(semantic.pack_id, manifest.pack_id);
    assert_eq!(semantic.version, manifest.version);
    assert_eq!(semantic.hash, hash);
    assert_eq!(semantic.components.len(), 1);
    assert_eq!(semantic.components[0].component_id, "card");

    let binding = ComponentPackInstanceBinding {
        revision_id: RevisionId::new("rev-1").expect("revision"),
        instance_id: ComponentInstanceId::new("component-1").expect("instance"),
        component_id: "card".to_owned(),
        pack_id: manifest.pack_id.clone(),
        version: manifest.version.clone(),
        hash: hash.clone(),
    };
    let declarations =
        component_semantic_declarations(&semantic, &binding).expect("semantic declarations");
    assert_eq!(declarations.len(), 1);
    assert_eq!(
        declarations[0].target,
        StableTargetRef::ComponentSubobject {
            instance_id: ComponentInstanceId::new("component-1").expect("instance"),
            subobject_id: "title".to_owned(),
        }
    );

    let mut license_changed = manifest.clone();
    license_changed.license.notice = Some("Different notice".to_owned());
    assert_ne!(license_changed.content_hash().expect("hash"), hash);

    let mut slot_changed = manifest.clone();
    slot_changed.components[0].slots[0].default = Some(ComponentSlotValue::Text {
        text: "Different default".to_owned(),
    });
    assert_ne!(slot_changed.content_hash().expect("hash"), hash);

    let mut feature_changed = manifest;
    feature_changed.allowed_features.insert("3d".to_owned());
    assert_ne!(feature_changed.content_hash().expect("hash"), hash);
}

#[test]
fn slot_schema_and_builder_validate_instances() {
    let manifest = manifest();
    let data_ref = AssetRef {
        asset_id: AssetId::new("dataset-1").expect("asset"),
        content_hash: ContentHash::from_bytes(b"dataset-snapshot"),
    };
    let instance = build_component_instance(
        &manifest,
        SceneId::new("scene-1").expect("scene"),
        ComponentInstanceId::new("component-1").expect("instance"),
        "card",
        valid_values(),
        Some(data_ref.clone()),
    )
    .expect("valid component instance");
    assert_eq!(
        instance.pack_hash,
        manifest.content_hash().expect("manifest hash")
    );
    assert_eq!(
        instance.stable_subobject_ids,
        vec!["title".to_owned(), "subtitle".to_owned()]
    );
    assert!(!instance.slot_values.contains_key("title"));
    assert_eq!(instance.slot_values["headline"].clone(), {
        ComponentSlotValue::Text {
            text: "GPU facts".to_owned(),
        }
    });
    assert_eq!(instance.data_ref, Some(data_ref));
    manifest
        .validate_instance(&instance)
        .expect("built instance validates against the pack");

    let mut missing_required = instance.clone();
    missing_required.slot_values.remove("headline");
    let error = manifest
        .validate_instance(&missing_required)
        .expect_err("missing required slot without default must fail");
    assert_eq!(reason(&error), Some("missing_required_slot"));

    let mut unknown = instance.clone();
    unknown.slot_values.insert(
        "unknown".to_owned(),
        ComponentSlotValue::Text {
            text: "extra".to_owned(),
        },
    );
    let error = manifest
        .validate_instance(&unknown)
        .expect_err("unknown slot must fail");
    assert_eq!(reason(&error), Some("unknown_slot"));

    let mut type_mismatch = instance.clone();
    type_mismatch.slot_values.insert(
        "headline".to_owned(),
        ComponentSlotValue::Number { value: 1.0 },
    );
    let error = manifest
        .validate_instance(&type_mismatch)
        .expect_err("slot kind mismatch must fail");
    assert_eq!(reason(&error), Some("slot_type_mismatch"));

    let mut too_long = instance.clone();
    too_long.slot_values.insert(
        "title".to_owned(),
        ComponentSlotValue::Text {
            text: "x".repeat(33),
        },
    );
    let error = manifest
        .validate_instance(&too_long)
        .expect_err("overlong text must fail");
    assert_eq!(reason(&error), Some("slot_text_too_long"));
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("slot"))
            .and_then(|slot| slot.as_str()),
        Some("title")
    );

    let mut out_of_range = instance;
    out_of_range.slot_values.insert(
        "count".to_owned(),
        ComponentSlotValue::Number { value: 11.0 },
    );
    let error = manifest
        .validate_instance(&out_of_range)
        .expect_err("number outside the declared range must fail");
    assert_eq!(reason(&error), Some("slot_number_out_of_range"));
}

#[test]
fn instance_binding_must_match_component_pack_and_subobjects() {
    let manifest = manifest();
    let instance = build_component_instance(
        &manifest,
        SceneId::new("scene-1").expect("scene"),
        ComponentInstanceId::new("component-1").expect("instance"),
        "card",
        valid_values(),
        None,
    )
    .expect("valid component instance");

    let mut wrong_version = instance.clone();
    wrong_version.pack_version = "2.0.0".to_owned();
    let error = manifest
        .validate_instance(&wrong_version)
        .expect_err("wrong pack version must fail");
    assert_eq!(reason(&error), Some("pack_binding_mismatch"));

    let mut wrong_hash = instance.clone();
    wrong_hash.pack_hash = ContentHash::from_bytes(b"different-manifest");
    let error = manifest
        .validate_instance(&wrong_hash)
        .expect_err("wrong pack hash must fail");
    assert_eq!(reason(&error), Some("pack_binding_mismatch"));

    let mut unknown_component = instance.clone();
    unknown_component.component_id = "missing".to_owned();
    let error = manifest
        .validate_instance(&unknown_component)
        .expect_err("unknown component must fail");
    assert_eq!(error.code, ErrorCode::NotFound);
    assert_eq!(reason(&error), Some("unknown_component"));

    let mut wrong_subobjects = instance;
    wrong_subobjects.stable_subobject_ids.pop();
    let error = manifest
        .validate_instance(&wrong_subobjects)
        .expect_err("stable subobject mismatch must fail");
    assert_eq!(reason(&error), Some("stable_subobject_mismatch"));
}

#[test]
fn manifest_rejects_invalid_schema_license_features_and_semantics() {
    let mut wrong_version = manifest();
    wrong_version.schema_version += 1;
    let error = wrong_version.validate().expect_err("unsupported schema");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
    assert_eq!(reason(&error), Some("unsupported_schema_version"));

    let mut empty = manifest();
    empty.components.clear();
    let error = empty.validate().expect_err("empty pack");
    assert_eq!(reason(&error), Some("empty_component_list"));

    let mut bad_pack_version = manifest();
    bad_pack_version.version = " ".to_owned();
    let error = bad_pack_version.validate().expect_err("empty version");
    assert_eq!(reason(&error), Some("invalid_pack_version"));

    let mut bad_license = manifest();
    bad_license.license.identifier.clear();
    let error = bad_license.validate().expect_err("empty license");
    assert_eq!(reason(&error), Some("invalid_license"));

    let mut duplicate_component = manifest();
    let duplicate = duplicate_component.components[0].clone();
    duplicate_component.components.push(duplicate);
    let error = duplicate_component
        .validate()
        .expect_err("duplicate component");
    assert_eq!(reason(&error), Some("duplicate_component_id"));

    let mut bad_feature = manifest();
    bad_feature
        .allowed_features
        .insert("bad feature".to_owned());
    let error = bad_feature.validate().expect_err("invalid feature name");
    assert_eq!(reason(&error), Some("invalid_feature"));

    let mut undeclared_feature = manifest();
    undeclared_feature.components[0]
        .required_features
        .insert("3d".to_owned());
    let error = undeclared_feature
        .validate()
        .expect_err("required feature must be allowed");
    assert_eq!(reason(&error), Some("feature_not_allowed"));

    let mut duplicate_slot = manifest();
    let slot = duplicate_slot.components[0].slots[0].clone();
    duplicate_slot.components[0].slots.push(slot);
    let error = duplicate_slot.validate().expect_err("duplicate slot");
    assert_eq!(reason(&error), Some("duplicate_slot"));

    let mut numeric_text = manifest();
    numeric_text.components[0].slots[0].minimum = Some(0.0);
    let error = numeric_text
        .validate()
        .expect_err("text slot cannot declare numeric range");
    assert_eq!(reason(&error), Some("invalid_slot_schema"));

    let mut wrong_default = manifest();
    wrong_default.components[0].slots[0].default = Some(ComponentSlotValue::Number { value: 1.0 });
    let error = wrong_default
        .validate()
        .expect_err("default must match slot kind");
    assert_eq!(reason(&error), Some("slot_type_mismatch"));

    let mut unknown_semantic_target = manifest();
    unknown_semantic_target.components[0].semantics[0].targets = vec!["missing".to_owned()];
    let error = unknown_semantic_target
        .validate()
        .expect_err("semantic target must be a declared subobject");
    assert_eq!(reason(&error), Some("unknown_semantic_target"));
}

#[test]
fn registered_component_pack_requires_matching_hash_and_review() {
    let manifest = manifest();
    let hash = manifest.content_hash().expect("hash");
    let record = RegisteredComponentPack::new(manifest.clone(), "review:pack-card@1.0.0", 1_000)
        .expect("registered pack");
    assert_eq!(record.content_hash, hash);
    record.validate().expect("valid registered record");

    let mut tampered = record.clone();
    tampered.content_hash = ContentHash::from_bytes(b"different");
    let error = tampered.validate().expect_err("hash mismatch must fail");
    assert_eq!(reason(&error), Some("pack_hash_mismatch"));

    let error = RegisteredComponentPack::new(manifest.clone(), " ", 1_000)
        .expect_err("empty review reference must fail");
    assert_eq!(reason(&error), Some("invalid_review_ref"));

    let error = RegisteredComponentPack::new(manifest, "review", 0)
        .expect_err("non-positive registration time must fail");
    assert_eq!(reason(&error), Some("invalid_registration_time"));
}

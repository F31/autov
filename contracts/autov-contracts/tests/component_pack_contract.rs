use autov_contracts::component::{
    ComponentManualOverride, ComponentOverrideProperty, ComponentSlotValue,
};
use autov_contracts::component_pack::{
    build_component_instance, ComponentAnimationIntentDefinition, ComponentDefinition,
    ComponentPackLicense, ComponentPackManifest, ComponentSlotDefinition, ComponentSlotKind,
    ComponentStyleDefinition, ComponentStyleOverride, RegisteredComponentPack,
    COMPONENT_PACK_SCHEMA_VERSION, MAX_COMPONENT_PACK_MANIFEST_BYTES,
};
use autov_contracts::component_template::{
    ComponentAnimationTemplate, ComponentDatasetBarChartTemplate, ComponentDatasetLabelTemplate,
    ComponentDatasetTemplate, ComponentDatasetTextStyle, ComponentIsoStackTemplate,
    ComponentKeyframe, ComponentLayerContent, ComponentLayerTemplate, ComponentRectTemplate,
    ComponentTemplate, ComponentTextTemplate, TemplateNumber, TemplateText,
};
use autov_contracts::composition::{AnimationProperty, Color, Transform};
use autov_contracts::content::{AssetRef, ContentHash};
use autov_contracts::editability::{
    ComponentEditOperation, ComponentEditability, EditabilityLevel,
};
use autov_contracts::error::{CoreError, ErrorCode};
use autov_contracts::ids::{AssetId, ComponentInstanceId, PackId, RevisionId, SceneId};
use autov_contracts::illustration::{IllustrationKind, FEATURE_2_5D};
use autov_contracts::semantic::{SemanticTargetKey, StableTargetRef};
use autov_contracts::semantic_source::{
    component_semantic_declarations, ComponentPackInstanceBinding, ComponentSemanticEntry,
};
use autov_contracts::time::RationalTime;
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

fn template_layer(subobject_id: &str, content: ComponentLayerContent) -> ComponentLayerTemplate {
    ComponentLayerTemplate {
        subobject_id: subobject_id.to_owned(),
        parent: None,
        transform: Default::default(),
        opacity: TemplateNumber::Literal { value: 1.0 },
        content,
    }
}

fn text_content(binding: TemplateText, font_size: f64, color: Color) -> ComponentLayerContent {
    ComponentLayerContent::Text(ComponentTextTemplate {
        text: binding,
        font_family: "Noto Sans SC".to_owned(),
        font_fallbacks: Vec::new(),
        font_size: TemplateNumber::Literal { value: font_size },
        color,
        max_width: Some(280.0),
        line_height: None,
    })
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
            stable_subobjects: vec![
                "background".to_owned(),
                "title".to_owned(),
                "subtitle".to_owned(),
            ],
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
            template: ComponentTemplate {
                layers: vec![
                    template_layer(
                        "background",
                        ComponentLayerContent::Rect(ComponentRectTemplate {
                            width: TemplateNumber::Literal { value: 320.0 },
                            height: TemplateNumber::Literal { value: 180.0 },
                            color: Color::opaque(12, 20, 32),
                            corner_radius: 8.0,
                        }),
                    ),
                    template_layer(
                        "title",
                        text_content(
                            TemplateText::Slot {
                                name: "title".to_owned(),
                            },
                            28.0,
                            Color::opaque(255, 255, 255),
                        ),
                    ),
                    template_layer(
                        "subtitle",
                        text_content(
                            TemplateText::Slot {
                                name: "headline".to_owned(),
                            },
                            18.0,
                            Color::opaque(190, 200, 220),
                        ),
                    ),
                ],
                animations: vec![ComponentAnimationTemplate {
                    target_subobject: "title".to_owned(),
                    property: AnimationProperty::Opacity,
                    keyframes: vec![
                        ComponentKeyframe {
                            time: RationalTime::new(0, 1, 1).expect("time"),
                            value: TemplateNumber::Literal { value: 0.0 },
                        },
                        ComponentKeyframe {
                            time: RationalTime::new(1, 1, 1).expect("time"),
                            value: TemplateNumber::Literal { value: 1.0 },
                        },
                    ],
                }],
                dataset: None,
            },
            illustration: None,
            styles: Vec::new(),
            animation_intents: Vec::new(),
            required_features: BTreeSet::from(["2d".to_owned()]),
            editability: Some(ComponentEditability {
                levels: BTreeSet::from([EditabilityLevel::E1, EditabilityLevel::E2]),
                operations: BTreeSet::from([
                    ComponentEditOperation::SetSlot,
                    ComponentEditOperation::SetDataRef,
                    ComponentEditOperation::OverrideTransform,
                    ComponentEditOperation::OverrideOpacity,
                    ComponentEditOperation::OverrideText,
                    ComponentEditOperation::OverrideColor,
                    ComponentEditOperation::OverrideWidth,
                    ComponentEditOperation::OverrideHeight,
                    ComponentEditOperation::OverrideCornerRadius,
                ]),
            }),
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

fn style_and_intent_manifest() -> ComponentPackManifest {
    let mut manifest = manifest();
    let component = &mut manifest.components[0];
    if let Some(editability) = &mut component.editability {
        editability.operations.extend([
            ComponentEditOperation::SetStyleOverride,
            ComponentEditOperation::SetAnimationIntent,
        ]);
    }
    component.styles = vec![ComponentStyleDefinition {
        style_id: "dark".to_owned(),
        overrides: BTreeMap::from([
            (
                "background".to_owned(),
                ComponentStyleOverride {
                    color: Some(Color::opaque(1, 2, 3)),
                    opacity: None,
                },
            ),
            (
                "title".to_owned(),
                ComponentStyleOverride {
                    color: Some(Color::opaque(4, 5, 6)),
                    opacity: None,
                },
            ),
        ]),
    }];
    component.animation_intents = vec![ComponentAnimationIntentDefinition {
        intent_id: "slide".to_owned(),
        animations: vec![ComponentAnimationTemplate {
            target_subobject: "background".to_owned(),
            property: AnimationProperty::X,
            keyframes: vec![
                ComponentKeyframe {
                    time: RationalTime::new(0, 1, 1).expect("time"),
                    value: TemplateNumber::Literal { value: 0.0 },
                },
                ComponentKeyframe {
                    time: RationalTime::new(1, 1, 1).expect("time"),
                    value: TemplateNumber::Literal { value: 20.0 },
                },
            ],
        }],
    }];
    manifest
}

fn illustrative_manifest() -> ComponentPackManifest {
    let mut manifest = manifest();
    manifest.allowed_features.insert(FEATURE_2_5D.to_owned());
    let component = &mut manifest.components[0];
    component.illustration = Some(IllustrationKind::Isometric2p5d);
    component.required_features.insert(FEATURE_2_5D.to_owned());
    component.template.layers[0].transform.rotation_deg = TemplateNumber::Literal { value: 45.0 };
    component.template.layers[0].transform.scale_y = TemplateNumber::Literal {
        value: 0.577_350_26,
    };
    manifest
}

fn iso_stack_manifest() -> ComponentPackManifest {
    let mut manifest = illustrative_manifest();
    manifest.components[0].template.layers[0].content =
        ComponentLayerContent::IsoStack(ComponentIsoStackTemplate {
            plate_count: TemplateNumber::Literal { value: 3.0 },
            plate_width: TemplateNumber::Literal { value: 200.0 },
            plate_height: TemplateNumber::Literal { value: 80.0 },
            plate_gap: TemplateNumber::Literal { value: 10.0 },
            color: Color::opaque(40, 80, 160),
        });
    if let Some(editability) = &mut manifest.components[0].editability {
        editability
            .operations
            .remove(&ComponentEditOperation::OverrideCornerRadius);
    }
    manifest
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

    let mut editability_changed = manifest.clone();
    if let Some(editability) = &mut editability_changed.components[0].editability {
        editability
            .operations
            .remove(&ComponentEditOperation::OverrideText);
    }
    assert_ne!(editability_changed.content_hash().expect("hash"), hash);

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
        vec![
            "background".to_owned(),
            "title".to_owned(),
            "subtitle".to_owned()
        ]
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
    for legacy_version in 1..COMPONENT_PACK_SCHEMA_VERSION {
        let mut legacy = manifest();
        legacy.schema_version = legacy_version;
        let error = legacy
            .validate()
            .expect_err("legacy component pack schema must be rejected");
        assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
        assert_eq!(reason(&error), Some("unsupported_schema_version"));
    }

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

#[test]
fn manifest_validates_templates() {
    let mut empty_template = manifest();
    empty_template.components[0].template = ComponentTemplate::default();
    let error = empty_template
        .validate()
        .expect_err("current schema requires a template");
    assert_eq!(reason(&error), Some("empty_component_template"));

    let mut missing_layer = manifest();
    missing_layer.components[0].template.layers.pop();
    let error = missing_layer
        .validate()
        .expect_err("template layers must match stable subobjects");
    assert_eq!(reason(&error), Some("template_subobject_mismatch"));

    let mut unknown_parent = manifest();
    unknown_parent.components[0].template.layers[0].parent = Some("missing".to_owned());
    let error = unknown_parent
        .validate()
        .expect_err("unknown template parent must fail");
    assert_eq!(reason(&error), Some("unknown_template_parent"));

    let mut cycle = manifest();
    cycle.components[0].template.layers[0].parent = Some("title".to_owned());
    cycle.components[0].template.layers[1].parent = Some("background".to_owned());
    let error = cycle
        .validate()
        .expect_err("template layer cycle must fail");
    assert_eq!(reason(&error), Some("template_layer_cycle"));

    let mut unknown_binding = manifest();
    if let ComponentLayerContent::Text(text) =
        &mut unknown_binding.components[0].template.layers[1].content
    {
        text.text = TemplateText::Slot {
            name: "missing".to_owned(),
        };
    }
    let error = unknown_binding
        .validate()
        .expect_err("unknown slot binding must fail");
    assert_eq!(reason(&error), Some("unknown_slot_binding"));

    let mut optional_binding = manifest();
    optional_binding.components[0].template.layers[1]
        .transform
        .x = TemplateNumber::Slot {
        name: "count".to_owned(),
    };
    let error = optional_binding
        .validate()
        .expect_err("optional slot without default cannot be bound");
    assert_eq!(
        reason(&error),
        Some("optional_slot_binding_without_default")
    );

    let mut wrong_kind = manifest();
    wrong_kind.components[0].template.layers[1].transform.x = TemplateNumber::Slot {
        name: "title".to_owned(),
    };
    let error = wrong_kind
        .validate()
        .expect_err("numeric binding must use a number slot");
    assert_eq!(reason(&error), Some("slot_binding_kind_mismatch"));

    let mut unknown_animation_target = manifest();
    unknown_animation_target.components[0].template.animations[0].target_subobject =
        "missing".to_owned();
    let error = unknown_animation_target
        .validate()
        .expect_err("animation target must be a template layer");
    assert_eq!(reason(&error), Some("unknown_animation_target"));

    let mut duplicate_animation = manifest();
    let duplicate = duplicate_animation.components[0].template.animations[0].clone();
    duplicate_animation.components[0]
        .template
        .animations
        .push(duplicate);
    let error = duplicate_animation
        .validate()
        .expect_err("duplicate animation target/property must fail");
    assert_eq!(reason(&error), Some("duplicate_animation"));

    let mut invalid_keyframes = manifest();
    invalid_keyframes.components[0].template.animations[0].keyframes[1].time =
        RationalTime::new(0, 1, 1).expect("time");
    let error = invalid_keyframes
        .validate()
        .expect_err("keyframes must be strictly ordered");
    assert_eq!(reason(&error), Some("invalid_animation_keyframes"));
}

fn dataset_binding() -> ComponentDatasetTemplate {
    ComponentDatasetTemplate::BarChart(ComponentDatasetBarChartTemplate {
        key_column: "product_id".to_owned(),
        value_column: "price".to_owned(),
        unit: Some("CNY".to_owned()),
        max_rows: 8,
        bar_subobject_id: "bar".to_owned(),
        origin_x: 0.0,
        baseline_y: 100.0,
        bar_width: 12.0,
        bar_gap: 4.0,
        max_height: 80.0,
        bar_color: Color::opaque(80, 120, 200),
        label: Some(ComponentDatasetLabelTemplate {
            subobject_id: "bar_label".to_owned(),
            column: "product_id".to_owned(),
            offset_x: 0.0,
            offset_y: 4.0,
            style: ComponentDatasetTextStyle {
                font_family: "Noto Sans SC".to_owned(),
                font_fallbacks: Vec::new(),
                font_size: 12.0,
                color: Color::opaque(255, 255, 255),
                max_width: Some(80.0),
                line_height: None,
                max_text_bytes: 32,
            },
        }),
    })
}

#[test]
fn manifest_validates_dataset_templates() {
    let base = manifest();
    let base_serialized = serde_json::to_value(&base).expect("serialize base");
    assert!(base_serialized["components"][0]["template"]
        .get("dataset")
        .is_none());

    let mut bound = manifest();
    bound.components[0]
        .stable_subobjects
        .extend(["bar".to_owned(), "bar_label".to_owned()]);
    bound.components[0].template.dataset = Some(dataset_binding());
    bound.validate().expect("dataset template is valid");
    assert_ne!(
        base.content_hash().expect("base hash"),
        bound.content_hash().expect("bound hash")
    );
    let serialized = serde_json::to_value(&bound).expect("serialize bound");
    assert!(serialized["components"][0]["template"]["dataset"].is_object());

    let mut missing_subobject = bound.clone();
    missing_subobject.components[0].stable_subobjects.pop();
    let error = missing_subobject
        .validate()
        .expect_err("dataset subobjects must be declared");
    assert_eq!(reason(&error), Some("template_subobject_mismatch"));

    let mut bad_rows = bound.clone();
    if let Some(ComponentDatasetTemplate::BarChart(chart)) =
        &mut bad_rows.components[0].template.dataset
    {
        chart.max_rows = 0;
    }
    let error = bad_rows
        .validate()
        .expect_err("dataset max_rows must be positive");
    assert_eq!(reason(&error), Some("invalid_dataset_max_rows"));

    let mut bad_geometry = bound.clone();
    if let Some(ComponentDatasetTemplate::BarChart(chart)) =
        &mut bad_geometry.components[0].template.dataset
    {
        chart.bar_gap = -1.0;
    }
    let error = bad_geometry
        .validate()
        .expect_err("bar gap must not be negative");
    assert_eq!(reason(&error), Some("invalid_dataset_template_geometry"));

    let mut duplicate_subobject = bound.clone();
    if let Some(ComponentDatasetTemplate::BarChart(chart)) =
        &mut duplicate_subobject.components[0].template.dataset
    {
        if let Some(label) = &mut chart.label {
            label.subobject_id = "bar".to_owned();
        }
    }
    let error = duplicate_subobject
        .validate()
        .expect_err("bar and label subobjects must differ");
    assert_eq!(reason(&error), Some("duplicate_dataset_template_subobject"));

    let mut bad_column = bound.clone();
    if let Some(ComponentDatasetTemplate::BarChart(chart)) =
        &mut bad_column.components[0].template.dataset
    {
        chart.key_column = " ".to_owned();
    }
    let error = bad_column
        .validate()
        .expect_err("dataset column references must be bounded");
    assert_eq!(reason(&error), Some("invalid_dataset_column_reference"));

    let mut dataset_animation = bound;
    dataset_animation.components[0].template.animations[0].target_subobject = "bar".to_owned();
    let error = dataset_animation
        .validate()
        .expect_err("dataset rows are not animatable template layers");
    assert_eq!(reason(&error), Some("dataset_animation_unsupported"));
}

#[test]
fn manifest_validates_editability_levels() {
    let mut missing = manifest();
    missing.components[0].editability = None;
    let error = missing
        .validate()
        .expect_err("current schema requires editability");
    assert_eq!(reason(&error), Some("missing_component_editability"));

    let mut missing_e2 = manifest();
    if let Some(editability) = &mut missing_e2.components[0].editability {
        editability.levels = BTreeSet::from([EditabilityLevel::E1]);
    }
    let error = missing_e2
        .validate()
        .expect_err("component editability requires E2");
    assert_eq!(reason(&error), Some("editability_missing_e2"));

    let mut e3 = manifest();
    if let Some(editability) = &mut e3.components[0].editability {
        editability.levels.insert(EditabilityLevel::E3);
    }
    let error = e3.validate().expect_err("component packs cannot claim E3");
    assert_eq!(reason(&error), Some("editability_level_unsupported"));

    let mut level_mismatch = manifest();
    if let Some(editability) = &mut level_mismatch.components[0].editability {
        editability.levels.remove(&EditabilityLevel::E1);
    }
    let error = level_mismatch
        .validate()
        .expect_err("E1 operations require the E1 level");
    assert_eq!(reason(&error), Some("editability_level_mismatch"));

    let mut unsupported = manifest();
    if let Some(editability) = &mut unsupported.components[0].editability {
        editability
            .operations
            .insert(ComponentEditOperation::OverrideAsset);
    }
    let error = unsupported
        .validate()
        .expect_err("edit operation must be supported by the template");
    assert_eq!(reason(&error), Some("editability_operation_unsupported"));

    let mut unsupported_slot = manifest();
    unsupported_slot.components[0].slots.clear();
    for layer in &mut unsupported_slot.components[0].template.layers {
        if let ComponentLayerContent::Text(text) = &mut layer.content {
            if matches!(text.text, TemplateText::Slot { .. }) {
                text.text = TemplateText::Literal {
                    value: "Literal".to_owned(),
                };
            }
        }
    }
    let error = unsupported_slot
        .validate()
        .expect_err("set-slot edit operation requires slots");
    assert_eq!(reason(&error), Some("editability_operation_unsupported"));
}

#[test]
fn manifest_validates_schema_permitted_manual_overrides() {
    let manifest = manifest();
    let mut instance = build_component_instance(
        &manifest,
        SceneId::new("scene-1").expect("scene"),
        ComponentInstanceId::new("component-1").expect("instance"),
        "card",
        valid_values(),
        None,
    )
    .expect("valid component instance");
    instance.manual_override.insert(
        "title".to_owned(),
        ComponentManualOverride {
            transform: Some(Transform {
                x: 10.0,
                y: 20.0,
                scale_x: 1.0,
                scale_y: 1.0,
                rotation_deg: 0.0,
            }),
            text: Some("Manual".to_owned()),
            color: Some(Color::opaque(10, 20, 30)),
            ..Default::default()
        },
    );
    instance.manual_override.insert(
        "background".to_owned(),
        ComponentManualOverride {
            opacity: Some(0.5),
            width: Some(300.0),
            corner_radius: Some(12.0),
            ..Default::default()
        },
    );
    manifest
        .validate_instance(&instance)
        .expect("schema-permitted overrides");
    assert!(instance.manual_override["title"]
        .properties()
        .contains(&ComponentOverrideProperty::Text));

    let mut unsupported_property = instance.clone();
    unsupported_property.manual_override.insert(
        "background".to_owned(),
        ComponentManualOverride {
            text: Some("Not a text layer".to_owned()),
            ..Default::default()
        },
    );
    let error = manifest
        .validate_instance(&unsupported_property)
        .expect_err("text override on a rect must fail");
    assert_eq!(
        reason(&error),
        Some("component_override_property_unsupported")
    );

    let mut animated = instance.clone();
    animated
        .manual_override
        .get_mut("title")
        .expect("title override")
        .opacity = Some(0.25);
    let error = manifest
        .validate_instance(&animated)
        .expect_err("animated opacity cannot be overridden");
    assert_eq!(reason(&error), Some("component_override_animated_property"));

    let mut undeclared = manifest.clone();
    if let Some(editability) = &mut undeclared.components[0].editability {
        editability
            .operations
            .remove(&ComponentEditOperation::OverrideText);
    }
    let mut undeclared_instance = build_component_instance(
        &undeclared,
        SceneId::new("scene-1").expect("scene"),
        ComponentInstanceId::new("component-1").expect("instance"),
        "card",
        valid_values(),
        None,
    )
    .expect("instance for undeclared editability");
    undeclared_instance.manual_override.insert(
        "title".to_owned(),
        ComponentManualOverride {
            text: Some("Manual".to_owned()),
            ..Default::default()
        },
    );
    let error = undeclared
        .validate_instance(&undeclared_instance)
        .expect_err("undeclared override operation must fail");
    assert_eq!(reason(&error), Some("component_override_not_declared"));

    let mut dataset_manifest = manifest.clone();
    dataset_manifest.components[0]
        .stable_subobjects
        .extend(["bar".to_owned(), "bar_label".to_owned()]);
    dataset_manifest.components[0].template.dataset = Some(dataset_binding());
    let mut dataset_instance = build_component_instance(
        &dataset_manifest,
        SceneId::new("scene-1").expect("scene"),
        ComponentInstanceId::new("component-1").expect("instance"),
        "card",
        valid_values(),
        None,
    )
    .expect("dataset component instance");
    dataset_instance.manual_override.insert(
        "bar".to_owned(),
        ComponentManualOverride {
            opacity: Some(0.5),
            ..Default::default()
        },
    );
    let error = dataset_manifest
        .validate_instance(&dataset_instance)
        .expect_err("dataset rows are not static override targets");
    assert_eq!(
        reason(&error),
        Some("component_override_target_not_static_layer")
    );
}

#[test]
fn manifest_validates_styles_and_animation_intents() {
    let manifest = style_and_intent_manifest();
    manifest
        .validate()
        .expect("style definitions and animation intents validate");

    let mut unsupported_style = manifest.clone();
    unsupported_style.components[0].styles.clear();
    let error = unsupported_style
        .validate()
        .expect_err("style edit operation requires declared styles");
    assert_eq!(reason(&error), Some("editability_operation_unsupported"));

    let mut unsupported_intent = manifest.clone();
    unsupported_intent.components[0].animation_intents.clear();
    let error = unsupported_intent
        .validate()
        .expect_err("animation intent operation requires declared intents");
    assert_eq!(reason(&error), Some("editability_operation_unsupported"));

    let mut duplicate_style = manifest.clone();
    let duplicate = duplicate_style.components[0].styles[0].clone();
    duplicate_style.components[0].styles.push(duplicate);
    let error = duplicate_style
        .validate()
        .expect_err("style ids must be unique");
    assert_eq!(reason(&error), Some("duplicate_component_style"));

    let mut empty_style = manifest.clone();
    empty_style.components[0].styles[0].overrides.clear();
    let error = empty_style
        .validate()
        .expect_err("styles need at least one override");
    assert_eq!(reason(&error), Some("empty_component_style"));

    let mut unknown_style_target = manifest.clone();
    unknown_style_target.components[0].styles[0]
        .overrides
        .insert(
            "missing".to_owned(),
            ComponentStyleOverride {
                color: Some(Color::opaque(7, 8, 9)),
                opacity: None,
            },
        );
    let error = unknown_style_target
        .validate()
        .expect_err("styles target only static template subobjects");
    assert_eq!(
        reason(&error),
        Some("component_style_target_not_static_layer")
    );

    let mut empty_style_override = manifest.clone();
    empty_style_override.components[0].styles[0]
        .overrides
        .insert("background".to_owned(), ComponentStyleOverride::default());
    let error = empty_style_override
        .validate()
        .expect_err("style overrides need at least one property");
    assert_eq!(reason(&error), Some("empty_component_style"));

    let mut bad_style_opacity = manifest.clone();
    bad_style_opacity.components[0].styles[0].overrides.insert(
        "title".to_owned(),
        ComponentStyleOverride {
            color: None,
            opacity: Some(2.0),
        },
    );
    let error = bad_style_opacity
        .validate()
        .expect_err("style opacity must be in range");
    assert_eq!(reason(&error), Some("invalid_component_style_opacity"));

    let mut duplicate_intent = manifest.clone();
    let duplicate_intent_definition = duplicate_intent.components[0].animation_intents[0].clone();
    duplicate_intent.components[0]
        .animation_intents
        .push(duplicate_intent_definition);
    let error = duplicate_intent
        .validate()
        .expect_err("animation intent ids must be unique");
    assert_eq!(reason(&error), Some("duplicate_animation_intent"));

    let mut unknown_intent_target = manifest;
    unknown_intent_target.components[0].animation_intents[0].animations[0].target_subobject =
        "missing".to_owned();
    let error = unknown_intent_target
        .validate()
        .expect_err("animation intents target static template subobjects");
    assert_eq!(reason(&error), Some("unknown_animation_target"));
}

#[test]
fn manifest_validates_instance_style_and_animation_selection() {
    let manifest = style_and_intent_manifest();
    let build = |manifest: &ComponentPackManifest| {
        build_component_instance(
            manifest,
            SceneId::new("scene-1").expect("scene"),
            ComponentInstanceId::new("component-1").expect("instance"),
            "card",
            valid_values(),
            None,
        )
        .expect("component instance")
    };
    let mut styled = build(&manifest);
    styled.style_override = Some("dark".to_owned());
    styled.animation_intent = Some("slide".to_owned());
    manifest
        .validate_instance(&styled)
        .expect("selected style and animation intent are valid");

    let mut unknown_style = build(&manifest);
    unknown_style.style_override = Some("missing".to_owned());
    let error = manifest
        .validate_instance(&unknown_style)
        .expect_err("unknown style selection must fail");
    assert_eq!(reason(&error), Some("component_style_override_unknown"));

    let mut unknown_intent = build(&manifest);
    unknown_intent.animation_intent = Some("missing".to_owned());
    let error = manifest
        .validate_instance(&unknown_intent)
        .expect_err("unknown animation intent selection must fail");
    assert_eq!(reason(&error), Some("component_animation_intent_unknown"));

    let mut animated_style = manifest.clone();
    animated_style.components[0]
        .styles
        .push(ComponentStyleDefinition {
            style_id: "faded".to_owned(),
            overrides: BTreeMap::from([(
                "title".to_owned(),
                ComponentStyleOverride {
                    color: None,
                    opacity: Some(0.5),
                },
            )]),
        });
    animated_style
        .validate()
        .expect("style definition itself is structurally valid");
    let mut faded = build(&animated_style);
    faded.style_override = Some("faded".to_owned());
    let error = animated_style
        .validate_instance(&faded)
        .expect_err("style opacity cannot override an animated property");
    assert_eq!(reason(&error), Some("component_style_animated_property"));

    let mut selected_intent = build(&manifest);
    selected_intent.animation_intent = Some("slide".to_owned());
    selected_intent.manual_override.insert(
        "background".to_owned(),
        ComponentManualOverride {
            transform: Some(Transform {
                x: 3.0,
                y: 4.0,
                scale_x: 1.0,
                scale_y: 1.0,
                rotation_deg: 0.0,
            }),
            ..Default::default()
        },
    );
    let error = manifest
        .validate_instance(&selected_intent)
        .expect_err("manual transform conflicts with selected intent animation");
    assert_eq!(reason(&error), Some("component_override_animated_property"));

    let mut default_animations = selected_intent;
    default_animations.animation_intent = None;
    manifest
        .validate_instance(&default_animations)
        .expect("default animations do not animate the overridden transform");
}

#[test]
fn manifest_validates_illustration_marker() {
    let base = manifest();
    let illustrative = illustrative_manifest();
    illustrative
        .validate()
        .expect("isometric 2.5D illustration marker validates");
    assert!(illustrative.components[0]
        .required_features
        .contains(FEATURE_2_5D));

    let mut missing_feature = illustrative.clone();
    missing_feature.components[0]
        .required_features
        .remove(FEATURE_2_5D);
    let error = missing_feature
        .validate()
        .expect_err("illustration marker requires the 2.5D feature");
    assert_eq!(reason(&error), Some("illustration_feature_required"));

    let mut missing_marker = base;
    missing_marker
        .allowed_features
        .insert(FEATURE_2_5D.to_owned());
    missing_marker.components[0]
        .required_features
        .insert(FEATURE_2_5D.to_owned());
    let error = missing_marker
        .validate()
        .expect_err("2.5D feature requires the illustration marker");
    assert_eq!(reason(&error), Some("illustration_marker_required"));

    let mut feature_not_allowed = illustrative;
    feature_not_allowed.allowed_features.remove(FEATURE_2_5D);
    let error = feature_not_allowed
        .validate()
        .expect_err("2.5D feature must be allowed by the pack");
    assert_eq!(reason(&error), Some("feature_not_allowed"));
    assert_eq!(
        IllustrationKind::Isometric2p5d.label(),
        "2.5D isometric illustration"
    );
    assert!(IllustrationKind::Isometric2p5d
        .notice()
        .contains("not real 3D"));
    assert!(!IllustrationKind::Isometric2p5d.is_real_3d());
}

#[test]
fn manifest_validates_isometric_stack_templates() {
    let stack = iso_stack_manifest();
    stack
        .validate()
        .expect("isometric stack template validates");
    assert_eq!(
        stack.components[0].illustration,
        Some(IllustrationKind::Isometric2p5d)
    );

    let mut missing_illustration = iso_stack_manifest();
    missing_illustration.components[0].illustration = None;
    let error = missing_illustration
        .validate()
        .expect_err("isometric stack requires the 2.5D illustration marker");
    assert_eq!(
        reason(&error),
        Some("isometric_stack_illustration_required")
    );

    for (label, content) in [
        (
            "zero plates",
            ComponentIsoStackTemplate {
                plate_count: TemplateNumber::Literal { value: 0.0 },
                plate_width: TemplateNumber::Literal { value: 100.0 },
                plate_height: TemplateNumber::Literal { value: 40.0 },
                plate_gap: TemplateNumber::Literal { value: 6.0 },
                color: Color::opaque(10, 20, 30),
            },
        ),
        (
            "too many plates",
            ComponentIsoStackTemplate {
                plate_count: TemplateNumber::Literal { value: 9.0 },
                plate_width: TemplateNumber::Literal { value: 100.0 },
                plate_height: TemplateNumber::Literal { value: 40.0 },
                plate_gap: TemplateNumber::Literal { value: 6.0 },
                color: Color::opaque(10, 20, 30),
            },
        ),
        (
            "fractional plates",
            ComponentIsoStackTemplate {
                plate_count: TemplateNumber::Literal { value: 1.5 },
                plate_width: TemplateNumber::Literal { value: 100.0 },
                plate_height: TemplateNumber::Literal { value: 40.0 },
                plate_gap: TemplateNumber::Literal { value: 6.0 },
                color: Color::opaque(10, 20, 30),
            },
        ),
        (
            "zero width",
            ComponentIsoStackTemplate {
                plate_count: TemplateNumber::Literal { value: 2.0 },
                plate_width: TemplateNumber::Literal { value: 0.0 },
                plate_height: TemplateNumber::Literal { value: 40.0 },
                plate_gap: TemplateNumber::Literal { value: 6.0 },
                color: Color::opaque(10, 20, 30),
            },
        ),
        (
            "negative height",
            ComponentIsoStackTemplate {
                plate_count: TemplateNumber::Literal { value: 2.0 },
                plate_width: TemplateNumber::Literal { value: 100.0 },
                plate_height: TemplateNumber::Literal { value: -40.0 },
                plate_gap: TemplateNumber::Literal { value: 6.0 },
                color: Color::opaque(10, 20, 30),
            },
        ),
        (
            "negative gap",
            ComponentIsoStackTemplate {
                plate_count: TemplateNumber::Literal { value: 2.0 },
                plate_width: TemplateNumber::Literal { value: 100.0 },
                plate_height: TemplateNumber::Literal { value: 40.0 },
                plate_gap: TemplateNumber::Literal { value: -1.0 },
                color: Color::opaque(10, 20, 30),
            },
        ),
    ] {
        let mut invalid = iso_stack_manifest();
        invalid.components[0].template.layers[0].content = ComponentLayerContent::IsoStack(content);
        let error = invalid
            .validate()
            .expect_err(&format!("{label} must be rejected"));
        assert_eq!(
            reason(&error),
            Some("invalid_isometric_stack_template"),
            "{label}"
        );
    }

    let mut parented_stack = iso_stack_manifest();
    parented_stack.components[0].template.layers[0].parent = Some("title".to_owned());
    let error = parented_stack
        .validate()
        .expect_err("isometric stack cannot declare a parent");
    assert_eq!(reason(&error), Some("isometric_stack_parent_unsupported"));

    let mut child_of_stack = iso_stack_manifest();
    child_of_stack.components[0].template.layers[1].parent = Some("background".to_owned());
    let error = child_of_stack
        .validate()
        .expect_err("no layer can be parented to an isometric stack");
    assert_eq!(reason(&error), Some("isometric_stack_child_unsupported"));

    let mut animated_stack = iso_stack_manifest();
    animated_stack.components[0].template.animations[0].target_subobject = "background".to_owned();
    let error = animated_stack
        .validate()
        .expect_err("isometric stack cannot be targeted as one animated layer");
    assert_eq!(
        reason(&error),
        Some("isometric_stack_animation_unsupported")
    );

    let mut intent_animated_stack = iso_stack_manifest();
    intent_animated_stack.components[0].animation_intents.push(
        ComponentAnimationIntentDefinition {
            intent_id: "stack".to_owned(),
            animations: vec![ComponentAnimationTemplate {
                target_subobject: "background".to_owned(),
                property: AnimationProperty::Opacity,
                keyframes: vec![ComponentKeyframe {
                    time: RationalTime::new(0, 1, 1).expect("time"),
                    value: TemplateNumber::Literal { value: 1.0 },
                }],
            }],
        },
    );
    if let Some(editability) = &mut intent_animated_stack.components[0].editability {
        editability
            .operations
            .insert(ComponentEditOperation::SetAnimationIntent);
    }
    let error = intent_animated_stack
        .validate()
        .expect_err("animation intents cannot target isometric stack layers");
    assert_eq!(
        reason(&error),
        Some("isometric_stack_animation_unsupported")
    );
}

#[test]
fn manifest_validates_isometric_stack_overrides_and_slot_bindings() {
    let manifest = iso_stack_manifest();
    let mut instance = build_component_instance(
        &manifest,
        SceneId::new("scene-1").expect("scene"),
        ComponentInstanceId::new("component-1").expect("instance"),
        "card",
        valid_values(),
        None,
    )
    .expect("valid component instance");
    instance.manual_override.insert(
        "background".to_owned(),
        ComponentManualOverride {
            transform: Some(Transform {
                x: 5.0,
                y: 6.0,
                scale_x: 1.0,
                scale_y: 1.0,
                rotation_deg: 10.0,
            }),
            opacity: Some(0.5),
            color: Some(Color::opaque(1, 2, 3)),
            width: Some(120.0),
            height: Some(48.0),
            ..Default::default()
        },
    );
    manifest
        .validate_instance(&instance)
        .expect("isometric stack supports transform, opacity, color, width and height");

    for (label, property, value, expected_reason) in [
        (
            "text",
            ComponentOverrideProperty::Text,
            autov_contracts::component::ComponentOverrideValue::Text {
                text: "nope".to_owned(),
            },
            "component_override_property_unsupported",
        ),
        (
            "asset",
            ComponentOverrideProperty::Asset,
            autov_contracts::component::ComponentOverrideValue::Asset {
                asset: AssetRef {
                    asset_id: AssetId::new("asset-1").expect("asset"),
                    content_hash: ContentHash::from_bytes(b"asset"),
                },
            },
            "component_override_not_declared",
        ),
        (
            "corner radius",
            ComponentOverrideProperty::CornerRadius,
            autov_contracts::component::ComponentOverrideValue::CornerRadius { corner_radius: 4.0 },
            "component_override_not_declared",
        ),
    ] {
        let mut unsupported = component_for_override(&manifest);
        unsupported
            .manual_override
            .insert("background".to_owned(), ComponentManualOverride::default());
        unsupported
            .manual_override
            .get_mut("background")
            .expect("override")
            .set(property, value)
            .expect("value matches property");
        let error = manifest
            .validate_instance(&unsupported)
            .expect_err(&format!("isometric stack must reject {label} overrides"));
        assert_eq!(reason(&error), Some(expected_reason));
    }
}

fn component_for_override(
    manifest: &ComponentPackManifest,
) -> autov_contracts::component::ComponentInstance {
    build_component_instance(
        manifest,
        SceneId::new("scene-1").expect("scene"),
        ComponentInstanceId::new("component-1").expect("instance"),
        "card",
        valid_values(),
        None,
    )
    .expect("valid component instance")
}

#[test]
fn component_slot_resolution_fills_defaults_and_reports_missing_required_slots() {
    let manifest = manifest();
    let resolved = manifest
        .resolve_component_slot_values("card", &BTreeMap::new())
        .expect("resolve defaults");
    assert_eq!(
        resolved.slot_values.get("title"),
        Some(&ComponentSlotValue::Text {
            text: "Untitled".to_owned(),
        })
    );
    assert_eq!(resolved.defaulted_slots, vec!["title", "active"]);
    assert_eq!(
        resolved.slot_values.get("active"),
        Some(&ComponentSlotValue::Boolean { value: true })
    );
    assert_eq!(resolved.missing_required_slots, vec!["headline"]);
    assert!(!resolved.slot_values.contains_key("headline"));

    let supplied = BTreeMap::from([
        (
            "headline".to_owned(),
            ComponentSlotValue::Text {
                text: "Course introduction".to_owned(),
            },
        ),
        (
            "title".to_owned(),
            ComponentSlotValue::Text {
                text: "Override title".to_owned(),
            },
        ),
        (
            "count".to_owned(),
            ComponentSlotValue::Number { value: 3.0 },
        ),
    ]);
    let resolved = manifest
        .resolve_component_slot_values("card", &supplied)
        .expect("resolve supplied values");
    assert_eq!(resolved.defaulted_slots, vec!["active"]);
    assert!(resolved.missing_required_slots.is_empty());
    for (name, value) in &supplied {
        assert_eq!(resolved.slot_values.get(name), Some(value));
    }
    assert_eq!(
        resolved.slot_values.get("active"),
        Some(&ComponentSlotValue::Boolean { value: true })
    );

    let out_of_range = BTreeMap::from([(
        "count".to_owned(),
        ComponentSlotValue::Number { value: 11.0 },
    )]);
    assert!(manifest
        .resolve_component_slot_values("card", &out_of_range)
        .is_err());
    let unknown = BTreeMap::from([(
        "missing".to_owned(),
        ComponentSlotValue::Boolean { value: true },
    )]);
    assert!(manifest
        .resolve_component_slot_values("card", &unknown)
        .is_err());
    assert!(manifest
        .resolve_component_slot_values("missing-component", &BTreeMap::new())
        .is_err());
}

#[test]
fn component_pack_rejects_embedded_script_macro_fields_and_bad_inputs() {
    let valid = manifest();
    let valid_bytes = serde_json::to_vec(&valid).expect("serialize valid manifest");
    ComponentPackManifest::from_json_bytes(&valid_bytes).expect("valid manifest must parse");

    let mut top_level_script = serde_json::to_value(&valid).expect("manifest value");
    top_level_script
        .as_object_mut()
        .expect("manifest object")
        .insert(
            "script".to_owned(),
            serde_json::json!("process.mainModule.require('child_process').execSync('whoami')"),
        );
    let err = ComponentPackManifest::from_json_bytes(
        &serde_json::to_vec(&top_level_script).expect("serialize tampered manifest"),
    )
    .expect_err("top-level script field must be rejected");
    assert_eq!(err.code, ErrorCode::ValidationFailed);

    let mut component_macro = serde_json::to_value(&valid).expect("manifest value");
    component_macro["components"][0]
        .as_object_mut()
        .expect("component object")
        .insert("macros".to_owned(), serde_json::json!(["exec:calc"]));
    let err = ComponentPackManifest::from_json_bytes(
        &serde_json::to_vec(&component_macro).expect("serialize tampered manifest"),
    )
    .expect_err("component macro field must be rejected");
    assert_eq!(err.code, ErrorCode::ValidationFailed);

    let mut path_like_pack_id = serde_json::to_value(&valid).expect("manifest value");
    path_like_pack_id["pack_id"] = serde_json::json!("../escape");
    let err = ComponentPackManifest::from_json_bytes(
        &serde_json::to_vec(&path_like_pack_id).expect("serialize tampered manifest"),
    )
    .expect_err("path-like pack id must be rejected");
    assert_eq!(err.code, ErrorCode::ValidationFailed);

    let oversized =
        vec![b' '; usize::try_from(MAX_COMPONENT_PACK_MANIFEST_BYTES).expect("limit") + 1];
    let err = ComponentPackManifest::from_json_bytes(&oversized)
        .expect_err("oversized manifest must be rejected");
    assert_eq!(err.code, ErrorCode::InvalidInput);
}

#[test]
fn manifest_mutations_of_every_field_never_bypass_validation() {
    #[derive(Clone)]
    enum Segment {
        Key(String),
        Index(usize),
    }
    fn collect(
        value: &serde_json::Value,
        prefix: &mut Vec<Segment>,
        paths: &mut Vec<Vec<Segment>>,
    ) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, child) in map {
                    prefix.push(Segment::Key(key.clone()));
                    collect(child, prefix, paths);
                    prefix.pop();
                }
            }
            serde_json::Value::Array(items) => {
                for (index, child) in items.iter().enumerate() {
                    prefix.push(Segment::Index(index));
                    collect(child, prefix, paths);
                    prefix.pop();
                }
            }
            _ => paths.push(prefix.clone()),
        }
    }
    fn apply_path(value: &mut serde_json::Value, path: &[Segment], replacement: serde_json::Value) {
        let Some((first, rest)) = path.split_first() else {
            *value = replacement;
            return;
        };
        match (first, value) {
            (Segment::Key(key), serde_json::Value::Object(map)) => {
                if let Some(child) = map.get_mut(key) {
                    apply_path(child, rest, replacement);
                }
            }
            (Segment::Index(index), serde_json::Value::Array(items)) => {
                if let Some(child) = items.get_mut(*index) {
                    apply_path(child, rest, replacement);
                }
            }
            _ => {}
        }
    }
    let baseline = serde_json::to_value(manifest()).expect("serialize valid manifest");
    let mut paths = Vec::new();
    collect(&baseline, &mut Vec::new(), &mut paths);
    assert!(!paths.is_empty(), "manifest must contain mutable leaves");
    let mut cases = 0_u32;
    for path in &paths {
        for replacement in [
            serde_json::Value::Null,
            serde_json::json!("mutated"),
            serde_json::json!(42),
            serde_json::json!(true),
            serde_json::json!([]),
            serde_json::json!({}),
        ] {
            let mut mutated = baseline.clone();
            apply_path(&mut mutated, path, replacement);
            let bytes = serde_json::to_vec(&mutated).expect("serialize mutated manifest");
            match ComponentPackManifest::from_json_bytes(&bytes) {
                Ok(manifest) => {
                    manifest
                        .validate()
                        .expect("accepted manifest must remain valid");
                }
                Err(error) => {
                    assert!(!error.message.trim().is_empty());
                }
            }
            cases += 1;
        }
    }
    assert!(cases >= 6 * paths.len() as u32);
}

fn extended_manifest_mutations(original: &[u8], rounds: usize) -> Vec<Vec<u8>> {
    let mut inputs = vec![
        Vec::new(),
        original[..(original.len() / 4).max(1)].to_vec(),
        original[..(original.len() / 16).max(1)].to_vec(),
    ];
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64 ^ original.len() as u64;
    for _ in 0..rounds {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let mut mutated = original.to_vec();
        match (seed >> 60) & 3 {
            0 => {
                if !mutated.is_empty() {
                    let length = (seed >> 8) as usize % mutated.len();
                    mutated.truncate(length);
                }
            }
            1 => {
                if !mutated.is_empty() {
                    let flips = 1 + ((seed >> 16) as usize % 4);
                    for index in 0..flips {
                        let position = ((seed >> (24 + index * 8)) as usize) % mutated.len();
                        let mask = ((seed >> (32 + index * 4)) as u8).max(1);
                        mutated[position] ^= mask;
                    }
                }
            }
            2 => {
                let position = if mutated.is_empty() {
                    0
                } else {
                    (seed as usize) % mutated.len()
                };
                let count = 1 + ((seed >> 24) as usize % 8);
                let value = ((seed >> 32) & 0xff) as u8;
                mutated.splice(position..position, std::iter::repeat(value).take(count));
            }
            _ => {
                if mutated.len() > 1 {
                    let start = (seed as usize) % mutated.len();
                    let length = 1 + ((seed >> 24) as usize % (mutated.len() - start));
                    mutated.drain(start..(start + length).min(mutated.len()));
                } else {
                    mutated.clear();
                }
            }
        }
        inputs.push(mutated);
    }
    inputs
}

#[test]
fn manifest_random_byte_mutations_never_bypass_validation() {
    let original = serde_json::to_vec(&manifest()).expect("serialize valid manifest");
    for bytes in extended_manifest_mutations(&original, 256) {
        match ComponentPackManifest::from_json_bytes(&bytes) {
            Ok(manifest) => {
                manifest
                    .validate()
                    .expect("accepted mutated manifest must remain valid");
            }
            Err(error) => {
                assert!(!error.message.trim().is_empty());
            }
        }
    }
}

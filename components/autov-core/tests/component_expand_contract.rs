use autov_contracts::component::{ComponentManualOverride, ComponentSlotValue};
use autov_contracts::component_pack::{
    build_component_instance, ComponentAnimationIntentDefinition, ComponentDefinition,
    ComponentPackLicense, ComponentPackManifest, ComponentSlotDefinition, ComponentSlotKind,
    ComponentStyleDefinition, ComponentStyleOverride, COMPONENT_PACK_SCHEMA_VERSION,
};
use autov_contracts::component_template::{
    ComponentAnimationTemplate, ComponentDatasetBarChartTemplate, ComponentDatasetLabelTemplate,
    ComponentDatasetTemplate, ComponentDatasetTextListTemplate, ComponentDatasetTextStyle,
    ComponentImageTemplate, ComponentIsoStackTemplate, ComponentKeyframe, ComponentLayerContent,
    ComponentLayerTemplate, ComponentRectTemplate, ComponentTemplate, ComponentTextTemplate,
    ComponentTransformTemplate, TemplateAsset, TemplateNumber, TemplateText,
};
use autov_contracts::composition::{
    AnimationProperty, Canvas, Color, Composition, DurationSpec, Layer, LayerContent,
    PlacementMode, RectLayer, Scene, Transform,
};
use autov_contracts::content::{
    AssetRef, ContentHash, DatasetColumnSpec, DatasetReport, DatasetSnapshot, DatasetValueKind,
    DATASET_SNAPSHOT_SCHEMA_VERSION,
};
use autov_contracts::editability::{
    ComponentEditOperation, ComponentEditability, EditabilityLevel,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{AssetId, ComponentInstanceId, LayerId, PackId, SceneId};
use autov_contracts::illustration::{IllustrationKind, FEATURE_2_5D};
use autov_contracts::time::RationalTime;
use autov_core::component_expand::{expand_composition, ExpandedComposition};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

fn asset(asset_id: &str, bytes: &[u8]) -> AssetRef {
    AssetRef {
        asset_id: AssetId::new(asset_id).expect("asset id"),
        content_hash: ContentHash::from_bytes(bytes),
    }
}

fn text_slot(name: &str, default: Option<&str>) -> ComponentSlotDefinition {
    ComponentSlotDefinition {
        name: name.to_owned(),
        kind: ComponentSlotKind::Text,
        required: true,
        max_text_bytes: Some(32),
        minimum: None,
        maximum: None,
        unit: None,
        default: default.map(|text| ComponentSlotValue::Text {
            text: text.to_owned(),
        }),
    }
}

fn number_slot(
    name: &str,
    minimum: f64,
    maximum: f64,
    default: Option<f64>,
) -> ComponentSlotDefinition {
    ComponentSlotDefinition {
        name: name.to_owned(),
        kind: ComponentSlotKind::Number,
        required: false,
        max_text_bytes: None,
        minimum: Some(minimum),
        maximum: Some(maximum),
        unit: None,
        default: default.map(|value| ComponentSlotValue::Number { value }),
    }
}

fn asset_slot(name: &str, default: AssetRef) -> ComponentSlotDefinition {
    ComponentSlotDefinition {
        name: name.to_owned(),
        kind: ComponentSlotKind::Asset,
        required: false,
        max_text_bytes: None,
        minimum: None,
        maximum: None,
        unit: None,
        default: Some(ComponentSlotValue::Asset { asset: default }),
    }
}

fn text_layer(
    subobject_id: &str,
    title_slot: &str,
    font_size: f64,
    color: Color,
) -> ComponentLayerTemplate {
    ComponentLayerTemplate {
        subobject_id: subobject_id.to_owned(),
        parent: None,
        transform: ComponentTransformTemplate::default(),
        opacity: TemplateNumber::Literal { value: 1.0 },
        content: ComponentLayerContent::Text(ComponentTextTemplate {
            text: TemplateText::Slot {
                name: title_slot.to_owned(),
            },
            font_family: "Noto Sans SC".to_owned(),
            font_fallbacks: Vec::new(),
            font_size: TemplateNumber::Literal { value: font_size },
            color,
            max_width: Some(280.0),
            line_height: None,
        }),
    }
}

fn manifest() -> ComponentPackManifest {
    let mut title = text_layer("title", "title", 24.0, Color::opaque(255, 255, 255));
    title.transform.x = TemplateNumber::Slot {
        name: "count".to_owned(),
    };
    title.opacity = TemplateNumber::Slot {
        name: "level".to_owned(),
    };
    let badge = ComponentLayerTemplate {
        subobject_id: "badge".to_owned(),
        parent: Some("background".to_owned()),
        transform: ComponentTransformTemplate::default(),
        opacity: TemplateNumber::Literal { value: 1.0 },
        content: ComponentLayerContent::Image(ComponentImageTemplate {
            asset: TemplateAsset::Slot {
                name: "image".to_owned(),
            },
            width: TemplateNumber::Literal { value: 32.0 },
            height: TemplateNumber::Literal { value: 32.0 },
        }),
    };
    ComponentPackManifest {
        schema_version: COMPONENT_PACK_SCHEMA_VERSION,
        pack_id: PackId::new("pack-expand").expect("pack id"),
        version: "1.0.0".to_owned(),
        license: ComponentPackLicense {
            identifier: "Apache-2.0".to_owned(),
            notice: None,
        },
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![ComponentDefinition {
            component_id: "card".to_owned(),
            stable_subobjects: vec![
                "background".to_owned(),
                "title".to_owned(),
                "badge".to_owned(),
            ],
            semantics: Vec::new(),
            slots: vec![
                text_slot("title", Some("Untitled")),
                number_slot("count", 0.0, 10.0, Some(2.0)),
                asset_slot("image", asset("image-default", b"image-default")),
                number_slot("level", 0.0, 1.0, Some(0.5)),
            ],
            template: ComponentTemplate {
                layers: vec![
                    ComponentLayerTemplate {
                        subobject_id: "background".to_owned(),
                        parent: None,
                        transform: ComponentTransformTemplate::default(),
                        opacity: TemplateNumber::Literal { value: 1.0 },
                        content: ComponentLayerContent::Rect(ComponentRectTemplate {
                            width: TemplateNumber::Literal { value: 320.0 },
                            height: TemplateNumber::Literal { value: 180.0 },
                            color: Color::opaque(12, 20, 32),
                            corner_radius: 8.0,
                        }),
                    },
                    title,
                    badge,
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
                            value: TemplateNumber::Slot {
                                name: "level".to_owned(),
                            },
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
                    ComponentEditOperation::OverrideAsset,
                ]),
            }),
        }],
    }
}

fn style_intent_manifest() -> ComponentPackManifest {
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
                    opacity: Some(0.6),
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
                    value: TemplateNumber::Literal { value: 25.0 },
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
    manifest.components[0].template.layers[0].transform = ComponentTransformTemplate::default();
    manifest.components[0].template.layers[0].content =
        ComponentLayerContent::IsoStack(ComponentIsoStackTemplate {
            plate_count: TemplateNumber::Literal { value: 3.0 },
            plate_width: TemplateNumber::Literal { value: 200.0 },
            plate_height: TemplateNumber::Literal { value: 80.0 },
            plate_gap: TemplateNumber::Literal { value: 10.0 },
            color: Color::opaque(40, 80, 160),
        });
    if let Some(badge) = manifest.components[0]
        .template
        .layers
        .iter_mut()
        .find(|layer| layer.subobject_id == "badge")
    {
        badge.parent = None;
    }
    if let Some(editability) = &mut manifest.components[0].editability {
        editability
            .operations
            .remove(&ComponentEditOperation::OverrideCornerRadius);
    }
    manifest
}

fn composition_with(
    manifest: &ComponentPackManifest,
    values: BTreeMap<String, ComponentSlotValue>,
    data_ref: Option<AssetRef>,
) -> Composition {
    let scene_id = SceneId::new("scene-1").expect("scene");
    let mut composition =
        Composition::empty(Canvas::new(640, 360, Color::opaque(0, 0, 0)).expect("canvas"))
            .expect("composition");
    composition.scenes.push(Scene {
        id: scene_id.clone(),
        duration: DurationSpec::fixed(RationalTime::new(1, 1, 1).expect("time")).expect("duration"),
        layers: vec![Layer {
            id: LayerId::new("native-rect").expect("layer"),
            parent: None,
            transform: Transform::default(),
            opacity: 1.0,
            content: LayerContent::Rect(RectLayer {
                width: 16.0,
                height: 16.0,
                color: Color::opaque(80, 90, 100),
                corner_radius: 0.0,
            }),

            clip_rect: None,

            overlay_role: None,

            overlay_target: None,
        }],
        animations: Vec::new(),
    });
    composition.primary_scene_track.placement = PlacementMode::Sequential {
        ordered_refs: vec![scene_id.clone()],
        constraints: Vec::new(),
    };
    let instance = build_component_instance(
        manifest,
        scene_id,
        ComponentInstanceId::new("component-1").expect("instance"),
        "card",
        values,
        data_ref,
    )
    .expect("component instance");
    composition.components.push(instance);
    composition.validate().expect("composition with component");
    composition
}

fn explicit_values(asset: &AssetRef) -> BTreeMap<String, ComponentSlotValue> {
    BTreeMap::from([
        (
            "title".to_owned(),
            ComponentSlotValue::Text {
                text: "Hello".to_owned(),
            },
        ),
        (
            "count".to_owned(),
            ComponentSlotValue::Number { value: 3.0 },
        ),
        (
            "level".to_owned(),
            ComponentSlotValue::Number { value: 0.75 },
        ),
        (
            "image".to_owned(),
            ComponentSlotValue::Asset {
                asset: asset.clone(),
            },
        ),
    ])
}

fn dataset_style() -> ComponentDatasetTextStyle {
    ComponentDatasetTextStyle {
        font_family: "Noto Sans SC".to_owned(),
        font_fallbacks: Vec::new(),
        font_size: 14.0,
        color: Color::opaque(255, 255, 255),
        max_width: Some(160.0),
        line_height: None,
        max_text_bytes: 32,
    }
}

fn dataset_manifest(
    template: ComponentDatasetTemplate,
    subobjects: &[&str],
) -> ComponentPackManifest {
    let mut manifest = manifest();
    manifest.components[0]
        .stable_subobjects
        .extend(subobjects.iter().map(|id| (*id).to_owned()));
    manifest.components[0].template.dataset = Some(template);
    manifest
}

fn bar_manifest() -> ComponentPackManifest {
    dataset_manifest(
        ComponentDatasetTemplate::BarChart(ComponentDatasetBarChartTemplate {
            key_column: "product_id".to_owned(),
            value_column: "price".to_owned(),
            unit: Some("ms".to_owned()),
            max_rows: 8,
            bar_subobject_id: "bar".to_owned(),
            origin_x: 10.0,
            baseline_y: 200.0,
            bar_width: 20.0,
            bar_gap: 4.0,
            max_height: 100.0,
            bar_color: Color::opaque(80, 160, 240),
            label: Some(ComponentDatasetLabelTemplate {
                subobject_id: "bar_label".to_owned(),
                column: "label".to_owned(),
                offset_x: 0.0,
                offset_y: 8.0,
                style: dataset_style(),
            }),
        }),
        &["bar", "bar_label"],
    )
}

fn text_list_manifest() -> ComponentPackManifest {
    dataset_manifest(
        ComponentDatasetTemplate::TextList(ComponentDatasetTextListTemplate {
            key_column: "product_id".to_owned(),
            text_column: "label".to_owned(),
            max_rows: 8,
            text_subobject_id: "row".to_owned(),
            origin_x: 5.0,
            origin_y: 6.0,
            row_height: 20.0,
            style: dataset_style(),
        }),
        &["row"],
    )
}

fn dataset_snapshot() -> DatasetSnapshot {
    DatasetSnapshot {
        schema_version: DATASET_SNAPSHOT_SCHEMA_VERSION,
        report: DatasetReport {
            source: "inventory".to_owned(),
            source_hash: ContentHash::from_bytes(b"dataset-source"),
            key: "product_id".to_owned(),
            row_count: 3,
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
                    unit: Some("ms".to_owned()),
                    required: true,
                },
                DatasetColumnSpec {
                    name: "label".to_owned(),
                    kind: DatasetValueKind::String,
                    unit: None,
                    required: true,
                },
            ],
            diagnostics: Vec::new(),
        },
        rows: vec![
            json!({ "product_id": "p1", "price": 10.0, "label": "Alpha" }),
            json!({ "product_id": "p2", "price": 5.0, "label": "Beta" }),
            json!({ "product_id": "p3", "price": 20.0, "label": "Gamma" }),
        ],
    }
}

fn dataset_ref(snapshot: &DatasetSnapshot) -> (ContentHash, AssetRef) {
    let bytes = serde_json::to_vec(snapshot).expect("serialize dataset snapshot");
    let hash = ContentHash::from_bytes(&bytes);
    (
        hash.clone(),
        AssetRef {
            asset_id: AssetId::new("dataset-1").expect("asset id"),
            content_hash: hash,
        },
    )
}

fn expand_bound(
    manifest: &ComponentPackManifest,
    snapshot: &DatasetSnapshot,
) -> CoreResult<ExpandedComposition> {
    let (hash, data_ref) = dataset_ref(snapshot);
    let composition = composition_with(
        manifest,
        explicit_values(&asset("image", b"image")),
        Some(data_ref),
    );
    let datasets = BTreeMap::from([(hash, snapshot.clone())]);
    expand_composition(&composition, std::slice::from_ref(manifest), &datasets)
}

fn reason(error: &CoreError) -> Option<&str> {
    error
        .details
        .as_ref()
        .and_then(|details| details.get("reason"))
        .and_then(|reason| reason.as_str())
}

fn text_layer_id(composition: &Composition, value: &str) -> Option<LayerId> {
    composition.scenes[0].layers.iter().find_map(|layer| {
        matches!(
            &layer.content,
            LayerContent::Text(text) if text.text == value
        )
        .then(|| layer.id.clone())
    })
}

#[test]
fn expansion_resolves_slot_layers_parents_and_animations() {
    let manifest = manifest();
    let image = asset("image-explicit", b"image-explicit");
    let composition = composition_with(&manifest, explicit_values(&image), None);
    let expanded = expand_composition(
        &composition,
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("component expansion");
    assert!(expanded.composition.components.is_empty());
    assert_eq!(composition.components.len(), 1);
    assert_eq!(composition.scenes[0].layers.len(), 1);
    assert_eq!(expanded.composition.scenes[0].layers.len(), 4);
    assert_eq!(
        expanded.composition.scenes[0].layers[0].id,
        LayerId::new("native-rect").expect("native layer")
    );

    let scene = &expanded.composition.scenes[0];
    let title = scene
        .layers
        .iter()
        .find(|layer| matches!(&layer.content, LayerContent::Text(text) if text.text == "Hello"))
        .expect("bound title layer");
    assert_eq!(title.transform.x, 3.0);
    assert_eq!(title.opacity, 0.75);
    let background = scene
        .layers
        .iter()
        .find(|layer| {
            layer.id.as_str().starts_with("component-")
                && matches!(&layer.content, LayerContent::Rect(_))
        })
        .expect("expanded background");
    let badge = scene
        .layers
        .iter()
        .find(|layer| {
            matches!(&layer.content, LayerContent::Image(image_layer) if image_layer.asset == image)
        })
        .expect("bound image layer");
    assert_eq!(badge.parent, Some(background.id.clone()));
    assert_eq!(scene.animations.len(), 1);
    assert_eq!(scene.animations[0].target_id, title.id);
    assert_eq!(scene.animations[0].property, AnimationProperty::Opacity);
    assert_eq!(scene.animations[0].keyframes[1].value, 0.75);
    assert_eq!(
        expanded
            .pack_hashes
            .get("component-pack:pack-expand@1.0.0")
            .cloned(),
        Some(manifest.content_hash().expect("manifest hash"))
    );

    let again = expand_composition(
        &composition,
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("deterministic expansion");
    assert_eq!(again, expanded);
}

#[test]
fn expansion_uses_slot_defaults_when_instance_omits_values() {
    let manifest = manifest();
    let composition = composition_with(&manifest, BTreeMap::new(), None);
    let expanded = expand_composition(
        &composition,
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("defaults expand");
    let scene = &expanded.composition.scenes[0];
    let title = scene
        .layers
        .iter()
        .find(|layer| matches!(&layer.content, LayerContent::Text(text) if text.text == "Untitled"))
        .expect("default title layer");
    assert_eq!(title.transform.x, 2.0);
    assert_eq!(title.opacity, 0.5);
    assert_eq!(scene.animations[0].keyframes[1].value, 0.5);
    let badge = scene
        .layers
        .iter()
        .find(|layer| matches!(layer.content, LayerContent::Image(_)))
        .expect("default image layer");
    match &badge.content {
        LayerContent::Image(image_layer) => {
            assert_eq!(image_layer.asset, asset("image-default", b"image-default"));
        }
        other => panic!("expected image layer, got {other:?}"),
    }
}

#[test]
fn expansion_applies_schema_permitted_manual_subobject_overrides() {
    let manifest = manifest();
    let image = asset("image-explicit", b"image-explicit");
    let mut composition = composition_with(&manifest, explicit_values(&image), None);
    composition.components[0].manual_override.insert(
        "background".to_owned(),
        ComponentManualOverride {
            transform: Some(Transform {
                x: 5.0,
                y: 6.0,
                scale_x: 1.5,
                scale_y: 1.25,
                rotation_deg: 10.0,
            }),
            opacity: Some(0.4),
            color: Some(Color::opaque(200, 10, 20)),
            width: Some(400.0),
            height: Some(200.0),
            corner_radius: Some(16.0),
            ..Default::default()
        },
    );
    composition.components[0].manual_override.insert(
        "title".to_owned(),
        ComponentManualOverride {
            transform: Some(Transform {
                x: 44.0,
                y: 12.0,
                scale_x: 1.0,
                scale_y: 1.0,
                rotation_deg: 0.0,
            }),
            text: Some("Manual title".to_owned()),
            color: Some(Color::opaque(1, 2, 3)),
            ..Default::default()
        },
    );
    let overridden_image = asset("image-overridden", b"image-overridden");
    composition.components[0].manual_override.insert(
        "badge".to_owned(),
        ComponentManualOverride {
            width: Some(64.0),
            height: Some(48.0),
            asset: Some(overridden_image.clone()),
            ..Default::default()
        },
    );
    composition
        .validate()
        .expect("composition with manual overrides is valid");
    let expanded = expand_composition(
        &composition,
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("override expansion");
    let scene = &expanded.composition.scenes[0];
    let background = scene
        .layers
        .iter()
        .find(|layer| {
            matches!(
                &layer.content,
                LayerContent::Rect(rect) if rect.color == Color::opaque(200, 10, 20)
            )
        })
        .expect("overridden background");
    assert_eq!(background.transform.x, 5.0);
    assert_eq!(background.transform.y, 6.0);
    assert_eq!(background.transform.scale_x, 1.5);
    assert_eq!(background.transform.scale_y, 1.25);
    assert_eq!(background.transform.rotation_deg, 10.0);
    assert_eq!(background.opacity, 0.4);
    match &background.content {
        LayerContent::Rect(rect) => {
            assert_eq!(rect.width, 400.0);
            assert_eq!(rect.height, 200.0);
            assert_eq!(rect.corner_radius, 16.0);
        }
        other => panic!("expected overridden rectangle, got {other:?}"),
    }
    let title = scene
        .layers
        .iter()
        .find(|layer| {
            matches!(
                &layer.content,
                LayerContent::Text(text) if text.text == "Manual title"
            )
        })
        .expect("overridden title");
    assert_eq!(title.transform.x, 44.0);
    assert_eq!(title.transform.y, 12.0);
    match &title.content {
        LayerContent::Text(text) => assert_eq!(text.color, Color::opaque(1, 2, 3)),
        other => panic!("expected overridden text, got {other:?}"),
    }
    let badge = scene
        .layers
        .iter()
        .find(|layer| {
            matches!(
                &layer.content,
                LayerContent::Image(image) if image.asset == overridden_image
            )
        })
        .expect("overridden badge");
    match &badge.content {
        LayerContent::Image(image) => {
            assert_eq!(image.width, 64.0);
            assert_eq!(image.height, 48.0);
        }
        other => panic!("expected overridden image, got {other:?}"),
    }
}

#[test]
fn expansion_applies_style_override_and_animation_intent() {
    let manifest = style_intent_manifest();
    let image = asset("image-style", b"image-style");
    let mut composition = composition_with(&manifest, explicit_values(&image), None);
    composition.components[0].style_override = Some("dark".to_owned());
    composition.components[0].animation_intent = Some("slide".to_owned());
    composition.components[0].manual_override.insert(
        "background".to_owned(),
        ComponentManualOverride {
            color: Some(Color::opaque(9, 9, 9)),
            ..Default::default()
        },
    );
    composition
        .validate()
        .expect("composition with style and intent is valid");
    let expanded = expand_composition(
        &composition,
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("style and intent expansion");
    let scene = &expanded.composition.scenes[0];
    let background = scene
        .layers
        .iter()
        .find(|layer| {
            matches!(
                &layer.content,
                LayerContent::Rect(rect) if rect.color == Color::opaque(9, 9, 9)
            )
        })
        .expect("manual override wins over style color");
    assert_eq!(background.opacity, 0.6);
    let title = scene
        .layers
        .iter()
        .find(|layer| {
            matches!(
                &layer.content,
                LayerContent::Text(text) if text.color == Color::opaque(4, 5, 6)
            )
        })
        .expect("style color applies to the text layer");
    assert_eq!(scene.animations.len(), 1);
    let animation = &scene.animations[0];
    assert_eq!(animation.target_id, background.id);
    assert_eq!(animation.property, AnimationProperty::X);
    assert_eq!(animation.keyframes[0].value, 0.0);
    assert_eq!(animation.keyframes[1].value, 25.0);
    assert_ne!(animation.target_id, title.id);
}

#[test]
fn expansion_marks_isometric_illustrative_components() {
    let manifest = illustrative_manifest();
    let image = asset("image-iso", b"image-iso");
    let composition = composition_with(&manifest, explicit_values(&image), None);
    assert!(composition.illustration.is_none());
    let expanded = expand_composition(
        &composition,
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("2.5D illustrative expansion");
    assert_eq!(
        expanded.composition.illustration,
        Some(IllustrationKind::Isometric2p5d)
    );
    assert!(expanded.composition.components.is_empty());

    let mut native = composition;
    native.components.clear();
    native.illustration = Some(IllustrationKind::Isometric2p5d);
    let expanded = expand_composition(&native, &[], &BTreeMap::new())
        .expect("native illustrative composition passes through");
    assert_eq!(
        expanded.composition.illustration,
        Some(IllustrationKind::Isometric2p5d)
    );
}

#[test]
fn expansion_rejects_missing_packs_and_invalid_data_bindings() {
    let manifest = manifest();
    let composition = composition_with(&manifest, BTreeMap::new(), None);
    let error = expand_composition(&composition, &[], &BTreeMap::new())
        .expect_err("missing pack must fail");
    assert_eq!(error.code, ErrorCode::MissingInput);
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_pack_not_registered")
    );

    let mut legacy = manifest.clone();
    legacy.schema_version = COMPONENT_PACK_SCHEMA_VERSION - 1;
    let error = expand_composition(
        &composition,
        std::slice::from_ref(&legacy),
        &BTreeMap::new(),
    )
    .expect_err("legacy pack schema version must be rejected");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);

    let data_ref = asset("dataset-1", b"dataset");
    let data_composition = composition_with(&manifest, BTreeMap::new(), Some(data_ref));
    let error = expand_composition(
        &data_composition,
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect_err("dataset binding requires a resolved snapshot");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(reason(&error), Some("component_dataset_template_missing"));
}

#[test]
fn expansion_rejects_generated_layer_id_collisions() {
    let manifest = manifest();
    let composition = composition_with(&manifest, BTreeMap::new(), None);
    let expanded = expand_composition(
        &composition,
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("component expansion");
    let generated_id = expanded.composition.scenes[0]
        .layers
        .iter()
        .find(|layer| layer.id.as_str().starts_with("component-"))
        .expect("generated layer")
        .id
        .clone();
    let mut collision = composition;
    collision.scenes[0].layers[0].id = generated_id;
    collision
        .validate()
        .expect("original composition has a unique native layer id");
    let error = expand_composition(
        &collision,
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect_err("generated layer id collision must fail");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("layer_id_collision")
    );
}

#[test]
fn expansion_binds_bar_chart_rows_with_stable_key_layer_ids_and_dataset_hash() {
    let manifest = bar_manifest();
    let snapshot = dataset_snapshot();
    let (hash, _) = dataset_ref(&snapshot);
    let expanded = expand_bound(&manifest, &snapshot).expect("bar chart expansion");
    assert!(expanded.composition.components.is_empty());
    let scene = &expanded.composition.scenes[0];
    let bar_color = Color::opaque(80, 160, 240);
    let mut bars = scene
        .layers
        .iter()
        .filter(|layer| {
            matches!(
                &layer.content,
                LayerContent::Rect(rect) if rect.color == bar_color
            )
        })
        .collect::<Vec<_>>();
    bars.sort_by(|left, right| {
        left.transform
            .x
            .partial_cmp(&right.transform.x)
            .expect("finite bar x")
    });
    assert_eq!(bars.len(), 3);
    let heights = bars
        .iter()
        .map(|layer| match &layer.content {
            LayerContent::Rect(rect) => rect.height,
            _ => panic!("bar layer must be a rectangle"),
        })
        .collect::<Vec<_>>();
    for (actual, expected) in heights.iter().zip([50.0_f32, 25.0, 100.0]) {
        assert!(
            (actual - expected).abs() < 0.001,
            "bar height {actual} does not match {expected}"
        );
    }
    assert!(bars.iter().all(|layer| layer.transform.y >= 0.0));
    assert!(bars
        .iter()
        .all(|layer| layer.id.as_str().starts_with("component-row-")));
    assert!(text_layer_id(&expanded.composition, "Alpha").is_some());
    let beta_id = text_layer_id(&expanded.composition, "Beta").expect("label p2");
    let beta = scene
        .layers
        .iter()
        .find(|layer| layer.id == beta_id)
        .expect("beta layer");
    assert!((beta.transform.x - 34.0).abs() < 0.001);
    assert!((beta.transform.y - 208.0).abs() < 0.001);
    assert_eq!(
        expanded
            .dataset_hashes
            .get(&format!("component-dataset:dataset-1@{}", hash.as_str())),
        Some(&hash)
    );

    let again = expand_bound(&manifest, &snapshot).expect("deterministic expansion");
    assert_eq!(again, expanded);

    let mut reordered = snapshot.clone();
    reordered.rows.reverse();
    let reordered = expand_bound(&manifest, &reordered).expect("reordered rows");
    for label in ["Alpha", "Beta", "Gamma"] {
        assert_eq!(
            text_layer_id(&expanded.composition, label),
            text_layer_id(&reordered.composition, label),
            "label layer id must stay keyed by the stable dataset key"
        );
    }

    let mut reduced = snapshot;
    reduced.rows.retain(|row| row["product_id"] != "p2");
    reduced.report.row_count = 2;
    let reduced = expand_bound(&manifest, &reduced).expect("removed row");
    assert_eq!(
        text_layer_id(&expanded.composition, "Alpha"),
        text_layer_id(&reduced.composition, "Alpha")
    );
    assert_eq!(
        text_layer_id(&expanded.composition, "Gamma"),
        text_layer_id(&reduced.composition, "Gamma")
    );
    assert!(text_layer_id(&reduced.composition, "Beta").is_none());
}

#[test]
fn expansion_binds_text_list_rows_in_snapshot_order() {
    let manifest = text_list_manifest();
    let snapshot = dataset_snapshot();
    let expanded = expand_bound(&manifest, &snapshot).expect("text list expansion");
    let scene = &expanded.composition.scenes[0];
    let mut rows = scene
        .layers
        .iter()
        .filter(|layer| {
            matches!(
                &layer.content,
                LayerContent::Text(text)
                    if matches!(text.text.as_str(), "Alpha" | "Beta" | "Gamma")
            )
        })
        .collect::<Vec<_>>();
    rows.sort_by(|left, right| {
        left.transform
            .y
            .partial_cmp(&right.transform.y)
            .expect("finite row y")
    });
    assert_eq!(rows.len(), 3);
    assert_eq!(
        rows.iter()
            .map(|layer| match &layer.content {
                LayerContent::Text(text) => text.text.as_str(),
                _ => panic!("row layer must be text"),
            })
            .collect::<Vec<_>>(),
        vec!["Alpha", "Beta", "Gamma"]
    );
    for (index, layer) in rows.iter().enumerate() {
        assert!((layer.transform.x - 5.0).abs() < 0.001);
        assert!((layer.transform.y - (6.0 + index as f32 * 20.0)).abs() < 0.001);
        assert!(layer.id.as_str().starts_with("component-row-"));
    }
    assert_eq!(
        text_layer_id(&expanded.composition, "Alpha"),
        Some(
            scene
                .layers
                .iter()
                .find(|layer| {
                    matches!(
                        &layer.content,
                        LayerContent::Text(text) if text.text == "Alpha"
                    )
                })
                .expect("alpha layer")
                .id
                .clone()
        )
    );
}

#[test]
fn expansion_rejects_invalid_dataset_bindings() {
    let manifest = bar_manifest();
    let snapshot = dataset_snapshot();
    let image = asset("image", b"image");

    let composition = composition_with(&manifest, explicit_values(&image), None);
    let error = expand_composition(
        &composition,
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect_err("dataset template requires a data_ref");
    assert_eq!(error.code, ErrorCode::MissingInput);
    assert_eq!(reason(&error), Some("component_dataset_missing"));

    let (_, data_ref) = dataset_ref(&snapshot);
    let composition = composition_with(&manifest, explicit_values(&image), Some(data_ref));
    let error = expand_composition(
        &composition,
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect_err("dataset snapshot must be resolved before expansion");
    assert_eq!(error.code, ErrorCode::MissingInput);
    assert_eq!(reason(&error), Some("component_dataset_snapshot_missing"));

    let mut wrong_key = manifest.clone();
    if let Some(ComponentDatasetTemplate::BarChart(chart)) =
        &mut wrong_key.components[0].template.dataset
    {
        chart.key_column = "label".to_owned();
    }
    let error = expand_bound(&wrong_key, &snapshot).expect_err("dataset key must match");
    assert_eq!(reason(&error), Some("dataset_key_mismatch"));

    let mut wrong_unit = manifest.clone();
    if let Some(ComponentDatasetTemplate::BarChart(chart)) =
        &mut wrong_unit.components[0].template.dataset
    {
        chart.unit = Some("s".to_owned());
    }
    let error = expand_bound(&wrong_unit, &snapshot).expect_err("dataset unit must match");
    assert_eq!(reason(&error), Some("dataset_unit_mismatch"));

    let mut limited = manifest.clone();
    if let Some(ComponentDatasetTemplate::BarChart(chart)) =
        &mut limited.components[0].template.dataset
    {
        chart.max_rows = 2;
    }
    let error = expand_bound(&limited, &snapshot).expect_err("row limit must be enforced");
    assert_eq!(reason(&error), Some("dataset_row_limit"));

    let mut missing_column = manifest.clone();
    if let Some(ComponentDatasetTemplate::BarChart(chart)) =
        &mut missing_column.components[0].template.dataset
    {
        chart.value_column = "missing".to_owned();
    }
    let error = expand_bound(&missing_column, &snapshot).expect_err("column must be declared");
    assert_eq!(reason(&error), Some("dataset_column_missing"));

    let mut wrong_type = manifest.clone();
    if let Some(ComponentDatasetTemplate::BarChart(chart)) =
        &mut wrong_type.components[0].template.dataset
    {
        chart.value_column = "label".to_owned();
    }
    let error = expand_bound(&wrong_type, &snapshot).expect_err("value column must be numeric");
    assert_eq!(reason(&error), Some("dataset_column_type_mismatch"));

    let mut negative = snapshot.clone();
    negative.rows[0]["price"] = json!(-1.0);
    let error = expand_bound(&manifest, &negative).expect_err("negative bars are out of range");
    assert_eq!(reason(&error), Some("dataset_value_out_of_range"));

    let mut long = snapshot.clone();
    long.rows[0]["label"] = json!("x".repeat(33));
    let error = expand_bound(&manifest, &long).expect_err("label text limit must apply");
    assert_eq!(reason(&error), Some("dataset_text_too_long"));

    let mut missing = snapshot.clone();
    missing.rows[0]["price"] = serde_json::Value::Null;
    let error = expand_bound(&manifest, &missing).expect_err("required values cannot be null");
    assert_eq!(reason(&error), Some("dataset_missing_value"));

    let mut duplicate = snapshot.clone();
    duplicate.rows.push(json!({
        "product_id": "p1",
        "price": 3.0,
        "label": "Duplicate"
    }));
    duplicate.report.row_count = 4;
    let error = expand_bound(&manifest, &duplicate).expect_err("duplicate stable keys must fail");
    assert_eq!(reason(&error), Some("dataset_duplicate_key"));
}

#[test]
fn expansion_rejects_dataset_layer_id_collisions() {
    let manifest = bar_manifest();
    let snapshot = dataset_snapshot();
    let expanded = expand_bound(&manifest, &snapshot).expect("bar chart expansion");
    let generated_id = text_layer_id(&expanded.composition, "Alpha").expect("generated label");
    let (hash, data_ref) = dataset_ref(&snapshot);
    let mut composition = composition_with(
        &manifest,
        explicit_values(&asset("image", b"image")),
        Some(data_ref),
    );
    composition.scenes[0].layers[0].id = generated_id;
    composition.validate().expect("native layer id is unique");
    let datasets = BTreeMap::from([(hash, snapshot)]);
    let error = expand_composition(&composition, &[manifest], &datasets)
        .expect_err("generated dataset layer id collision must fail");
    assert_eq!(reason(&error), Some("layer_id_collision"));
}

#[test]
fn expansion_expands_isometric_stack_into_plate_layers() {
    let manifest = iso_stack_manifest();
    let image = asset("image-stack", b"image-stack");
    let composition = composition_with(&manifest, explicit_values(&image), None);
    let expanded = expand_composition(
        &composition,
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("isometric stack expansion");
    let scene = &expanded.composition.scenes[0];
    let plates: Vec<_> = scene
        .layers
        .iter()
        .filter(|layer| layer.id.as_str().starts_with("component-iso-"))
        .collect();
    assert_eq!(plates.len(), 3);
    for (index, plate) in plates.iter().enumerate() {
        assert_eq!(plate.parent, None);
        assert_eq!(plate.transform.x, 0.0);
        assert_eq!(plate.transform.y, -(index as f32) * 10.0);
        assert_eq!(plate.transform.scale_x, 1.0);
        assert!((plate.transform.scale_y - 0.577_350_26).abs() < 1e-5);
        assert_eq!(plate.transform.rotation_deg, 45.0);
        assert_eq!(plate.opacity, 1.0);
        match &plate.content {
            LayerContent::Rect(rect) => {
                assert_eq!(rect.width, 200.0);
                assert_eq!(rect.height, 80.0);
                assert_eq!(rect.color, Color::opaque(40, 80, 160));
                assert_eq!(rect.corner_radius, 0.0);
            }
            other => panic!("expected isometric plate rect, got {other:?}"),
        }
    }
    assert_ne!(plates[0].id, plates[1].id);
    assert_ne!(plates[1].id, plates[2].id);
    assert_eq!(composition.components.len(), 1);
    assert_eq!(
        expanded.composition.illustration,
        Some(IllustrationKind::Isometric2p5d)
    );
}

#[test]
fn expansion_applies_style_and_manual_override_to_isometric_stack() {
    let mut manifest = iso_stack_manifest();
    let component = &mut manifest.components[0];
    component.styles = vec![ComponentStyleDefinition {
        style_id: "dark".to_owned(),
        overrides: BTreeMap::from([(
            "background".to_owned(),
            ComponentStyleOverride {
                color: Some(Color::opaque(1, 2, 3)),
                opacity: Some(0.6),
            },
        )]),
    }];
    if let Some(editability) = &mut component.editability {
        editability
            .operations
            .insert(ComponentEditOperation::SetStyleOverride);
    }
    let image = asset("image-style-stack", b"image-style-stack");
    let mut composition = composition_with(&manifest, explicit_values(&image), None);
    composition.components[0].style_override = Some("dark".to_owned());
    composition.validate().expect("styled stack composition");
    let expanded = expand_composition(
        &composition,
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("styled isometric stack expansion");
    let styled_plates: Vec<_> = expanded.composition.scenes[0]
        .layers
        .iter()
        .filter(|layer| {
            matches!(
                &layer.content,
                LayerContent::Rect(rect) if rect.color == Color::opaque(1, 2, 3)
            )
        })
        .collect();
    assert_eq!(styled_plates.len(), 3);
    assert!(styled_plates.iter().all(|layer| layer.opacity == 0.6));

    composition.components[0].manual_override.insert(
        "background".to_owned(),
        ComponentManualOverride {
            transform: Some(Transform {
                x: 5.0,
                y: 7.0,
                scale_x: 2.0,
                scale_y: 3.0,
                rotation_deg: 10.0,
            }),
            opacity: Some(0.5),
            color: Some(Color::opaque(9, 8, 7)),
            width: Some(240.0),
            height: Some(96.0),
            ..Default::default()
        },
    );
    composition
        .validate()
        .expect("overridden stack composition");
    let expanded = expand_composition(
        &composition,
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("overridden isometric stack expansion");
    let overridden: Vec<_> = expanded.composition.scenes[0]
        .layers
        .iter()
        .filter(|layer| matches!(&layer.content, LayerContent::Rect(_)))
        .filter(|layer| {
            matches!(
                &layer.content,
                LayerContent::Rect(rect) if rect.color == Color::opaque(9, 8, 7)
            )
        })
        .collect();
    assert_eq!(overridden.len(), 3);
    for (index, plate) in overridden.iter().enumerate() {
        assert_eq!(plate.transform.x, 5.0);
        assert_eq!(plate.transform.y, 7.0 - (index as f32) * 10.0);
        assert_eq!(plate.transform.scale_x, 2.0);
        assert!((plate.transform.scale_y - 3.0 * 0.577_350_26).abs() < 1e-5);
        assert_eq!(plate.transform.rotation_deg, 55.0);
        assert_eq!(plate.opacity, 0.5);
        match &plate.content {
            LayerContent::Rect(rect) => {
                assert_eq!(rect.width, 240.0);
                assert_eq!(rect.height, 96.0);
            }
            other => panic!("expected overridden plate rect, got {other:?}"),
        }
    }
}

#[test]
fn component_pack_loader_and_upgrade_diff_are_pure() {
    let base = manifest();
    let bytes = serde_json::to_vec(&base).expect("manifest json");
    let loaded = ComponentPackManifest::from_json_bytes(&bytes).expect("load manifest");
    assert_eq!(loaded, base);
    let same = base.upgrade_diff(&base).expect("same-version diff");
    assert!(same.added_components.is_empty());
    assert!(same.removed_components.is_empty());
    assert!(same.changed_components.is_empty());
    assert!(!same.license_changed);

    let mut next = base.clone();
    next.version = "1.1.0".to_owned();
    next.allowed_features.insert("extra".to_owned());
    next.license.notice = Some("new notice".to_owned());
    next.components[0].slots[0].required = !next.components[0].slots[0].required;
    let mut extra = base.components[0].clone();
    extra.component_id = "extra-card".to_owned();
    next.components.push(extra);
    let diff = base.upgrade_diff(&next).expect("upgrade diff");
    assert_eq!(diff.from_version, "1.0.0");
    assert_eq!(diff.to_version, "1.1.0");
    assert_eq!(diff.added_components, vec!["extra-card".to_owned()]);
    assert!(diff.removed_components.is_empty());
    assert_eq!(diff.changed_components, vec!["card".to_owned()]);
    assert_eq!(diff.added_features, vec!["extra".to_owned()]);
    assert!(diff.removed_features.is_empty());
    assert!(diff.license_changed);

    let removed = next
        .upgrade_diff(&{
            let mut without_extra = next.clone();
            without_extra.allowed_features.remove("extra");
            without_extra
                .components
                .retain(|component| component.component_id != "extra-card");
            without_extra
        })
        .expect("removed diff");
    assert_eq!(removed.removed_components, vec!["extra-card".to_owned()]);
    assert_eq!(removed.removed_features, vec!["extra".to_owned()]);

    let mut forged = serde_json::to_value(&base).expect("manifest value");
    forged["script"] = serde_json::json!("network or arbitrary code");
    let error =
        ComponentPackManifest::from_json_bytes(&serde_json::to_vec(&forged).expect("forged json"))
            .expect_err("unknown code-like field must be rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert!(ComponentPackManifest::from_json_bytes(b"not-json").is_err());
}

#[test]
fn template_pack_manifest_loads_and_validates_as_a_separate_contract() {
    use autov_contracts::capability::FontResource;
    use autov_contracts::content::ContentHash;
    use autov_contracts::template_pack::{
        TemplateAspectRatio, TemplatePackManifest, TEMPLATE_PACK_SCHEMA_VERSION,
    };

    let component = manifest();
    let template = TemplatePackManifest {
        schema_version: TEMPLATE_PACK_SCHEMA_VERSION,
        pack_id: PackId::new("pack-template").expect("pack id"),
        version: "1.0.0".to_owned(),
        license: component.license.clone(),
        allowed_features: component.allowed_features.clone(),
        aspect_ratios: vec![TemplateAspectRatio {
            width: 16,
            height: 9,
        }],
        slots: component.components[0].slots.clone(),
        layout: component.components[0].template.clone(),
        fonts: vec![FontResource {
            family: "Noto Sans SC".to_owned(),
            path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
            sha256: ContentHash::from_bytes(b"template-font"),
        }],
        assets: Vec::new(),
        preview: None,
    };
    let bytes = serde_json::to_vec(&template).expect("template json");
    let loaded = TemplatePackManifest::from_json_bytes(&bytes).expect("load template pack");
    assert_eq!(loaded, template);
    assert_eq!(
        loaded.canonical_hash().expect("hash"),
        template.canonical_hash().expect("hash")
    );

    let mut duplicated = template.clone();
    duplicated.aspect_ratios.push(TemplateAspectRatio {
        width: 16,
        height: 9,
    });
    assert!(duplicated.validate().is_err());

    let mut no_fonts = template.clone();
    no_fonts.fonts.clear();
    assert!(no_fonts.validate().is_err());

    let mut value = serde_json::to_value(&template).expect("template value");
    value["script"] = serde_json::json!("network or arbitrary code");
    let error = TemplatePackManifest::from_json_bytes(
        &serde_json::to_vec(&value).expect("forged template json"),
    )
    .expect_err("unknown executable field must be rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let document = autov_contracts::pack_document::RegisteredPackDocument::new_template(
        &template,
        "review:template-pack",
        1,
    )
    .expect("registered template document");
    let pin = document.pin();
    assert!(pin.matches(&document));
    let mut changed = document.clone();
    changed.version = "1.0.1".to_owned();
    assert!(!pin.matches(&changed));
    let mut next_template = template.clone();
    next_template.version = "1.0.1".to_owned();
    next_template.slots[0].required = !next_template.slots[0].required;
    let next_document = autov_contracts::pack_document::RegisteredPackDocument::new_template(
        &next_template,
        "review:template-pack@1.0.1",
        2,
    )
    .expect("next template document");
    let diff = autov_contracts::pack_document::diff_pack_documents(&document, &next_document)
        .expect("pack document diff");
    assert_eq!(diff.from_version, "1.0.0");
    assert_eq!(diff.to_version, "1.0.1");
    assert_eq!(diff.before_hash, document.content_hash);
    assert_eq!(diff.after_hash, next_document.content_hash);
    assert!(diff.changed_fields.iter().any(|field| field == "/version"));
    assert!(diff
        .changed_fields
        .iter()
        .any(|field| field == "/slots/0/required"));
}

#[test]
fn brand_pack_manifest_loads_with_declarative_brand_assets() {
    use autov_contracts::brand_pack::{
        BrandCoverRule, BrandPackManifest, BrandSafeArea, BrandSubtitleStyle, TemplatePackPin,
        BRAND_PACK_SCHEMA_VERSION,
    };
    use autov_contracts::capability::FontResource;
    use autov_contracts::content::ContentHash;
    use autov_contracts::ids::AssetId;

    let component = manifest();
    let brand = BrandPackManifest {
        schema_version: BRAND_PACK_SCHEMA_VERSION,
        pack_id: PackId::new("pack-brand").expect("pack id"),
        version: "1.0.0".to_owned(),
        license: component.license.clone(),
        allowed_features: BTreeSet::from(["brand".to_owned()]),
        logo: AssetRef {
            asset_id: AssetId::new("brand-logo").expect("asset id"),
            content_hash: ContentHash::from_bytes(b"brand-logo-bytes"),
        },
        colors: vec![Color::opaque(24, 32, 48)],
        fonts: vec![FontResource {
            family: "Noto Sans SC".to_owned(),
            path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
            sha256: ContentHash::from_bytes(b"brand-font"),
        }],
        intro: vec![TemplatePackPin {
            pack_id: PackId::new("pack-template").expect("pack id"),
            version: "1.0.0".to_owned(),
            template_id: "title-card".to_owned(),
        }],
        outro: Vec::new(),
        subtitle: BrandSubtitleStyle {
            font_family: "Noto Sans SC".to_owned(),
            font_size: 32.0,
            color: Color::opaque(255, 255, 255),
            outline_color: Color::opaque(0, 0, 0),
            outline_width: 2.0,
            safe_area: BrandSafeArea {
                top: 0.05,
                right: 0.05,
                bottom: 0.1,
                left: 0.05,
            },
        },
        cover: BrandCoverRule {
            width: 1280,
            height: 720,
            safe_area: BrandSafeArea {
                top: 0.05,
                right: 0.05,
                bottom: 0.05,
                left: 0.05,
            },
        },
        safe_area: BrandSafeArea {
            top: 0.04,
            right: 0.04,
            bottom: 0.04,
            left: 0.04,
        },
    };
    let bytes = serde_json::to_vec(&brand).expect("brand json");
    let loaded = BrandPackManifest::from_json_bytes(&bytes).expect("load brand pack");
    assert_eq!(loaded, brand);
    assert_eq!(
        loaded.canonical_hash().expect("hash"),
        brand.canonical_hash().expect("hash")
    );
    let mut overlap = brand.clone();
    overlap.safe_area.left = 0.7;
    overlap.safe_area.right = 0.5;
    assert!(overlap.validate().is_err());
    let mut value = serde_json::to_value(&brand).expect("brand value");
    value["script"] = serde_json::json!("network or arbitrary code");
    let error =
        BrandPackManifest::from_json_bytes(&serde_json::to_vec(&value).expect("forged brand json"))
            .expect_err("unknown executable field must be rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

#[test]
fn scenario_kit_manifest_loads_pinned_references_and_rejects_duplicates() {
    use autov_contracts::ids::KnowledgeEntryId;
    use autov_contracts::scenario_kit::{
        ComponentPackPin, RecipePackRef, ScenarioKitManifest, SkillPackRef,
        SCENARIO_KIT_SCHEMA_VERSION,
    };
    use autov_contracts::template_pack::TemplatePackPin;

    let component = manifest();
    let kit = ScenarioKitManifest {
        schema_version: SCENARIO_KIT_SCHEMA_VERSION,
        pack_id: PackId::new("pack-scenario").expect("pack id"),
        version: "1.0.0".to_owned(),
        license: component.license.clone(),
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        templates: vec![TemplatePackPin {
            pack_id: PackId::new("pack-template").expect("pack id"),
            version: "1.0.0".to_owned(),
            template_id: "title-card".to_owned(),
        }],
        components: vec![ComponentPackPin {
            pack_id: component.pack_id.clone(),
            version: component.version.clone(),
            component_id: "card".to_owned(),
        }],
        knowledge_refs: vec![KnowledgeEntryId::new("kb-1").expect("knowledge id")],
        skills: vec![SkillPackRef {
            skill_id: "skill-1".to_owned(),
            version: "1.0.0".to_owned(),
        }],
        recipes: vec![RecipePackRef {
            recipe_id: "recipe-1".to_owned(),
            version: "1.0.0".to_owned(),
        }],
        review_rule_refs: vec![KnowledgeEntryId::new("review-1").expect("review id")],
        examples: Vec::new(),
    };
    let bytes = serde_json::to_vec(&kit).expect("scenario kit json");
    let loaded = ScenarioKitManifest::from_json_bytes(&bytes).expect("load scenario kit");
    assert_eq!(loaded, kit);
    assert_eq!(
        loaded.canonical_hash().expect("hash"),
        kit.canonical_hash().expect("hash")
    );
    let mut duplicate = kit.clone();
    duplicate.recipes.push(kit.recipes[0].clone());
    assert!(duplicate.validate().is_err());
    let mut no_payload = kit.clone();
    no_payload.templates.clear();
    no_payload.components.clear();
    assert!(no_payload.validate().is_err());
    let mut value = serde_json::to_value(&kit).expect("scenario kit value");
    value["script"] = serde_json::json!("network or arbitrary code");
    let error = ScenarioKitManifest::from_json_bytes(
        &serde_json::to_vec(&value).expect("forged scenario kit json"),
    )
    .expect_err("unknown executable field must be rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

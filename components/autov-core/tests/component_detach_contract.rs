use autov_contracts::component::{
    ComponentManualOverride, ComponentOverrideProperty, ComponentSlotValue,
};
use autov_contracts::component_detach::ComponentDetachLossKind;
use autov_contracts::component_pack::{
    build_component_instance, ComponentAnimationIntentDefinition, ComponentDefinition,
    ComponentPackLicense, ComponentPackManifest, ComponentSlotDefinition, ComponentSlotKind,
    ComponentStyleDefinition, ComponentStyleOverride, COMPONENT_PACK_SCHEMA_VERSION,
};
use autov_contracts::component_template::{
    ComponentAnimationTemplate, ComponentDatasetBarChartTemplate, ComponentDatasetTemplate,
    ComponentIsoStackTemplate, ComponentKeyframe, ComponentLayerContent, ComponentLayerTemplate,
    ComponentRectTemplate, ComponentTemplate, ComponentTextTemplate, TemplateNumber, TemplateText,
};
use autov_contracts::composition::{
    AnimationProperty, Canvas, Color, Composition, DurationSpec, Layer, LayerContent,
    LockedProperty, ManualLock, PlacementMode, RectLayer, Scene, Transform,
};
use autov_contracts::content::{
    ContentHash, DatasetColumnSpec, DatasetReport, DatasetSnapshot, DatasetValueKind,
    DATASET_SNAPSHOT_SCHEMA_VERSION,
};
use autov_contracts::editability::{
    ComponentEditOperation, ComponentEditability, EditabilityLevel,
};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{AssetId, ComponentInstanceId, PackId, SceneId};
use autov_contracts::illustration::{IllustrationKind, FEATURE_2_5D};
use autov_contracts::project::CompositionCommand;
use autov_contracts::time::RationalTime;
use autov_core::commands::{apply_composition_commands, apply_composition_commands_with_context};
use autov_core::component_detach::{detach_component_in_composition, preview_component_detach};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

fn text_slot() -> ComponentSlotDefinition {
    ComponentSlotDefinition {
        name: "title".to_owned(),
        kind: ComponentSlotKind::Text,
        required: true,
        max_text_bytes: Some(32),
        minimum: None,
        maximum: None,
        unit: None,
        default: Some(ComponentSlotValue::Text {
            text: "Hello".to_owned(),
        }),
    }
}

fn manifest() -> ComponentPackManifest {
    ComponentPackManifest {
        schema_version: COMPONENT_PACK_SCHEMA_VERSION,
        pack_id: PackId::new("pack-detach").expect("pack id"),
        version: "1.0.0".to_owned(),
        license: ComponentPackLicense {
            identifier: "Apache-2.0".to_owned(),
            notice: None,
        },
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![ComponentDefinition {
            component_id: "card".to_owned(),
            stable_subobjects: vec!["background".to_owned(), "title".to_owned()],
            semantics: Vec::new(),
            slots: vec![text_slot()],
            template: ComponentTemplate {
                layers: vec![
                    ComponentLayerTemplate {
                        subobject_id: "background".to_owned(),
                        parent: None,
                        transform: Default::default(),
                        opacity: TemplateNumber::Literal { value: 1.0 },
                        content: ComponentLayerContent::Rect(ComponentRectTemplate {
                            width: TemplateNumber::Literal { value: 100.0 },
                            height: TemplateNumber::Literal { value: 50.0 },
                            color: Color::opaque(12, 20, 32),
                            corner_radius: 4.0,
                        }),
                    },
                    ComponentLayerTemplate {
                        subobject_id: "title".to_owned(),
                        parent: None,
                        transform: Default::default(),
                        opacity: TemplateNumber::Literal { value: 1.0 },
                        content: ComponentLayerContent::Text(ComponentTextTemplate {
                            text: TemplateText::Slot {
                                name: "title".to_owned(),
                            },
                            font_family: "Noto Sans SC".to_owned(),
                            font_fallbacks: Vec::new(),
                            font_size: TemplateNumber::Literal { value: 20.0 },
                            color: Color::opaque(255, 255, 255),
                            max_width: None,
                            line_height: None,
                        }),
                    },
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

fn dataset_manifest() -> ComponentPackManifest {
    let mut manifest = manifest();
    let component = &mut manifest.components[0];
    component.stable_subobjects = vec!["bar".to_owned()];
    component.template.layers.clear();
    component.template.animations.clear();
    component.editability = Some(ComponentEditability {
        levels: BTreeSet::from([EditabilityLevel::E1, EditabilityLevel::E2]),
        operations: BTreeSet::from([
            ComponentEditOperation::SetSlot,
            ComponentEditOperation::SetDataRef,
        ]),
    });
    component.template.dataset = Some(ComponentDatasetTemplate::BarChart(
        ComponentDatasetBarChartTemplate {
            key_column: "product_id".to_owned(),
            value_column: "price".to_owned(),
            unit: None,
            max_rows: 8,
            bar_subobject_id: "bar".to_owned(),
            origin_x: 0.0,
            baseline_y: 100.0,
            bar_width: 10.0,
            bar_gap: 5.0,
            max_height: 50.0,
            bar_color: Color::opaque(80, 160, 240),
            label: None,
        },
    ));
    manifest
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
                    unit: None,
                    required: true,
                },
            ],
            diagnostics: Vec::new(),
        },
        rows: vec![
            json!({ "product_id": "p1", "price": 10.0 }),
            json!({ "product_id": "p2", "price": 20.0 }),
        ],
    }
}

fn dataset_ref() -> (ContentHash, autov_contracts::content::AssetRef) {
    let snapshot = dataset_snapshot();
    let bytes = serde_json::to_vec(&snapshot).expect("serialize snapshot");
    let hash = ContentHash::from_bytes(&bytes);
    (
        hash.clone(),
        autov_contracts::content::AssetRef {
            asset_id: AssetId::new("dataset-1").expect("asset id"),
            content_hash: hash,
        },
    )
}

fn composition_with(
    manifest: &ComponentPackManifest,
    data_ref: Option<autov_contracts::content::AssetRef>,
) -> Composition {
    let scene_id = SceneId::new("scene-1").expect("scene");
    let instance_id = ComponentInstanceId::new("component-1").expect("instance");
    let mut composition =
        Composition::empty(Canvas::new(640, 360, Color::opaque(0, 0, 0)).expect("canvas"))
            .expect("composition");
    composition.scenes.push(Scene {
        id: scene_id.clone(),
        duration: DurationSpec::fixed(RationalTime::new(1, 1, 1).expect("time")).expect("duration"),
        layers: vec![Layer {
            id: autov_contracts::ids::LayerId::new("native-rect").expect("layer id"),
            parent: None,
            transform: Transform::default(),
            opacity: 1.0,
            content: LayerContent::Rect(RectLayer {
                width: 16.0,
                height: 16.0,
                color: Color::opaque(50, 60, 70),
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
        instance_id.clone(),
        "card",
        BTreeMap::new(),
        data_ref,
    )
    .expect("component instance");
    composition.components.push(instance);
    composition.manual_locks.push(ManualLock {
        scene_id: SceneId::new("scene-1").expect("scene"),
        layer_id: None,
        component_instance_id: Some(instance_id.clone()),
        slot_name: Some("title".to_owned()),
        subobject_id: None,
        override_property: None,
        property: LockedProperty::ComponentSlot,
    });
    composition.manual_locks.push(ManualLock {
        scene_id: SceneId::new("scene-1").expect("scene"),
        layer_id: None,
        component_instance_id: Some(instance_id),
        slot_name: None,
        subobject_id: None,
        override_property: None,
        property: LockedProperty::ComponentData,
    });
    composition.validate().expect("composition with component");
    composition
}

fn instance_id() -> ComponentInstanceId {
    ComponentInstanceId::new("component-1").expect("instance")
}

#[test]
fn detach_preview_reports_native_result_and_losses_without_mutating_the_revision() {
    let manifest = manifest();
    let composition = composition_with(&manifest, None);
    let preview = preview_component_detach(
        &composition,
        &instance_id(),
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("detach preview");
    assert_eq!(preview.instance.instance_id, instance_id());
    assert_eq!(preview.layers.len(), 2);
    assert_eq!(preview.animations.len(), 1);
    assert_eq!(preview.removed_manual_locks.len(), 2);
    for kind in [
        ComponentDetachLossKind::SlotParameterization,
        ComponentDetachLossKind::PackVersionPin,
        ComponentDetachLossKind::StableSubobjectMapping,
        ComponentDetachLossKind::EditabilityLevel,
        ComponentDetachLossKind::ComponentManualLocks,
    ] {
        assert!(
            preview.losses.iter().any(|loss| loss.kind == kind),
            "missing loss {kind:?}"
        );
    }
    let editability_loss = preview
        .losses
        .iter()
        .find(|loss| loss.kind == ComponentDetachLossKind::EditabilityLevel)
        .expect("editability loss must be reported");
    assert!(editability_loss.detail.contains("E1"));
    assert!(editability_loss.detail.contains("E2"));
    assert!(editability_loss.detail.contains("E3"));
    assert!(!preview
        .losses
        .iter()
        .any(|loss| loss.kind == ComponentDetachLossKind::DatasetBinding));
    assert_eq!(composition.components.len(), 1);
    assert_eq!(composition.scenes[0].layers.len(), 1);

    let repeated = preview_component_detach(
        &composition,
        &instance_id(),
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("repeat preview");
    assert_eq!(preview, repeated);
}

#[test]
fn detach_command_materializes_confirmed_preview_and_removes_component_locks() {
    let manifest = manifest();
    let composition = composition_with(&manifest, None);
    let preview = preview_component_detach(
        &composition,
        &instance_id(),
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("detach preview");
    let applied = apply_composition_commands_with_context(
        &composition,
        &[CompositionCommand::DetachComponent {
            instance_id: instance_id(),
            preview_hash: preview.preview_hash.clone(),
        }],
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("confirmed detach");
    applied
        .composition
        .validate()
        .expect("detached composition is valid");
    assert!(applied.composition.components.is_empty());
    assert_eq!(applied.composition.scenes[0].layers.len(), 3);
    assert_eq!(applied.composition.scenes[0].animations.len(), 1);
    assert!(applied.composition.manual_locks.is_empty());
    assert_eq!(applied.changed_objects.len(), 6);
    assert_eq!(applied.changed_objects[0].kind, "component");
    assert!(applied
        .changed_objects
        .iter()
        .any(|changed| changed.kind == "layer"));
    assert!(applied
        .changed_objects
        .iter()
        .any(|changed| changed.kind == "animation"));
    assert_eq!(
        applied
            .changed_objects
            .iter()
            .filter(|changed| changed.kind == "manual_lock")
            .count(),
        2
    );

    let mut direct = composition.clone();
    let application = detach_component_in_composition(
        &mut direct,
        &instance_id(),
        &preview.preview_hash,
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("direct detach");
    assert_eq!(direct, applied.composition);
    assert_eq!(application.preview.preview_hash, preview.preview_hash);
}

#[test]
fn detach_rejects_stale_preview_and_missing_context() {
    let manifest = manifest();
    let composition = composition_with(&manifest, None);
    let preview = preview_component_detach(
        &composition,
        &instance_id(),
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("detach preview");

    let mut changed = composition.clone();
    changed.components[0].slot_values.insert(
        "title".to_owned(),
        ComponentSlotValue::Text {
            text: "Changed".to_owned(),
        },
    );
    let error = apply_composition_commands_with_context(
        &changed,
        &[CompositionCommand::DetachComponent {
            instance_id: instance_id(),
            preview_hash: preview.preview_hash.clone(),
        }],
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect_err("stale preview must be rejected");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_detach_preview_stale")
    );

    let error = apply_composition_commands(
        &composition,
        &[CompositionCommand::DetachComponent {
            instance_id: instance_id(),
            preview_hash: preview.preview_hash,
        }],
    )
    .expect_err("detach without resolved pack context must fail closed");
    assert_eq!(error.code, ErrorCode::MissingInput);
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_pack_not_registered")
    );
}

#[test]
fn detach_materializes_dataset_layers_and_reports_the_frozen_binding() {
    let manifest = dataset_manifest();
    let (hash, data_ref) = dataset_ref();
    let composition = composition_with(&manifest, Some(data_ref));
    let datasets = BTreeMap::from([(hash, dataset_snapshot())]);
    let preview = preview_component_detach(
        &composition,
        &instance_id(),
        std::slice::from_ref(&manifest),
        &datasets,
    )
    .expect("dataset detach preview");
    assert_eq!(preview.layers.len(), 2);
    assert!(preview
        .losses
        .iter()
        .any(|loss| loss.kind == ComponentDetachLossKind::DatasetBinding));
    assert!(preview
        .layers
        .iter()
        .all(|layer| layer.id.as_str().starts_with("component-row-")));

    let applied = apply_composition_commands_with_context(
        &composition,
        &[CompositionCommand::DetachComponent {
            instance_id: instance_id(),
            preview_hash: preview.preview_hash.clone(),
        }],
        std::slice::from_ref(&manifest),
        &datasets,
    )
    .expect("dataset detach");
    assert!(applied.composition.components.is_empty());
    assert_eq!(applied.composition.scenes[0].layers.len(), 3);
    applied
        .composition
        .validate()
        .expect("detached dataset layers");
}

#[test]
fn detach_reports_and_materializes_manual_subobject_overrides() {
    let manifest = manifest();
    let mut composition = composition_with(&manifest, None);
    composition.components[0].manual_override.insert(
        "title".to_owned(),
        ComponentManualOverride {
            text: Some("Manual title".to_owned()),
            color: Some(Color::opaque(9, 8, 7)),
            ..Default::default()
        },
    );
    composition
        .validate()
        .expect("composition with manual override");
    let preview = preview_component_detach(
        &composition,
        &instance_id(),
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("override detach preview");
    assert!(preview
        .losses
        .iter()
        .any(|loss| loss.kind == ComponentDetachLossKind::ManualOverrides));
    let title = preview
        .layers
        .iter()
        .find(|layer| {
            matches!(
                &layer.content,
                LayerContent::Text(text) if text.text == "Manual title"
            )
        })
        .expect("preview contains overridden title");
    match &title.content {
        LayerContent::Text(text) => assert_eq!(text.color, Color::opaque(9, 8, 7)),
        other => panic!("expected overridden text, got {other:?}"),
    }

    let applied = apply_composition_commands_with_context(
        &composition,
        &[CompositionCommand::DetachComponent {
            instance_id: instance_id(),
            preview_hash: preview.preview_hash.clone(),
        }],
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("override detach");
    assert!(applied.composition.scenes[0].layers.iter().any(|layer| {
        matches!(
            &layer.content,
            LayerContent::Text(text) if text.text == "Manual title"
        )
    }));
}

#[test]
fn detach_reports_and_materializes_style_and_animation_intent() {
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
                    value: TemplateNumber::Literal { value: 30.0 },
                },
            ],
        }],
    }];
    let mut composition = composition_with(&manifest, None);
    composition.components[0].style_override = Some("dark".to_owned());
    composition.components[0].animation_intent = Some("slide".to_owned());
    composition
        .validate()
        .expect("composition with style and intent");

    let preview = preview_component_detach(
        &composition,
        &instance_id(),
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("style and intent detach preview");
    assert!(preview
        .losses
        .iter()
        .any(|loss| loss.kind == ComponentDetachLossKind::StyleOverride));
    assert!(preview
        .losses
        .iter()
        .any(|loss| loss.kind == ComponentDetachLossKind::AnimationIntent));
    let background = preview
        .layers
        .iter()
        .find(|layer| {
            matches!(
                &layer.content,
                LayerContent::Rect(rect) if rect.color == Color::opaque(1, 2, 3)
            )
        })
        .expect("style color materialized");
    assert!(preview.layers.iter().any(|layer| {
        matches!(
            &layer.content,
            LayerContent::Text(text) if text.color == Color::opaque(4, 5, 6)
        )
    }));
    assert_eq!(preview.animations.len(), 1);
    assert_eq!(preview.animations[0].target_id, background.id);
    assert_eq!(preview.animations[0].property, AnimationProperty::X);

    let applied = apply_composition_commands_with_context(
        &composition,
        &[CompositionCommand::DetachComponent {
            instance_id: instance_id(),
            preview_hash: preview.preview_hash.clone(),
        }],
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("style and intent detach");
    assert!(applied.composition.components.is_empty());
    assert_eq!(applied.composition.scenes[0].animations.len(), 1);
    assert_eq!(
        applied.composition.scenes[0].animations[0].property,
        AnimationProperty::X
    );
}

#[test]
fn detach_removes_override_property_locks_and_reports_component_locks() {
    let manifest = manifest();
    let mut composition = composition_with(&manifest, None);
    composition.manual_locks.push(ManualLock {
        scene_id: SceneId::new("scene-1").expect("scene"),
        layer_id: None,
        component_instance_id: Some(instance_id()),
        slot_name: None,
        subobject_id: Some("title".to_owned()),
        override_property: Some(ComponentOverrideProperty::Text),
        property: LockedProperty::ComponentOverride,
    });
    composition
        .validate()
        .expect("composition with override lock");
    let preview = preview_component_detach(
        &composition,
        &instance_id(),
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("override lock detach preview");
    assert_eq!(preview.removed_manual_locks.len(), 3);
    assert!(preview.removed_manual_locks.iter().any(|lock| {
        lock.property == LockedProperty::ComponentOverride
            && lock.subobject_id.as_deref() == Some("title")
            && lock.override_property == Some(ComponentOverrideProperty::Text)
    }));
    assert!(preview
        .losses
        .iter()
        .any(|loss| loss.kind == ComponentDetachLossKind::ComponentManualLocks));

    let applied = apply_composition_commands_with_context(
        &composition,
        &[CompositionCommand::DetachComponent {
            instance_id: instance_id(),
            preview_hash: preview.preview_hash.clone(),
        }],
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("override lock detach");
    assert!(applied.composition.manual_locks.is_empty());
    assert!(applied.composition.components.is_empty());
}

#[test]
fn detach_preserves_isometric_illustration_marker() {
    let mut manifest = manifest();
    manifest.allowed_features.insert(FEATURE_2_5D.to_owned());
    let component = &mut manifest.components[0];
    component.illustration = Some(IllustrationKind::Isometric2p5d);
    component.required_features.insert(FEATURE_2_5D.to_owned());
    component.template.layers[0].transform.rotation_deg = TemplateNumber::Literal { value: 45.0 };
    component.template.layers[0].transform.scale_y = TemplateNumber::Literal {
        value: 0.577_350_26,
    };
    let composition = composition_with(&manifest, None);
    assert!(composition.illustration.is_none());
    let preview = preview_component_detach(
        &composition,
        &instance_id(),
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("illustrative detach preview");
    assert_eq!(preview.illustration, Some(IllustrationKind::Isometric2p5d));
    let applied = apply_composition_commands_with_context(
        &composition,
        &[CompositionCommand::DetachComponent {
            instance_id: instance_id(),
            preview_hash: preview.preview_hash.clone(),
        }],
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("illustrative detach");
    assert_eq!(
        applied.composition.illustration,
        Some(IllustrationKind::Isometric2p5d)
    );
    assert!(composition.illustration.is_none());
}

#[test]
fn detach_materializes_isometric_stack_plates() {
    let mut manifest = manifest();
    manifest.allowed_features.insert(FEATURE_2_5D.to_owned());
    let component = &mut manifest.components[0];
    component.illustration = Some(IllustrationKind::Isometric2p5d);
    component.required_features.insert(FEATURE_2_5D.to_owned());
    if let Some(editability) = &mut component.editability {
        editability
            .operations
            .remove(&ComponentEditOperation::OverrideCornerRadius);
    }
    component.template.layers[0].content =
        ComponentLayerContent::IsoStack(ComponentIsoStackTemplate {
            plate_count: TemplateNumber::Literal { value: 3.0 },
            plate_width: TemplateNumber::Literal { value: 120.0 },
            plate_height: TemplateNumber::Literal { value: 48.0 },
            plate_gap: TemplateNumber::Literal { value: 8.0 },
            color: Color::opaque(30, 60, 90),
        });
    let composition = composition_with(&manifest, None);
    let preview = preview_component_detach(
        &composition,
        &instance_id(),
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("isometric stack detach preview");
    let plates: Vec<_> = preview
        .layers
        .iter()
        .filter(|layer| layer.id.as_str().starts_with("component-iso-"))
        .collect();
    assert_eq!(plates.len(), 3);
    assert!(plates.iter().all(|layer| matches!(
        &layer.content,
        LayerContent::Rect(rect)
            if rect.width == 120.0
                && rect.height == 48.0
                && rect.color == Color::opaque(30, 60, 90)
    )));
    assert!(plates
        .iter()
        .all(|layer| (layer.transform.rotation_deg - 45.0).abs() < 1e-6));
    assert_eq!(preview.illustration, Some(IllustrationKind::Isometric2p5d));

    let applied = apply_composition_commands_with_context(
        &composition,
        &[CompositionCommand::DetachComponent {
            instance_id: instance_id(),
            preview_hash: preview.preview_hash.clone(),
        }],
        std::slice::from_ref(&manifest),
        &BTreeMap::new(),
    )
    .expect("isometric stack detach");
    assert_eq!(
        applied.composition.illustration,
        Some(IllustrationKind::Isometric2p5d)
    );
    assert_eq!(
        applied.composition.scenes[0]
            .layers
            .iter()
            .filter(|layer| layer.id.as_str().starts_with("component-iso-"))
            .count(),
        3
    );
}

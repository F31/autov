use autov_contracts::component::ComponentSlotValue;
use autov_contracts::component_pack::{
    build_component_instance, ComponentDefinition, ComponentPackLicense, ComponentPackManifest,
    ComponentSlotDefinition, ComponentSlotKind, COMPONENT_PACK_SCHEMA_VERSION,
    LEGACY_COMPONENT_PACK_SCHEMA_VERSION,
};
use autov_contracts::component_template::{
    ComponentAnimationTemplate, ComponentImageTemplate, ComponentKeyframe, ComponentLayerContent,
    ComponentLayerTemplate, ComponentRectTemplate, ComponentTemplate, ComponentTextTemplate,
    ComponentTransformTemplate, TemplateAsset, TemplateNumber, TemplateText,
};
use autov_contracts::composition::{
    AnimationProperty, Canvas, Color, Composition, DurationSpec, Layer, LayerContent,
    PlacementMode, RectLayer, Scene, Transform,
};
use autov_contracts::content::{AssetRef, ContentHash};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{AssetId, ComponentInstanceId, LayerId, PackId, SceneId};
use autov_contracts::time::RationalTime;
use autov_core::component_expand::expand_composition;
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
            },
            required_features: BTreeSet::from(["2d".to_owned()]),
        }],
    }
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

#[test]
fn expansion_resolves_slot_layers_parents_and_animations() {
    let manifest = manifest();
    let image = asset("image-explicit", b"image-explicit");
    let composition = composition_with(&manifest, explicit_values(&image), None);
    let expanded = expand_composition(&composition, std::slice::from_ref(&manifest))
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

    let again = expand_composition(&composition, std::slice::from_ref(&manifest))
        .expect("deterministic expansion");
    assert_eq!(again, expanded);
}

#[test]
fn expansion_uses_slot_defaults_when_instance_omits_values() {
    let manifest = manifest();
    let composition = composition_with(&manifest, BTreeMap::new(), None);
    let expanded =
        expand_composition(&composition, std::slice::from_ref(&manifest)).expect("defaults expand");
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
fn expansion_rejects_missing_packs_legacy_templates_and_data_bindings() {
    let manifest = manifest();
    let composition = composition_with(&manifest, BTreeMap::new(), None);
    let error = expand_composition(&composition, &[]).expect_err("missing pack must fail");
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
    legacy.schema_version = LEGACY_COMPONENT_PACK_SCHEMA_VERSION;
    legacy.components[0].template = ComponentTemplate::default();
    let legacy_composition = composition_with(&legacy, BTreeMap::new(), None);
    let error = expand_composition(&legacy_composition, std::slice::from_ref(&legacy))
        .expect_err("legacy pack has no template");
    assert_eq!(error.code, ErrorCode::UnsupportedOperation);
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_template_missing")
    );

    let data_ref = asset("dataset-1", b"dataset");
    let data_composition = composition_with(&manifest, BTreeMap::new(), Some(data_ref));
    let error = expand_composition(&data_composition, std::slice::from_ref(&manifest))
        .expect_err("dataset binding is not expanded yet");
    assert_eq!(error.code, ErrorCode::UnsupportedOperation);
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_data_binding_unavailable")
    );
}

#[test]
fn expansion_rejects_generated_layer_id_collisions() {
    let manifest = manifest();
    let composition = composition_with(&manifest, BTreeMap::new(), None);
    let expanded = expand_composition(&composition, std::slice::from_ref(&manifest))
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
    let error = expand_composition(&collision, std::slice::from_ref(&manifest))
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

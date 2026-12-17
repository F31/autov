use autov_contracts::component::ComponentInstance;
use autov_contracts::composition::{
    Canvas, Color, Composition, Layer, LayerContent, LockedProperty, ManualLock, PlacementMode,
    TextLayer, Transform, COMPOSITION_SCHEMA_VERSION, LEGACY_COMPOSITION_SCHEMA_VERSION,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{ComponentInstanceId, LayerId, PackId, SceneId};
use autov_contracts::project::CompositionCommand;
use autov_contracts::time::RationalTime;
use autov_core::commands::apply_composition_commands;

fn text_layer(id: &str) -> Layer {
    Layer {
        id: LayerId::new(id).expect("layer id"),
        parent: None,
        transform: Transform::default(),
        opacity: 1.0,
        content: LayerContent::Text(TextLayer {
            text: "Hello".to_owned(),
            font_family: "Noto Sans SC".to_owned(),
            font_fallbacks: vec!["Segoe UI Symbol".to_owned()],
            font_size: 48.0,
            color: Color::opaque(255, 255, 255),
            max_width: Some(600.0),
            line_height: None,
        }),
    }
}

fn base_composition() -> Composition {
    Composition::empty(Canvas::new(640, 360, Color::opaque(0, 0, 0)).expect("canvas"))
        .expect("composition")
}

#[test]
fn command_batch_builds_sequentially_placed_scene_and_layer() {
    let scene_id = SceneId::new("scene-1").expect("scene id");
    let layer_id = LayerId::new("title").expect("layer id");
    let commands = vec![
        CompositionCommand::AddScene {
            scene_id: scene_id.clone(),
            duration: RationalTime::new(1, 1, 1).expect("time"),
        },
        CompositionCommand::AddLayer {
            scene_id: scene_id.clone(),
            layer: text_layer("title"),
        },
        CompositionCommand::SetPrimaryPlacement {
            placement: PlacementMode::Sequential {
                ordered_refs: vec![scene_id.clone()],
                constraints: Vec::new(),
            },
        },
    ];
    let applied =
        apply_composition_commands(&base_composition(), &commands).expect("valid command batch");
    assert_eq!(applied.composition.scenes.len(), 1);
    assert_eq!(applied.composition.scenes[0].layers[0].id, layer_id);
    assert_eq!(applied.changed_objects.len(), 3);
    assert!(matches!(
        applied.composition.primary_scene_track.placement,
        PlacementMode::Sequential { .. }
    ));
}

#[test]
fn manual_lock_blocks_agent_or_ui_transform_without_partial_apply() {
    let scene_id = SceneId::new("scene-1").expect("scene id");
    let layer_id = LayerId::new("title").expect("layer id");
    let lock = ManualLock {
        scene_id: scene_id.clone(),
        layer_id: Some(layer_id.clone()),
        property: LockedProperty::Transform,
    };
    let base = apply_composition_commands(
        &base_composition(),
        &[
            CompositionCommand::AddScene {
                scene_id: scene_id.clone(),
                duration: RationalTime::new(1, 1, 1).expect("time"),
            },
            CompositionCommand::AddLayer {
                scene_id: scene_id.clone(),
                layer: text_layer("title"),
            },
            CompositionCommand::SetPrimaryPlacement {
                placement: PlacementMode::Sequential {
                    ordered_refs: vec![scene_id.clone()],
                    constraints: Vec::new(),
                },
            },
            CompositionCommand::AddManualLock { lock },
        ],
    )
    .expect("locked base");
    let transform = Transform {
        x: 42.0,
        ..Transform::default()
    };
    let result = apply_composition_commands(
        &base.composition,
        &[CompositionCommand::SetLayerTransform {
            scene_id: scene_id.clone(),
            layer_id,
            transform,
        }],
    );
    assert!(result.is_err());
    assert_eq!(base.composition.scenes[0].layers[0].transform.x, 0.0);
}

#[test]
fn legacy_composition_upgrades_on_the_next_command_batch() {
    let mut base = base_composition();
    base.schema_version = LEGACY_COMPOSITION_SCHEMA_VERSION;
    let scene_id = SceneId::new("scene-1").expect("scene id");
    let applied = apply_composition_commands(
        &base,
        &[CompositionCommand::AddScene {
            scene_id,
            duration: RationalTime::new(1, 1, 1).expect("time"),
        }],
    )
    .expect("legacy base accepts a normal command batch");
    assert_eq!(
        applied.composition.schema_version,
        COMPOSITION_SCHEMA_VERSION
    );
}

#[test]
fn removing_a_scene_referenced_by_a_component_instance_is_rejected() {
    let scene_id = SceneId::new("scene-1").expect("scene id");
    let mut base = apply_composition_commands(
        &base_composition(),
        &[CompositionCommand::AddScene {
            scene_id: scene_id.clone(),
            duration: RationalTime::new(1, 1, 1).expect("time"),
        }],
    )
    .expect("base scene")
    .composition;
    base.components.push(ComponentInstance {
        instance_id: ComponentInstanceId::new("component-1").expect("component instance"),
        scene_id: scene_id.clone(),
        component_id: "card".to_owned(),
        pack_id: PackId::new("pack-card").expect("pack"),
        pack_version: "1".to_owned(),
        pack_hash: ContentHash::from_bytes(b"pack-card-v1"),
        stable_subobject_ids: vec!["title".to_owned()],
        slot_values: Default::default(),
        data_ref: None,
    });
    base.validate().expect("valid component composition");
    let error = apply_composition_commands(
        &base,
        &[CompositionCommand::RemoveScene {
            scene_id: scene_id.clone(),
        }],
    )
    .expect_err("component-bound scene must not be removed");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert!(error.message.contains("component instance"));
    assert!(base.scene(&scene_id).is_some());
}

#[test]
fn instantiate_component_adds_once_and_rejects_duplicate_ids() {
    let scene_id = SceneId::new("scene-1").expect("scene id");
    let instance = ComponentInstance {
        instance_id: ComponentInstanceId::new("component-1").expect("component instance"),
        scene_id: scene_id.clone(),
        component_id: "card".to_owned(),
        pack_id: PackId::new("pack-card").expect("pack"),
        pack_version: "1.0.0".to_owned(),
        pack_hash: ContentHash::from_bytes(b"pack-card-v1"),
        stable_subobject_ids: vec!["title".to_owned()],
        slot_values: Default::default(),
        data_ref: None,
    };
    let commands = vec![
        CompositionCommand::AddScene {
            scene_id: scene_id.clone(),
            duration: RationalTime::new(1, 1, 1).expect("time"),
        },
        CompositionCommand::InstantiateComponent {
            instance: instance.clone(),
        },
    ];
    let applied =
        apply_composition_commands(&base_composition(), &commands).expect("instantiate command");
    assert_eq!(applied.composition.components.len(), 1);
    assert_eq!(applied.changed_objects.len(), 2);
    assert_eq!(applied.changed_objects[1].kind, "component");
    assert_eq!(applied.changed_objects[1].id, "component-1");

    let error = apply_composition_commands(
        &applied.composition,
        &[CompositionCommand::InstantiateComponent { instance }],
    )
    .expect_err("duplicate component instance must fail");
    assert_eq!(error.code, ErrorCode::AlreadyExists);
}

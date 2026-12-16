use autov_contracts::composition::{
    Canvas, Color, Composition, Layer, LayerContent, LockedProperty, ManualLock, PlacementMode,
    TextLayer, Transform,
};
use autov_contracts::ids::{LayerId, SceneId};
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

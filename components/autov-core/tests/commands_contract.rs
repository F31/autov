use autov_contracts::component::{
    ComponentInstance, ComponentOverrideProperty, ComponentOverrideValue, ComponentSlotValue,
};
use autov_contracts::composition::{
    Canvas, Color, Composition, Layer, LayerContent, LockedProperty, ManualLock, PlacementMode,
    TextLayer, Track, TrackItem, TrackItemSource, TrackKind, Transform, COMPOSITION_SCHEMA_VERSION,
};
use autov_contracts::content::{AssetRef, ContentHash};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{
    AssetId, ComponentInstanceId, LayerId, PackId, SceneId, TrackId, TrackItemId,
};
use autov_contracts::project::CompositionCommand;
use autov_contracts::time::{PlaybackSpeed, RationalTime, TimeInterval};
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

        clip_rect: None,

        overlay_role: None,

        overlay_target: None,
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
        component_instance_id: None,
        slot_name: None,
        subobject_id: None,
        override_property: None,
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
fn legacy_composition_is_rejected_before_command_application() {
    let mut base = base_composition();
    base.schema_version = COMPOSITION_SCHEMA_VERSION - 1;
    let scene_id = SceneId::new("scene-1").expect("scene id");
    let error = apply_composition_commands(
        &base,
        &[CompositionCommand::AddScene {
            scene_id,
            duration: RationalTime::new(1, 1, 1).expect("time"),
        }],
    )
    .expect_err("legacy composition must be rejected");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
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
        style_override: None,
        animation_intent: None,
        manual_override: Default::default(),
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
        style_override: None,
        animation_intent: None,
        manual_override: Default::default(),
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

fn component_instance(scene_id: &SceneId) -> ComponentInstance {
    ComponentInstance {
        instance_id: ComponentInstanceId::new("component-1").expect("component instance"),
        scene_id: scene_id.clone(),
        component_id: "card".to_owned(),
        pack_id: PackId::new("pack-card").expect("pack"),
        pack_version: "1.0.0".to_owned(),
        pack_hash: ContentHash::from_bytes(b"pack-card-v1"),
        stable_subobject_ids: vec!["title".to_owned()],
        slot_values: Default::default(),
        data_ref: None,
        style_override: None,
        animation_intent: None,
        manual_override: Default::default(),
    }
}

fn component_base() -> Composition {
    let scene_id = SceneId::new("scene-1").expect("scene id");
    apply_composition_commands(
        &base_composition(),
        &[
            CompositionCommand::AddScene {
                scene_id: scene_id.clone(),
                duration: RationalTime::new(1, 1, 1).expect("time"),
            },
            CompositionCommand::InstantiateComponent {
                instance: component_instance(&scene_id),
            },
        ],
    )
    .expect("component base")
    .composition
}

#[test]
fn component_slot_and_data_commands_update_the_instance() {
    let base = component_base();
    let instance_id = ComponentInstanceId::new("component-1").expect("component instance");
    let asset = AssetRef {
        asset_id: AssetId::new("dataset-1").expect("asset id"),
        content_hash: ContentHash::from_bytes(b"dataset-v1"),
    };
    let applied = apply_composition_commands(
        &base,
        &[
            CompositionCommand::SetComponentSlot {
                instance_id: instance_id.clone(),
                slot_name: "title".to_owned(),
                value: ComponentSlotValue::Text {
                    text: "Updated".to_owned(),
                },
            },
            CompositionCommand::SetComponentDataRef {
                instance_id: instance_id.clone(),
                data_ref: Some(asset.clone()),
            },
        ],
    )
    .expect("component parameter update");
    let instance = applied
        .composition
        .component(&instance_id)
        .expect("component");
    assert_eq!(
        instance.slot_values.get("title"),
        Some(&ComponentSlotValue::Text {
            text: "Updated".to_owned(),
        })
    );
    assert_eq!(instance.data_ref, Some(asset));
    assert_eq!(applied.changed_objects.len(), 2);
    assert_eq!(applied.changed_objects[0].kind, "component_slot");
    assert_eq!(applied.changed_objects[0].id, "component-1:title");
    assert_eq!(applied.changed_objects[1].kind, "component_data");

    let cleared = apply_composition_commands(
        &applied.composition,
        &[CompositionCommand::SetComponentDataRef {
            instance_id: instance_id.clone(),
            data_ref: None,
        }],
    )
    .expect("clear component data ref");
    assert_eq!(
        cleared
            .composition
            .component(&instance_id)
            .expect("component")
            .data_ref,
        None
    );

    let missing = apply_composition_commands(
        &base,
        &[CompositionCommand::SetComponentSlot {
            instance_id: ComponentInstanceId::new("missing").expect("component instance"),
            slot_name: "title".to_owned(),
            value: ComponentSlotValue::Text {
                text: "x".to_owned(),
            },
        }],
    )
    .expect_err("unknown component instance must fail");
    assert_eq!(missing.code, ErrorCode::NotFound);
}

#[test]
fn component_manual_locks_block_slot_and_data_updates() {
    let base = component_base();
    let instance_id = ComponentInstanceId::new("component-1").expect("component instance");
    let scene_id = SceneId::new("scene-1").expect("scene id");
    let slot_lock = ManualLock {
        scene_id: scene_id.clone(),
        layer_id: None,
        component_instance_id: Some(instance_id.clone()),
        slot_name: Some("title".to_owned()),
        subobject_id: None,
        override_property: None,
        property: LockedProperty::ComponentSlot,
    };
    let data_lock = ManualLock {
        scene_id,
        layer_id: None,
        component_instance_id: Some(instance_id.clone()),
        slot_name: None,
        subobject_id: None,
        override_property: None,
        property: LockedProperty::ComponentData,
    };
    let locked = apply_composition_commands(
        &base,
        &[
            CompositionCommand::AddManualLock {
                lock: slot_lock.clone(),
            },
            CompositionCommand::AddManualLock {
                lock: data_lock.clone(),
            },
        ],
    )
    .expect("component locks");

    let error = apply_composition_commands(
        &locked.composition,
        &[CompositionCommand::SetComponentSlot {
            instance_id: instance_id.clone(),
            slot_name: "title".to_owned(),
            value: ComponentSlotValue::Text {
                text: "Blocked".to_owned(),
            },
        }],
    )
    .expect_err("locked slot must reject updates");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_slot_locked")
    );
    assert!(locked
        .composition
        .component(&instance_id)
        .expect("component")
        .slot_values
        .is_empty());

    let error = apply_composition_commands(
        &locked.composition,
        &[CompositionCommand::SetComponentDataRef {
            instance_id: instance_id.clone(),
            data_ref: Some(AssetRef {
                asset_id: AssetId::new("dataset-1").expect("asset id"),
                content_hash: ContentHash::from_bytes(b"dataset-v1"),
            }),
        }],
    )
    .expect_err("locked data ref must reject updates");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_data_locked")
    );

    let unlocked = apply_composition_commands(
        &locked.composition,
        &[CompositionCommand::RemoveManualLock { lock: slot_lock }],
    )
    .expect("unlock slot");
    let updated = apply_composition_commands(
        &unlocked.composition,
        &[CompositionCommand::SetComponentSlot {
            instance_id,
            slot_name: "title".to_owned(),
            value: ComponentSlotValue::Text {
                text: "Allowed".to_owned(),
            },
        }],
    )
    .expect("unlocked slot update");
    assert_eq!(
        updated.composition.components[0].slot_values.get("title"),
        Some(&ComponentSlotValue::Text {
            text: "Allowed".to_owned(),
        })
    );
}

#[test]
fn component_locks_reject_invalid_targets() {
    let base = component_base();
    let instance_id = ComponentInstanceId::new("component-1").expect("component instance");
    let scene_id = SceneId::new("scene-1").expect("scene id");
    let missing_slot_name = ManualLock {
        scene_id: scene_id.clone(),
        layer_id: None,
        component_instance_id: Some(instance_id.clone()),
        slot_name: None,
        subobject_id: None,
        override_property: None,
        property: LockedProperty::ComponentSlot,
    };
    let error = apply_composition_commands(
        &base,
        &[CompositionCommand::AddManualLock {
            lock: missing_slot_name,
        }],
    )
    .expect_err("slot lock without a name must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let missing_instance = ManualLock {
        scene_id,
        layer_id: None,
        component_instance_id: Some(
            ComponentInstanceId::new("missing").expect("component instance"),
        ),
        slot_name: Some("title".to_owned()),
        subobject_id: None,
        override_property: None,
        property: LockedProperty::ComponentSlot,
    };
    let error = apply_composition_commands(
        &base,
        &[CompositionCommand::AddManualLock {
            lock: missing_instance,
        }],
    )
    .expect_err("lock for unknown component instance must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let native_with_component = ManualLock {
        scene_id: SceneId::new("scene-1").expect("scene id"),
        layer_id: None,
        component_instance_id: Some(instance_id),
        slot_name: None,
        subobject_id: None,
        override_property: None,
        property: LockedProperty::Text,
    };
    let error = apply_composition_commands(
        &base,
        &[CompositionCommand::AddManualLock {
            lock: native_with_component,
        }],
    )
    .expect_err("native lock must not reference a component instance");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

#[test]
fn component_override_commands_set_and_clear_values_and_reject_invalid_usage() {
    let base = component_base();
    let instance_id = ComponentInstanceId::new("component-1").expect("component instance");
    let applied = apply_composition_commands(
        &base,
        &[
            CompositionCommand::SetComponentOverride {
                instance_id: instance_id.clone(),
                subobject_id: "title".to_owned(),
                property: ComponentOverrideProperty::Text,
                value: ComponentOverrideValue::Text {
                    text: "Manual".to_owned(),
                },
            },
            CompositionCommand::SetComponentOverride {
                instance_id: instance_id.clone(),
                subobject_id: "title".to_owned(),
                property: ComponentOverrideProperty::Opacity,
                value: ComponentOverrideValue::Opacity { opacity: 0.5 },
            },
        ],
    )
    .expect("component override commands");
    let manual = applied.composition.components[0]
        .manual_override
        .get("title")
        .expect("title override");
    assert_eq!(manual.text.as_deref(), Some("Manual"));
    assert_eq!(manual.opacity, Some(0.5));
    assert_eq!(applied.changed_objects.len(), 2);
    assert_eq!(applied.changed_objects[0].kind, "component_override");
    assert_eq!(applied.changed_objects[0].id, "component-1:title:text");

    let cleared = apply_composition_commands(
        &applied.composition,
        &[CompositionCommand::ClearComponentOverride {
            instance_id: instance_id.clone(),
            subobject_id: "title".to_owned(),
            property: ComponentOverrideProperty::Text,
        }],
    )
    .expect("clear text override");
    let manual = cleared.composition.components[0]
        .manual_override
        .get("title")
        .expect("remaining opacity override");
    assert!(manual.text.is_none());
    assert_eq!(manual.opacity, Some(0.5));
    let cleared = apply_composition_commands(
        &cleared.composition,
        &[CompositionCommand::ClearComponentOverride {
            instance_id: instance_id.clone(),
            subobject_id: "title".to_owned(),
            property: ComponentOverrideProperty::Opacity,
        }],
    )
    .expect("clear opacity override");
    assert!(cleared.composition.components[0].manual_override.is_empty());

    let missing = apply_composition_commands(
        &base,
        &[CompositionCommand::ClearComponentOverride {
            instance_id: instance_id.clone(),
            subobject_id: "title".to_owned(),
            property: ComponentOverrideProperty::Text,
        }],
    )
    .expect_err("clearing a missing override must fail");
    assert_eq!(missing.code, ErrorCode::NotFound);

    let unknown = apply_composition_commands(
        &base,
        &[CompositionCommand::SetComponentOverride {
            instance_id: instance_id.clone(),
            subobject_id: "missing".to_owned(),
            property: ComponentOverrideProperty::Text,
            value: ComponentOverrideValue::Text {
                text: "x".to_owned(),
            },
        }],
    )
    .expect_err("override on unknown subobject must fail");
    assert_eq!(unknown.code, ErrorCode::NotFound);

    let mismatch = apply_composition_commands(
        &base,
        &[CompositionCommand::SetComponentOverride {
            instance_id,
            subobject_id: "title".to_owned(),
            property: ComponentOverrideProperty::Text,
            value: ComponentOverrideValue::Opacity { opacity: 0.5 },
        }],
    )
    .expect_err("override value must match property");
    assert_eq!(mismatch.code, ErrorCode::ValidationFailed);
    assert_eq!(
        mismatch
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_override_value_mismatch")
    );
}

#[test]
fn component_style_and_animation_intent_commands_set_and_clear() {
    let base = component_base();
    let instance_id = ComponentInstanceId::new("component-1").expect("component instance");
    let applied = apply_composition_commands(
        &base,
        &[
            CompositionCommand::SetComponentStyleOverride {
                instance_id: instance_id.clone(),
                style_id: "dark".to_owned(),
            },
            CompositionCommand::SetComponentAnimationIntent {
                instance_id: instance_id.clone(),
                intent_id: "fade_in".to_owned(),
            },
        ],
    )
    .expect("style and intent commands");
    assert_eq!(
        applied.composition.components[0].style_override.as_deref(),
        Some("dark")
    );
    assert_eq!(
        applied.composition.components[0]
            .animation_intent
            .as_deref(),
        Some("fade_in")
    );
    assert_eq!(applied.changed_objects.len(), 2);
    assert_eq!(applied.changed_objects[0].kind, "component_style");
    assert_eq!(
        applied.changed_objects[1].kind,
        "component_animation_intent"
    );

    let cleared_style = apply_composition_commands(
        &applied.composition,
        &[CompositionCommand::ClearComponentStyleOverride {
            instance_id: instance_id.clone(),
        }],
    )
    .expect("clear style override");
    assert!(cleared_style.composition.components[0]
        .style_override
        .is_none());
    assert_eq!(
        cleared_style.composition.components[0]
            .animation_intent
            .as_deref(),
        Some("fade_in")
    );
    let missing_style = apply_composition_commands(
        &cleared_style.composition,
        &[CompositionCommand::ClearComponentStyleOverride {
            instance_id: instance_id.clone(),
        }],
    )
    .expect_err("clearing a missing style override must fail");
    assert_eq!(missing_style.code, ErrorCode::NotFound);

    let cleared_intent = apply_composition_commands(
        &cleared_style.composition,
        &[CompositionCommand::ClearComponentAnimationIntent { instance_id }],
    )
    .expect("clear animation intent");
    assert!(cleared_intent.composition.components[0]
        .animation_intent
        .is_none());
    let missing_intent = apply_composition_commands(
        &cleared_intent.composition,
        &[CompositionCommand::ClearComponentAnimationIntent {
            instance_id: ComponentInstanceId::new("component-1").expect("component instance"),
        }],
    )
    .expect_err("clearing a missing animation intent must fail");
    assert_eq!(missing_intent.code, ErrorCode::NotFound);
}

#[test]
fn component_override_locks_block_matching_set_and_clear() {
    let base = component_base();
    let instance_id = ComponentInstanceId::new("component-1").expect("component instance");
    let lock = ManualLock {
        scene_id: SceneId::new("scene-1").expect("scene id"),
        layer_id: None,
        component_instance_id: Some(instance_id.clone()),
        slot_name: None,
        subobject_id: Some("title".to_owned()),
        override_property: Some(ComponentOverrideProperty::Text),
        property: LockedProperty::ComponentOverride,
    };
    let locked = apply_composition_commands(
        &base,
        &[CompositionCommand::AddManualLock { lock: lock.clone() }],
    )
    .expect("override lock");

    let set_error = apply_composition_commands(
        &locked.composition,
        &[CompositionCommand::SetComponentOverride {
            instance_id: instance_id.clone(),
            subobject_id: "title".to_owned(),
            property: ComponentOverrideProperty::Text,
            value: ComponentOverrideValue::Text {
                text: "Blocked".to_owned(),
            },
        }],
    )
    .expect_err("locked override property cannot be set");
    assert_eq!(set_error.code, ErrorCode::ValidationFailed);
    assert_eq!(set_error.stage.as_deref(), Some("composition.component"));
    assert_eq!(
        set_error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_override_locked")
    );

    let clear_error = apply_composition_commands(
        &locked.composition,
        &[CompositionCommand::ClearComponentOverride {
            instance_id: instance_id.clone(),
            subobject_id: "title".to_owned(),
            property: ComponentOverrideProperty::Text,
        }],
    )
    .expect_err("locked override property cannot be cleared");
    assert_eq!(clear_error.code, ErrorCode::ValidationFailed);
    assert_eq!(
        clear_error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_override_locked")
    );

    let other_property = apply_composition_commands(
        &locked.composition,
        &[CompositionCommand::SetComponentOverride {
            instance_id: instance_id.clone(),
            subobject_id: "title".to_owned(),
            property: ComponentOverrideProperty::Color,
            value: ComponentOverrideValue::Color {
                color: Color::opaque(1, 2, 3),
            },
        }],
    )
    .expect("lock is scoped to one subobject property");
    assert_eq!(
        other_property.composition.components[0].manual_override["title"].color,
        Some(Color::opaque(1, 2, 3))
    );

    let unlocked = apply_composition_commands(
        &locked.composition,
        &[CompositionCommand::RemoveManualLock { lock }],
    )
    .expect("remove override lock");
    apply_composition_commands(
        &unlocked.composition,
        &[CompositionCommand::SetComponentOverride {
            instance_id,
            subobject_id: "title".to_owned(),
            property: ComponentOverrideProperty::Text,
            value: ComponentOverrideValue::Text {
                text: "Allowed".to_owned(),
            },
        }],
    )
    .expect("unlocked override property can be set");
}

#[test]
fn set_track_item_timing_updates_only_the_selected_track_item() {
    let mut base = base_composition();
    let track_id = TrackId::new("audio-track").expect("track id");
    let item_id = TrackItemId::new("voice-1").expect("track item id");
    base.tracks.push(Track {
        id: track_id.clone(),
        kind: TrackKind::Audio,
        z_order: 1,
        muted: false,
        locked: false,
        items: vec![TrackItem {
            id: item_id.clone(),
            source: TrackItemSource::Asset {
                asset: AssetRef {
                    asset_id: AssetId::new("audio-asset").expect("asset id"),
                    content_hash: ContentHash::from_bytes(b"audio"),
                },
            },
            start: RationalTime::new(1, 1, 1).expect("time"),
            duration: RationalTime::new(2, 1, 1).expect("time"),
            source_range: None,

            speed: Default::default(),
        }],
    });
    let applied = apply_composition_commands(
        &base,
        &[CompositionCommand::SetTrackItemTiming {
            track_id: track_id.clone(),
            item_id: item_id.clone(),
            start: RationalTime::new(3, 1, 1).expect("time"),
            duration: RationalTime::new(4, 1, 1).expect("time"),
        }],
    )
    .expect("timing update applies");
    let item = &applied.composition.tracks[0].items[0];
    assert_eq!(item.start, RationalTime::new(3, 1, 1).expect("time"));
    assert_eq!(item.duration, RationalTime::new(4, 1, 1).expect("time"));
    assert_eq!(item.source_range, None);
    assert_eq!(applied.changed_objects.len(), 1);
    assert_eq!(
        base.tracks[0].items[0].start,
        RationalTime::new(1, 1, 1).expect("time")
    );

    let mut locked = base.clone();
    locked.tracks[0].locked = true;
    let error = apply_composition_commands(
        &locked,
        &[CompositionCommand::SetTrackItemTiming {
            track_id: track_id.clone(),
            item_id: item_id.clone(),
            start: RationalTime::new(0, 1, 1).expect("time"),
            duration: RationalTime::new(1, 1, 1).expect("time"),
        }],
    )
    .expect_err("locked track must reject timing changes");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(
        locked.tracks[0].items[0].start,
        RationalTime::new(1, 1, 1).expect("time")
    );

    let error = apply_composition_commands(
        &base,
        &[CompositionCommand::SetTrackItemTiming {
            track_id,
            item_id,
            start: RationalTime::new(0, 1, 1).expect("time"),
            duration: RationalTime::new(0, 1, 1).expect("time"),
        }],
    )
    .expect_err("zero duration must reject");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

#[test]
fn set_track_item_source_range_sets_and_clears_the_half_open_interval() {
    let mut base = base_composition();
    let track_id = TrackId::new("audio-track").expect("track id");
    let item_id = TrackItemId::new("voice-1").expect("track item id");
    base.tracks.push(Track {
        id: track_id.clone(),
        kind: TrackKind::Audio,
        z_order: 1,
        muted: false,
        locked: false,
        items: vec![TrackItem {
            id: item_id.clone(),
            source: TrackItemSource::Asset {
                asset: AssetRef {
                    asset_id: AssetId::new("audio-asset").expect("asset id"),
                    content_hash: ContentHash::from_bytes(b"audio"),
                },
            },
            start: RationalTime::new(1, 1, 1).expect("time"),
            duration: RationalTime::new(2, 1, 1).expect("time"),
            source_range: None,

            speed: Default::default(),
        }],
    });
    let range = TimeInterval::new(
        RationalTime::new(500, 1, 1000).expect("time"),
        RationalTime::new(2, 1, 1).expect("time"),
    )
    .expect("range");
    let applied = apply_composition_commands(
        &base,
        &[CompositionCommand::SetTrackItemSourceRange {
            track_id: track_id.clone(),
            item_id: item_id.clone(),
            source_range: Some(range),
        }],
    )
    .expect("source range applies");
    assert_eq!(
        applied.composition.tracks[0].items[0].source_range,
        Some(range)
    );
    assert_eq!(
        applied.composition.tracks[0].items[0].duration,
        RationalTime::new(3, 1, 2).expect("time")
    );
    assert_eq!(applied.changed_objects.len(), 1);
    assert_eq!(base.tracks[0].items[0].source_range, None);

    let cleared = apply_composition_commands(
        &applied.composition,
        &[CompositionCommand::SetTrackItemSourceRange {
            track_id: track_id.clone(),
            item_id: item_id.clone(),
            source_range: None,
        }],
    )
    .expect("clear source range");
    assert_eq!(cleared.composition.tracks[0].items[0].source_range, None);

    let mut locked = base.clone();
    locked.tracks[0].locked = true;
    let error = apply_composition_commands(
        &locked,
        &[CompositionCommand::SetTrackItemSourceRange {
            track_id: track_id.clone(),
            item_id: item_id.clone(),
            source_range: Some(range),
        }],
    )
    .expect_err("locked track must reject source range");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let empty = TimeInterval {
        start: RationalTime::new(2, 1, 1).expect("time"),
        end: RationalTime::new(2, 1, 1).expect("time"),
    };
    let error = apply_composition_commands(
        &base,
        &[CompositionCommand::SetTrackItemSourceRange {
            track_id,
            item_id,
            source_range: Some(empty),
        }],
    )
    .expect_err("empty interval must reject");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

#[test]
fn set_track_flags_toggles_mute_and_lock_without_changing_the_items() {
    let mut base = base_composition();
    let track_id = TrackId::new("audio-track").expect("track id");
    base.tracks.push(Track {
        id: track_id.clone(),
        kind: TrackKind::Audio,
        z_order: 1,
        muted: false,
        locked: false,
        items: Vec::new(),
    });
    let applied = apply_composition_commands(
        &base,
        &[CompositionCommand::SetTrackFlags {
            track_id: track_id.clone(),
            muted: true,
            locked: true,
        }],
    )
    .expect("track flags apply");
    let track = &applied.composition.tracks[0];
    assert!(track.muted);
    assert!(track.locked);
    assert!(track.items.is_empty());
    assert_eq!(applied.changed_objects.len(), 1);
    assert!(!base.tracks[0].muted);

    let unlocked = apply_composition_commands(
        &applied.composition,
        &[CompositionCommand::SetTrackFlags {
            track_id: track_id.clone(),
            muted: true,
            locked: false,
        }],
    )
    .expect("a locked track can still be unlocked");
    assert!(unlocked.composition.tracks[0].muted);
    assert!(!unlocked.composition.tracks[0].locked);

    let primary_id = base.primary_scene_track.id.clone();
    let primary = apply_composition_commands(
        &base,
        &[CompositionCommand::SetTrackFlags {
            track_id: primary_id,
            muted: true,
            locked: false,
        }],
    )
    .expect("primary track flags apply");
    assert!(primary.composition.primary_scene_track.muted);
}

#[test]
fn add_and_remove_track_commands_round_trip_and_enforce_identity_and_lock() {
    let base = base_composition();
    let track_id = TrackId::new("caption-track").expect("track id");
    let track = Track {
        id: track_id.clone(),
        kind: TrackKind::Caption,
        z_order: 1,
        muted: false,
        locked: false,
        items: Vec::new(),
    };
    let added = apply_composition_commands(
        &base,
        &[CompositionCommand::AddTrack {
            track: track.clone(),
        }],
    )
    .expect("add track applies");
    assert_eq!(added.composition.tracks.len(), 1);
    assert_eq!(added.composition.tracks[0].id, track_id);
    assert_eq!(added.changed_objects.len(), 1);
    assert_eq!(base.tracks.len(), 0);

    let duplicate = apply_composition_commands(
        &added.composition,
        &[CompositionCommand::AddTrack { track }],
    )
    .expect_err("duplicate track id must reject");
    assert_eq!(duplicate.code, ErrorCode::AlreadyExists);

    let removed = apply_composition_commands(
        &added.composition,
        &[CompositionCommand::RemoveTrack {
            track_id: track_id.clone(),
        }],
    )
    .expect("remove track applies");
    assert!(removed.composition.tracks.is_empty());

    let missing = apply_composition_commands(
        &base,
        &[CompositionCommand::RemoveTrack {
            track_id: track_id.clone(),
        }],
    )
    .expect_err("missing track must reject");
    assert_eq!(missing.code, ErrorCode::NotFound);

    let mut locked = base.clone();
    locked.tracks.push(Track {
        id: track_id.clone(),
        kind: TrackKind::Caption,
        z_order: 1,
        muted: false,
        locked: true,
        items: Vec::new(),
    });
    let error =
        apply_composition_commands(&locked, &[CompositionCommand::RemoveTrack { track_id }])
            .expect_err("locked track must not be removed");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(locked.tracks.len(), 1);
}

#[test]
fn add_track_item_binds_an_asset_to_a_track_and_checks_identity_lock_and_duration() {
    use autov_core::content_refs::command_asset_refs;

    let mut base = base_composition();
    let track_id = TrackId::new("audio-track").expect("track id");
    let item_id = TrackItemId::new("voice-1").expect("track item id");
    let asset = AssetRef {
        asset_id: AssetId::new("audio-asset").expect("asset id"),
        content_hash: ContentHash::from_bytes(b"audio"),
    };
    base.tracks.push(Track {
        id: track_id.clone(),
        kind: TrackKind::Audio,
        z_order: 1,
        muted: false,
        locked: false,
        items: Vec::new(),
    });
    let item = TrackItem {
        id: item_id.clone(),
        source: TrackItemSource::Asset {
            asset: asset.clone(),
        },
        start: RationalTime::new(0, 1, 1).expect("time"),
        duration: RationalTime::new(5, 1, 1).expect("time"),
        source_range: None,

        speed: Default::default(),
    };
    let added = apply_composition_commands(
        &base,
        &[CompositionCommand::AddTrackItem {
            track_id: track_id.clone(),
            item: item.clone(),
        }],
    )
    .expect("add track item applies");
    assert_eq!(added.composition.tracks[0].items.len(), 1);
    assert_eq!(added.composition.tracks[0].items[0].id, item_id);
    assert_eq!(added.composition.tracks[0].items[0].source, item.source);
    assert_eq!(added.changed_objects.len(), 1);
    assert_eq!(base.tracks[0].items.len(), 0);
    assert_eq!(
        command_asset_refs(&[CompositionCommand::AddTrackItem {
            track_id: track_id.clone(),
            item: item.clone(),
        }]),
        vec![asset]
    );

    let duplicate = apply_composition_commands(
        &added.composition,
        &[CompositionCommand::AddTrackItem {
            track_id: track_id.clone(),
            item: item.clone(),
        }],
    )
    .expect_err("duplicate track item must reject");
    assert_eq!(duplicate.code, ErrorCode::AlreadyExists);

    let missing = apply_composition_commands(
        &base,
        &[CompositionCommand::AddTrackItem {
            track_id: TrackId::new("missing-track").expect("track id"),
            item: item.clone(),
        }],
    )
    .expect_err("missing track must reject");
    assert_eq!(missing.code, ErrorCode::NotFound);

    let mut locked = base.clone();
    locked.tracks[0].locked = true;
    let error = apply_composition_commands(
        &locked,
        &[CompositionCommand::AddTrackItem {
            track_id: track_id.clone(),
            item: item.clone(),
        }],
    )
    .expect_err("locked track must reject binding");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let mut zero = item;
    zero.id = TrackItemId::new("zero-1").expect("track item id");
    zero.duration = RationalTime::new(0, 1, 1).expect("time");
    let error = apply_composition_commands(
        &base,
        &[CompositionCommand::AddTrackItem {
            track_id,
            item: zero,
        }],
    )
    .expect_err("zero duration must reject");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

#[test]
fn remove_track_item_removes_only_the_selected_item_and_checks_lock_and_identity() {
    let mut base = base_composition();
    let track_id = TrackId::new("audio-track").expect("track id");
    let item_id = TrackItemId::new("voice-1").expect("track item id");
    base.tracks.push(Track {
        id: track_id.clone(),
        kind: TrackKind::Audio,
        z_order: 1,
        muted: false,
        locked: false,
        items: vec![TrackItem {
            id: item_id.clone(),
            source: TrackItemSource::Asset {
                asset: AssetRef {
                    asset_id: AssetId::new("audio-asset").expect("asset id"),
                    content_hash: ContentHash::from_bytes(b"audio"),
                },
            },
            start: RationalTime::new(0, 1, 1).expect("time"),
            duration: RationalTime::new(2, 1, 1).expect("time"),
            source_range: None,

            speed: Default::default(),
        }],
    });
    let removed = apply_composition_commands(
        &base,
        &[CompositionCommand::RemoveTrackItem {
            track_id: track_id.clone(),
            item_id: item_id.clone(),
        }],
    )
    .expect("remove track item applies");
    assert!(removed.composition.tracks[0].items.is_empty());
    assert_eq!(removed.changed_objects.len(), 1);
    assert_eq!(base.tracks[0].items.len(), 1);

    let missing_item = apply_composition_commands(
        &base,
        &[CompositionCommand::RemoveTrackItem {
            track_id: track_id.clone(),
            item_id: TrackItemId::new("missing-item").expect("track item id"),
        }],
    )
    .expect_err("missing item must reject");
    assert_eq!(missing_item.code, ErrorCode::NotFound);

    let missing_track = apply_composition_commands(
        &base,
        &[CompositionCommand::RemoveTrackItem {
            track_id: TrackId::new("missing-track").expect("track id"),
            item_id: item_id.clone(),
        }],
    )
    .expect_err("missing track must reject");
    assert_eq!(missing_track.code, ErrorCode::NotFound);

    let mut locked = base.clone();
    locked.tracks[0].locked = true;
    let error = apply_composition_commands(
        &locked,
        &[CompositionCommand::RemoveTrackItem { track_id, item_id }],
    )
    .expect_err("locked track must reject removal");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(locked.tracks[0].items.len(), 1);
}

#[test]
fn remove_component_instance_round_trips_and_rejects_missing_or_locked_instances() {
    let scene_id = SceneId::new("scene-1").expect("scene id");
    let base = apply_composition_commands(
        &base_composition(),
        &[CompositionCommand::AddScene {
            scene_id: scene_id.clone(),
            duration: RationalTime::new(1, 1, 1).expect("time"),
        }],
    )
    .expect("base scene")
    .composition;
    let instance_id = ComponentInstanceId::new("component-1").expect("instance id");
    let instance = ComponentInstance {
        instance_id: instance_id.clone(),
        scene_id: scene_id.clone(),
        component_id: "card".to_owned(),
        pack_id: PackId::new("pack-card").expect("pack"),
        pack_version: "1".to_owned(),
        pack_hash: ContentHash::from_bytes(b"pack-card-v1"),
        stable_subobject_ids: vec!["title".to_owned()],
        slot_values: Default::default(),
        data_ref: None,
        style_override: None,
        animation_intent: None,
        manual_override: Default::default(),
    };
    let instantiated = apply_composition_commands(
        &base,
        &[CompositionCommand::InstantiateComponent {
            instance: instance.clone(),
        }],
    )
    .expect("instantiate");
    assert_eq!(instantiated.composition.components.len(), 1);

    let removed = apply_composition_commands(
        &instantiated.composition,
        &[CompositionCommand::RemoveComponentInstance {
            instance_id: instance_id.clone(),
        }],
    )
    .expect("remove component instance");
    assert!(removed.composition.components.is_empty());
    assert_eq!(instantiated.composition.components.len(), 1);

    let missing = apply_composition_commands(
        &base,
        &[CompositionCommand::RemoveComponentInstance {
            instance_id: instance_id.clone(),
        }],
    )
    .expect_err("missing instance must reject");
    assert_eq!(missing.code, ErrorCode::NotFound);

    let mut locked = instantiated.composition.clone();
    locked.manual_locks.push(ManualLock {
        scene_id,
        layer_id: None,
        component_instance_id: Some(instance_id.clone()),
        slot_name: None,
        subobject_id: None,
        override_property: None,
        property: LockedProperty::Transform,
    });
    let error = apply_composition_commands(
        &locked,
        &[CompositionCommand::RemoveComponentInstance { instance_id }],
    )
    .expect_err("locked instance must reject");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(locked.components.len(), 1);
}

#[test]
fn baseline_rejects_legacy_scene_placement_fields() {
    let scene_id = SceneId::new("scene-1").expect("scene id");
    let mut composition = apply_composition_commands(
        &base_composition(),
        &[CompositionCommand::AddScene {
            scene_id,
            duration: RationalTime::new(1, 1, 1).expect("time"),
        }],
    )
    .expect("add scene")
    .composition;
    let mut value = serde_json::to_value(&composition).expect("composition json");
    value["scenes"][0]["placement_mode"] = serde_json::json!("sequential");
    let error = serde_json::from_value::<Composition>(value)
        .expect_err("legacy Scene.placement_mode must be rejected");
    assert!(
        error.to_string().contains("placement_mode") || error.to_string().contains("unknown field"),
        "unexpected legacy field error: {error}"
    );
    // The canonical path still projects through the primary tagged placement.
    composition = apply_composition_commands(
        &composition,
        &[CompositionCommand::SetPrimaryPlacement {
            placement: PlacementMode::Sequential {
                ordered_refs: vec![SceneId::new("scene-1").expect("scene id")],
                constraints: Vec::new(),
            },
        }],
    )
    .expect("canonical placement")
    .composition;
    assert!(
        composition
            .resolve_primary_timeline()
            .expect("timeline")
            .total_duration
            .ticks
            > 0
    );
}

#[test]
fn set_track_item_speed_recomputes_duration_and_checks_source_range(
) -> autov_contracts::error::CoreResult<()> {
    let mut base = base_composition();
    let track_id = TrackId::new("audio-track")?;
    let item_id = TrackItemId::new("voice-1")?;
    let range = TimeInterval::new(RationalTime::new(0, 1, 1)?, RationalTime::new(4, 1, 1)?)?;
    base.tracks.push(Track {
        id: track_id.clone(),
        kind: TrackKind::Audio,
        z_order: 1,
        muted: false,
        locked: false,
        items: vec![TrackItem {
            id: item_id.clone(),
            source: TrackItemSource::Asset {
                asset: AssetRef {
                    asset_id: AssetId::new("audio-asset")?,
                    content_hash: ContentHash::from_bytes(b"audio"),
                },
            },
            start: RationalTime::new(0, 1, 1)?,
            duration: RationalTime::new(4, 1, 1)?,
            source_range: Some(range),
            speed: PlaybackSpeed::default(),
        }],
    });
    let speed_up = apply_composition_commands(
        &base,
        &[CompositionCommand::SetTrackItemSpeed {
            track_id: track_id.clone(),
            item_id: item_id.clone(),
            speed: PlaybackSpeed::new(2, 1)?,
        }],
    )?;
    assert_eq!(
        speed_up.composition.tracks[0].items[0].speed,
        PlaybackSpeed::new(2, 1)?
    );
    assert_eq!(
        speed_up.composition.tracks[0].items[0].duration,
        RationalTime::new(2, 1, 1)?
    );
    let slow = apply_composition_commands(
        &speed_up.composition,
        &[CompositionCommand::SetTrackItemSpeed {
            track_id: track_id.clone(),
            item_id: item_id.clone(),
            speed: PlaybackSpeed::new(1, 2)?,
        }],
    )?;
    assert_eq!(
        slow.composition.tracks[0].items[0].duration,
        RationalTime::new(8, 1, 1)?
    );

    let mut no_range = base.clone();
    no_range.tracks[0].items[0].source_range = None;
    let error = apply_composition_commands(
        &no_range,
        &[CompositionCommand::SetTrackItemSpeed {
            track_id: track_id.clone(),
            item_id: item_id.clone(),
            speed: PlaybackSpeed::new(2, 1)?,
        }],
    )
    .expect_err("speed needs source range");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let mut locked = base.clone();
    locked.tracks[0].locked = true;
    let error = apply_composition_commands(
        &locked,
        &[CompositionCommand::SetTrackItemSpeed {
            track_id,
            item_id,
            speed: PlaybackSpeed::new(2, 1)?,
        }],
    )
    .expect_err("locked track must reject speed");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let error = apply_composition_commands(
        &base,
        &[CompositionCommand::SetTrackItemSourceRange {
            track_id: base.tracks[0].id.clone(),
            item_id: base.tracks[0].items[0].id.clone(),
            source_range: None,
        }],
    );
    assert!(error.is_ok(), "1x item may clear source range");
    Ok(())
}

#[test]
fn cue_binding_commands_validate_scene_animation_and_remove(
) -> autov_contracts::error::CoreResult<()> {
    use autov_contracts::composition::{Animation, AnimationProperty, Keyframe};
    use autov_contracts::ids::{AnimationId, CueId};
    use autov_contracts::time_model::CueTimeBinding;

    let scene_id = SceneId::new("scene-cue")?;
    let layer_id = LayerId::new("cue-layer")?;
    let animation_id = AnimationId::new("cue-animation")?;
    let base = base_composition();
    let commands = vec![
        CompositionCommand::AddScene {
            scene_id: scene_id.clone(),
            duration: RationalTime::new(1, 1, 1)?,
        },
        CompositionCommand::AddLayer {
            scene_id: scene_id.clone(),
            layer: text_layer("cue-layer"),
        },
        CompositionCommand::AddAnimation {
            scene_id: scene_id.clone(),
            animation: Animation {
                id: animation_id.clone(),
                target_id: layer_id,
                property: AnimationProperty::Opacity,
                keyframes: vec![
                    Keyframe {
                        time: RationalTime::new(0, 1, 1)?,
                        value: 0.0,
                    },
                    Keyframe {
                        time: RationalTime::new(1, 1, 1)?,
                        value: 1.0,
                    },
                ],
            },
        },
        CompositionCommand::SetPrimaryPlacement {
            placement: PlacementMode::Sequential {
                ordered_refs: vec![scene_id.clone()],
                constraints: Vec::new(),
            },
        },
        CompositionCommand::SetCueBinding {
            binding: CueTimeBinding {
                binding_id: "cue-bind".to_owned(),
                scene_id: scene_id.clone(),
                cue_id: CueId::new("cue-1")?,
                target_id: animation_id.clone(),
                offset: RationalTime::new(0, 1, 1)?,
                locked_absolute: None,
            },
        },
    ];
    let applied = apply_composition_commands(&base, &commands)?;
    assert_eq!(applied.composition.cue_bindings.len(), 1);
    assert_eq!(applied.composition.cue_bindings[0].binding_id, "cue-bind");
    let removed = apply_composition_commands(
        &applied.composition,
        &[CompositionCommand::RemoveCueBinding {
            binding_id: "cue-bind".to_owned(),
        }],
    )?;
    assert!(removed.composition.cue_bindings.is_empty());

    let mut unknown_scene = applied.composition.clone();
    unknown_scene.cue_bindings[0].scene_id = SceneId::new("missing-scene")?;
    assert!(unknown_scene.validate().is_err());
    let mut unknown_animation = applied.composition.clone();
    unknown_animation.cue_bindings[0].target_id = AnimationId::new("missing-animation")?;
    assert!(unknown_animation.validate().is_err());
    Ok(())
}

#[test]
fn set_layer_clip_rect_validates_clears_and_preserves_content(
) -> autov_contracts::error::CoreResult<()> {
    use autov_contracts::overlay::NormalizedRect;
    let scene_id = SceneId::new("scene-clip")?;
    let base = base_composition();
    let clip = NormalizedRect {
        x: 0.25,
        y: 0.25,
        width: 0.5,
        height: 0.5,
    };
    let setup = apply_composition_commands(
        &base,
        &[
            CompositionCommand::AddScene {
                scene_id: scene_id.clone(),
                duration: RationalTime::new(1, 1, 1)?,
            },
            CompositionCommand::AddLayer {
                scene_id: scene_id.clone(),
                layer: text_layer("clip-layer"),
            },
            CompositionCommand::SetPrimaryPlacement {
                placement: PlacementMode::Sequential {
                    ordered_refs: vec![scene_id.clone()],
                    constraints: Vec::new(),
                },
            },
            CompositionCommand::SetLayerClipRect {
                scene_id: scene_id.clone(),
                layer_id: LayerId::new("clip-layer")?,
                clip_rect: Some(clip),
            },
        ],
    )?;
    let layer = &setup.composition.scenes[0].layers[0];
    assert_eq!(layer.clip_rect, Some(clip));
    assert_eq!(layer.content, text_layer("clip-layer").content);
    assert!(base.scenes.is_empty());

    let cleared = apply_composition_commands(
        &setup.composition,
        &[CompositionCommand::SetLayerClipRect {
            scene_id: scene_id.clone(),
            layer_id: LayerId::new("clip-layer")?,
            clip_rect: None,
        }],
    )?;
    assert!(cleared.composition.scenes[0].layers[0].clip_rect.is_none());

    let invalid = apply_composition_commands(
        &setup.composition,
        &[CompositionCommand::SetLayerClipRect {
            scene_id,
            layer_id: LayerId::new("clip-layer")?,
            clip_rect: Some(NormalizedRect {
                x: 0.9,
                y: 0.1,
                width: 0.2,
                height: 0.2,
            }),
        }],
    )
    .expect_err("clip outside unit canvas must fail");
    assert_eq!(invalid.code, ErrorCode::ValidationFailed);
    Ok(())
}

#[test]
fn add_overlay_marks_role_reports_non_source_edit_and_round_trips(
) -> autov_contracts::error::CoreResult<()> {
    use autov_contracts::overlay::{overlay_edit_report, OverlayRole, OverlayTarget};
    let scene_id = SceneId::new("scene-overlay")?;
    let layer_id = LayerId::new("overlay-title")?;
    let base = base_composition();
    let setup = apply_composition_commands(
        &base,
        &[
            CompositionCommand::AddScene {
                scene_id: scene_id.clone(),
                duration: RationalTime::new(1, 1, 1)?,
            },
            CompositionCommand::AddLayer {
                scene_id: scene_id.clone(),
                layer: text_layer("base-title"),
            },
            CompositionCommand::SetPrimaryPlacement {
                placement: PlacementMode::Sequential {
                    ordered_refs: vec![scene_id.clone()],
                    constraints: Vec::new(),
                },
            },
        ],
    )?;
    let mut overlay = text_layer("overlay-title");
    overlay.overlay_role = Some(OverlayRole::Text);
    let before_layer = setup.composition.scenes[0].layers[0].clone();
    let role_set = apply_composition_commands(
        &setup.composition,
        &[CompositionCommand::SetLayerOverlayRole {
            scene_id: scene_id.clone(),
            layer_id: LayerId::new("base-title")?,
            overlay_role: Some(OverlayRole::Highlight),
        }],
    )?;
    assert_eq!(
        role_set.composition.scenes[0].layers[0].overlay_role,
        Some(OverlayRole::Highlight)
    );
    assert_eq!(setup.composition.scenes[0].layers[0].overlay_role, None);
    let added = apply_composition_commands(
        &setup.composition,
        &[CompositionCommand::AddOverlay {
            scene_id: scene_id.clone(),
            overlay,
        }],
    )?;
    assert_eq!(added.composition.scenes[0].layers[0], before_layer);
    let report = overlay_edit_report(&added.composition, &scene_id, &layer_id)?;
    assert_eq!(report.role, OverlayRole::Text);
    assert!(report.source_unchanged);
    assert_eq!(report.note, "覆盖编辑非源对象恢复");
    let source_asset = AssetRef {
        asset_id: AssetId::new("source-image")?,
        content_hash: ContentHash::from_bytes(b"source-image"),
    };
    let bound = apply_composition_commands(
        &added.composition,
        &[CompositionCommand::SetOverlayTarget {
            scene_id: scene_id.clone(),
            layer_id: layer_id.clone(),
            target: Some(OverlayTarget::Image {
                asset: source_asset.clone(),
            }),
        }],
    )?;
    let bound_report = overlay_edit_report(&bound.composition, &scene_id, &layer_id)?;
    assert_eq!(
        bound_report.target,
        Some(OverlayTarget::Image {
            asset: source_asset.clone()
        })
    );
    assert_eq!(
        bound_report.source_hash,
        Some(source_asset.content_hash.clone())
    );
    let mut image_source = added.composition.clone();
    image_source.scenes[0].layers[0].content = autov_contracts::composition::LayerContent::Image(
        autov_contracts::composition::ImageLayer {
            asset: source_asset.clone(),
            width: 20.0,
            height: 20.0,
        },
    );
    let layer_target = apply_composition_commands(
        &image_source,
        &[CompositionCommand::SetOverlayTarget {
            scene_id: scene_id.clone(),
            layer_id: layer_id.clone(),
            target: Some(OverlayTarget::Layer {
                layer_id: LayerId::new("base-title")?,
            }),
        }],
    )?;
    let layer_report = overlay_edit_report(&layer_target.composition, &scene_id, &layer_id)?;
    assert_eq!(
        layer_report.source_hash,
        Some(source_asset.content_hash.clone())
    );
    assert_eq!(
        layer_target.composition.scenes[0].layers[0].content,
        image_source.scenes[0].layers[0].content
    );
    let video_frame = OverlayTarget::VideoFrame {
        asset: source_asset.clone(),
        frame_index: 12,
    };
    let framed = apply_composition_commands(
        &bound.composition,
        &[CompositionCommand::SetOverlayTarget {
            scene_id: scene_id.clone(),
            layer_id: layer_id.clone(),
            target: Some(video_frame.clone()),
        }],
    )?;
    assert_eq!(
        overlay_edit_report(&framed.composition, &scene_id, &layer_id)?.target,
        Some(video_frame)
    );
    let missing_target = apply_composition_commands(
        &added.composition,
        &[CompositionCommand::SetOverlayTarget {
            scene_id: scene_id.clone(),
            layer_id: layer_id.clone(),
            target: Some(OverlayTarget::Layer {
                layer_id: LayerId::new("missing-source")?,
            }),
        }],
    )
    .expect_err("missing overlay target layer must fail validation");
    assert_eq!(missing_target.code, ErrorCode::ValidationFailed);
    let highlight = apply_composition_commands(
        &setup.composition,
        &[CompositionCommand::AddOverlayRect {
            scene_id: scene_id.clone(),
            layer_id: LayerId::new("highlight-1")?,
            role: OverlayRole::Highlight,
            transform: Transform {
                x: 5.0,
                y: 6.0,
                ..Transform::default()
            },
            width: 100.0,
            height: 20.0,
            color: Color::opaque(255, 220, 0),
            corner_radius: 4.0,
        }],
    )?;
    let highlight_layer = &highlight.composition.scenes[0].layers[1];
    assert_eq!(highlight_layer.overlay_role, Some(OverlayRole::Highlight));
    assert!(matches!(
        &highlight_layer.content,
        LayerContent::Rect(rect) if rect.width == 100.0 && rect.height == 20.0
    ));
    let invalid_rect = apply_composition_commands(
        &setup.composition,
        &[CompositionCommand::AddOverlayRect {
            scene_id: scene_id.clone(),
            layer_id: LayerId::new("bad-rect")?,
            role: OverlayRole::Text,
            transform: Transform::default(),
            width: 1.0,
            height: 1.0,
            color: Color::opaque(0, 0, 0),
            corner_radius: 0.0,
        }],
    )
    .expect_err("AddOverlayRect only supports mask and highlight");
    assert_eq!(invalid_rect.code, ErrorCode::ValidationFailed);
    let magnify_clip = autov_contracts::overlay::NormalizedRect {
        x: 0.2,
        y: 0.2,
        width: 0.6,
        height: 0.6,
    };
    let animated = apply_composition_commands(
        &setup.composition,
        &[CompositionCommand::AddAnimation {
            scene_id: scene_id.clone(),
            animation: autov_contracts::composition::Animation {
                id: autov_contracts::ids::AnimationId::new("source-scale")?,
                target_id: LayerId::new("base-title")?,
                property: autov_contracts::composition::AnimationProperty::ScaleX,
                keyframes: vec![
                    autov_contracts::composition::Keyframe {
                        time: RationalTime::new(0, 1, 1)?,
                        value: 1.0,
                    },
                    autov_contracts::composition::Keyframe {
                        time: RationalTime::new(1, 1, 1)?,
                        value: 2.0,
                    },
                ],
            },
        }],
    )?;
    let magnified = apply_composition_commands(
        &animated.composition,
        &[CompositionCommand::AddOverlayMagnify {
            scene_id: scene_id.clone(),
            source_layer_id: LayerId::new("base-title")?,
            layer_id: LayerId::new("magnify-1")?,
            scale: 2.0,
            clip_rect: Some(magnify_clip),
        }],
    )?;
    let source_layer = &magnified.composition.scenes[0].layers[0];
    let magnify_layer = &magnified.composition.scenes[0].layers[1];
    assert_eq!(source_layer, &before_layer);
    assert_eq!(magnify_layer.overlay_role, Some(OverlayRole::Magnify));
    assert_eq!(magnify_layer.content, source_layer.content);
    assert_eq!(magnify_layer.clip_rect, Some(magnify_clip));
    assert_eq!(
        magnify_layer.transform.scale_x,
        source_layer.transform.scale_x * 2.0
    );
    assert_eq!(
        magnify_layer.transform.scale_y,
        source_layer.transform.scale_y * 2.0
    );
    assert_eq!(magnify_layer.opacity, source_layer.opacity);
    let magnify_animations: Vec<_> = magnified.composition.scenes[0]
        .animations
        .iter()
        .filter(|animation| animation.target_id == LayerId::new("magnify-1").expect("id"))
        .collect();
    assert_eq!(magnify_animations.len(), 1);
    assert_eq!(
        magnify_animations[0].property,
        autov_contracts::composition::AnimationProperty::ScaleX
    );
    assert_eq!(
        magnify_animations[0]
            .keyframes
            .iter()
            .map(|keyframe| keyframe.value)
            .collect::<Vec<_>>(),
        vec![2.0, 4.0]
    );
    assert_eq!(magnified.composition.scenes[0].animations.len(), 2);
    let invalid_magnify = apply_composition_commands(
        &setup.composition,
        &[CompositionCommand::AddOverlayMagnify {
            scene_id: scene_id.clone(),
            source_layer_id: LayerId::new("base-title")?,
            layer_id: LayerId::new("magnify-bad")?,
            scale: 0.0,
            clip_rect: None,
        }],
    )
    .expect_err("zero magnify scale must fail");
    assert_eq!(invalid_magnify.code, ErrorCode::ValidationFailed);

    let moved = apply_composition_commands(
        &added.composition,
        &[
            CompositionCommand::SetLayerTransform {
                scene_id: scene_id.clone(),
                layer_id: layer_id.clone(),
                transform: Transform {
                    x: 12.0,
                    ..Transform::default()
                },
            },
            CompositionCommand::SetLayerClipRect {
                scene_id: scene_id.clone(),
                layer_id: layer_id.clone(),
                clip_rect: Some(autov_contracts::overlay::NormalizedRect {
                    x: 0.1,
                    y: 0.1,
                    width: 0.8,
                    height: 0.8,
                }),
            },
        ],
    )?;
    let serialized =
        serde_json::to_string(&moved.composition).expect("serialize overlay composition");
    let reopened: Composition =
        serde_json::from_str(&serialized).expect("deserialize overlay composition");
    assert_eq!(reopened, moved.composition);
    assert!(reopened.validate().is_ok());
    assert_eq!(reopened.scenes[0].layers[0], before_layer);

    let removed = apply_composition_commands(
        &moved.composition,
        &[CompositionCommand::RemoveLayer { scene_id, layer_id }],
    )?;
    assert_eq!(removed.composition.scenes[0].layers.len(), 1);
    assert_eq!(removed.composition.scenes[0].layers[0], before_layer);
    Ok(())
}

use autov_contracts::component::{
    ComponentInstance, ComponentManualOverride, ComponentOverrideProperty, ComponentSlotValue,
    MAX_COMPONENT_SLOT_TEXT_BYTES,
};
use autov_contracts::composition::{
    Canvas, Color, Composition, DurationSpec, LockedProperty, ManualLock, PlacementMode,
    PrimarySceneTrack, Scene, SequenceConstraint, Track, TrackItem, TrackItemSource, TrackKind,
    Transform, COMPOSITION_SCHEMA_VERSION, LEGACY_COMPOSITION_SCHEMA_VERSION,
    LEGACY_COMPOSITION_SCHEMA_VERSION_V2, LEGACY_COMPOSITION_SCHEMA_VERSION_V3,
    LEGACY_COMPOSITION_SCHEMA_VERSION_V4, LEGACY_COMPOSITION_SCHEMA_VERSION_V5,
    LEGACY_COMPOSITION_SCHEMA_VERSION_V6,
};
use autov_contracts::content::{AssetRef, ContentHash};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{AssetId, ComponentInstanceId, PackId, SceneId, TrackId, TrackItemId};
use autov_contracts::illustration::IllustrationKind;
use autov_contracts::time::{compare_time, RationalTime, TimeInterval};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fs;

#[test]
fn legacy_scene_order_and_placement_mode_are_rejected() {
    let fixture = fs::read_to_string("tests/fixtures/legacy_scene_order.json")
        .expect("legacy fixture must exist");
    let result: Result<Composition, _> = serde_json::from_str(&fixture);
    assert!(
        result.is_err(),
        "Scene.order/placement_mode must not be silently accepted"
    );
}

#[test]
fn free_composition_resolves_absolute_placements() {
    let fixture = fs::read_to_string("tests/fixtures/valid_free_composition.json")
        .expect("free fixture must exist");
    let composition: Composition = serde_json::from_str(&fixture).expect("valid composition");
    composition.validate().expect("composition invariants");
    assert!(matches!(
        composition.primary_scene_track.placement,
        PlacementMode::Free { .. }
    ));
    let timeline = composition
        .resolve_primary_timeline()
        .expect("resolved timeline");
    assert_eq!(timeline.placements.len(), 2);
    assert_eq!(timeline.placements[0].scene_id.as_str(), "scene-a");
    assert_eq!(timeline.placements[1].scene_id.as_str(), "scene-b");
    assert_eq!(timeline.total_duration.ticks, 2);
}

fn scene(id: &str, seconds: i64) -> Scene {
    Scene {
        id: SceneId::new(id).expect("scene id"),
        duration: DurationSpec::fixed(RationalTime::new(seconds, 1, 1).expect("time"))
            .expect("fixed duration"),
        layers: Vec::new(),
        animations: Vec::new(),
    }
}

#[test]
fn sequential_placement_and_gap_formula_are_exact() {
    let mut composition =
        Composition::empty(Canvas::new(640, 360, Color::opaque(0, 0, 0)).expect("canvas"))
            .expect("composition");
    let first = SceneId::new("scene-a").expect("id");
    let second = SceneId::new("scene-b").expect("id");
    composition.scenes = vec![scene("scene-a", 1), scene("scene-b", 2)];
    composition.primary_scene_track = PrimarySceneTrack {
        id: TrackId::new("primary").expect("track"),
        muted: false,
        locked: false,
        placement: PlacementMode::Sequential {
            ordered_refs: vec![first.clone(), second.clone()],
            constraints: vec![SequenceConstraint::Gap {
                after_scene: first,
                duration: RationalTime::new(1, 1, 2).expect("gap"),
            }],
        },
    };
    composition
        .validate()
        .expect("valid sequential composition");
    let timeline = composition.resolve_primary_timeline().expect("timeline");
    assert_eq!(timeline.placements.len(), 2);
    assert_eq!(
        compare_time(
            timeline.placements[1].start,
            RationalTime::new(3, 1, 2).expect("1.5s")
        )
        .expect("compare"),
        Ordering::Equal
    );
    assert_eq!(
        compare_time(
            timeline.total_duration,
            RationalTime::new(7, 1, 2).expect("3.5s")
        )
        .expect("compare"),
        Ordering::Equal
    );
    assert_eq!(timeline.placements[1].scene_id, second);
}

#[test]
fn track_item_source_range_is_validated_as_a_half_open_interval() {
    let mut composition =
        Composition::empty(Canvas::new(640, 360, Color::opaque(0, 0, 0)).expect("canvas"))
            .expect("composition");
    let scene_id = SceneId::new("scene-a").expect("id");
    composition.scenes = vec![scene("scene-a", 1)];
    composition.primary_scene_track.placement = PlacementMode::Sequential {
        ordered_refs: vec![scene_id.clone()],
        constraints: Vec::new(),
    };
    let item_id = TrackItemId::new("item-a").expect("item");
    composition.tracks = vec![Track {
        id: TrackId::new("overlay").expect("track"),
        kind: TrackKind::Overlay,
        z_order: 1,
        muted: false,
        locked: false,
        items: vec![TrackItem {
            id: item_id.clone(),
            source: TrackItemSource::Scene {
                scene_id: scene_id.clone(),
            },
            start: RationalTime::new(0, 1, 1).expect("start"),
            duration: RationalTime::new(1, 1, 1).expect("duration"),
            source_range: Some(TimeInterval {
                start: RationalTime::new(1, 1, 1).expect("start"),
                end: RationalTime::new(1, 1, 1).expect("end"),
            }),
        }],
    }];
    assert!(composition.validate().is_err());
    composition.tracks[0].items[0].id = item_id;
    composition.tracks[0].items[0].source_range = Some(TimeInterval {
        start: RationalTime::new(0, 1, 1).expect("start"),
        end: RationalTime::new(1, 1, 1).expect("end"),
    });
    composition.validate().expect("valid source range");
}

fn component_instance(instance_id: &str) -> ComponentInstance {
    ComponentInstance {
        instance_id: ComponentInstanceId::new(instance_id).expect("instance id"),
        scene_id: SceneId::new("scene-a").expect("scene id"),
        component_id: "card".to_owned(),
        pack_id: PackId::new("pack-card").expect("pack id"),
        pack_version: "1".to_owned(),
        pack_hash: ContentHash::from_bytes(b"pack-card-v1"),
        stable_subobject_ids: vec!["title".to_owned(), "body".to_owned()],
        slot_values: BTreeMap::from([(
            "title".to_owned(),
            ComponentSlotValue::Text {
                text: "GPU".to_owned(),
            },
        )]),
        data_ref: Some(AssetRef {
            asset_id: AssetId::new("dataset-1").expect("asset id"),
            content_hash: ContentHash::from_bytes(b"dataset-snapshot"),
        }),
        style_override: None,
        animation_intent: None,
        manual_override: BTreeMap::new(),
    }
}

#[test]
fn legacy_v1_composition_is_readable_and_migrates_losslessly() {
    let fixture = fs::read_to_string("tests/fixtures/legacy_v1_composition.json")
        .expect("legacy fixture must exist");
    let legacy: Composition = serde_json::from_str(&fixture).expect("legacy composition");
    assert_eq!(legacy.schema_version, LEGACY_COMPOSITION_SCHEMA_VERSION);
    legacy.validate().expect("legacy snapshot remains readable");

    let migrated = legacy
        .clone()
        .migrate_to_current()
        .expect("v1 migrates to current");
    assert_eq!(migrated.schema_version, COMPOSITION_SCHEMA_VERSION);
    assert!(migrated.components.is_empty());
    assert_eq!(migrated.scenes, legacy.scenes);
    migrated.validate().expect("migrated snapshot is valid");
}

#[test]
fn legacy_v2_composition_with_components_migrates_losslessly() {
    let fixture = fs::read_to_string("tests/fixtures/legacy_v2_composition.json")
        .expect("legacy v2 fixture must exist");
    let legacy: Composition = serde_json::from_str(&fixture).expect("legacy v2 composition");
    assert_eq!(legacy.schema_version, LEGACY_COMPOSITION_SCHEMA_VERSION_V2);
    legacy
        .validate()
        .expect("legacy v2 snapshot remains readable");
    assert_eq!(legacy.components.len(), 1);

    let migrated = legacy
        .clone()
        .migrate_to_current()
        .expect("v2 with components migrates to current");
    assert_eq!(migrated.schema_version, COMPOSITION_SCHEMA_VERSION);
    assert_eq!(migrated.components, legacy.components);
    migrated.validate().expect("migrated v2 snapshot is valid");
}

#[test]
fn component_instances_are_validated_in_the_composition() {
    let mut composition =
        Composition::empty(Canvas::new(640, 360, Color::opaque(0, 0, 0)).expect("canvas"))
            .expect("composition");
    composition.scenes = vec![scene("scene-a", 1)];
    composition.primary_scene_track.placement = PlacementMode::Sequential {
        ordered_refs: vec![SceneId::new("scene-a").expect("scene id")],
        constraints: Vec::new(),
    };
    let instance = component_instance("component-1");
    composition.components.push(instance.clone());
    composition
        .validate()
        .expect("component instance in an existing scene");
    let encoded = serde_json::to_string(&composition).expect("serialize composition");
    let decoded: Composition =
        serde_json::from_str(&encoded).expect("deserialize composition with component");
    assert_eq!(decoded, composition);
    assert_eq!(
        composition
            .component(&instance.instance_id)
            .expect("component lookup")
            .component_id,
        "card"
    );

    let mut duplicate_instance = composition.clone();
    duplicate_instance.components.push(instance.clone());
    let error = duplicate_instance
        .validate()
        .expect_err("duplicate instance id must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let mut duplicate_subobject = composition.clone();
    duplicate_subobject.components[0]
        .stable_subobject_ids
        .push("title".to_owned());
    let error = duplicate_subobject
        .validate()
        .expect_err("duplicate stable subobject must fail");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("duplicate_stable_subobject"))
    );

    let mut missing_scene = composition;
    missing_scene.components[0].scene_id = SceneId::new("scene-missing").expect("scene id");
    let error = missing_scene
        .validate()
        .expect_err("component instance with unknown scene must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

#[test]
fn component_slot_values_are_typed_and_bounded() {
    let mut composition =
        Composition::empty(Canvas::new(640, 360, Color::opaque(0, 0, 0)).expect("canvas"))
            .expect("composition");
    composition.scenes = vec![scene("scene-a", 1)];
    composition.primary_scene_track.placement = PlacementMode::Sequential {
        ordered_refs: vec![SceneId::new("scene-a").expect("scene id")],
        constraints: Vec::new(),
    };
    composition
        .components
        .push(component_instance("component-1"));

    let mut non_finite = composition.clone();
    non_finite.components[0].slot_values.insert(
        "title".to_owned(),
        ComponentSlotValue::Number { value: f64::NAN },
    );
    let error = non_finite
        .validate()
        .expect_err("non-finite slot number must fail");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("slot_number_not_finite"))
    );

    let mut too_long = composition;
    too_long.components[0].slot_values.insert(
        "body".to_owned(),
        ComponentSlotValue::Text {
            text: "x".repeat(MAX_COMPONENT_SLOT_TEXT_BYTES + 1),
        },
    );
    let error = too_long
        .validate()
        .expect_err("overlong slot text must fail");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("slot_text_too_long"))
    );
}

#[test]
fn legacy_snapshots_cannot_smuggle_components_into_version_one() {
    let fixture = fs::read_to_string("tests/fixtures/legacy_v1_composition.json")
        .expect("legacy fixture must exist");
    let legacy: Composition = serde_json::from_str(&fixture).expect("legacy composition");
    let mut disguised = legacy.clone().migrate_to_current().expect("migration");
    disguised.components.push(component_instance("component-1"));
    disguised.schema_version = LEGACY_COMPOSITION_SCHEMA_VERSION;

    let error = disguised
        .validate()
        .expect_err("v1 must not carry component instances");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
    let error = disguised
        .migrate_to_current()
        .expect_err("v1 with components is not losslessly migratable");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);

    let mut future = legacy.migrate_to_current().expect("migration");
    future.schema_version = COMPOSITION_SCHEMA_VERSION + 1;
    let error = future
        .validate()
        .expect_err("future composition schema must be rejected");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
}

fn component_lock(
    instance_id: &str,
    slot_name: Option<&str>,
    property: LockedProperty,
) -> ManualLock {
    ManualLock {
        scene_id: SceneId::new("scene-a").expect("scene id"),
        layer_id: None,
        component_instance_id: Some(ComponentInstanceId::new(instance_id).expect("instance id")),
        slot_name: slot_name.map(str::to_owned),
        subobject_id: None,
        override_property: None,
        property,
    }
}

fn composition_with_component() -> Composition {
    let mut composition =
        Composition::empty(Canvas::new(640, 360, Color::opaque(0, 0, 0)).expect("canvas"))
            .expect("composition");
    composition.scenes = vec![scene("scene-a", 1)];
    composition.primary_scene_track.placement = PlacementMode::Sequential {
        ordered_refs: vec![SceneId::new("scene-a").expect("scene id")],
        constraints: Vec::new(),
    };
    composition
        .components
        .push(component_instance("component-1"));
    composition
}

#[test]
fn component_manual_locks_target_instances_and_slots_not_derived_layers() {
    let mut composition = composition_with_component();
    composition.manual_locks = vec![
        component_lock("component-1", Some("title"), LockedProperty::ComponentSlot),
        component_lock("component-1", None, LockedProperty::ComponentData),
    ];
    composition
        .validate()
        .expect("component slot and data locks are valid");
    let encoded = serde_json::to_string(&composition).expect("serialize locks");
    let decoded: Composition = serde_json::from_str(&encoded).expect("deserialize locks");
    assert_eq!(decoded, composition);

    let mut missing_instance = composition.clone();
    missing_instance.manual_locks = vec![component_lock(
        "missing",
        Some("title"),
        LockedProperty::ComponentSlot,
    )];
    let error = missing_instance
        .validate()
        .expect_err("component lock must reference an existing instance");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let mut missing_slot = composition.clone();
    missing_slot.manual_locks = vec![component_lock(
        "component-1",
        None,
        LockedProperty::ComponentSlot,
    )];
    let error = missing_slot
        .validate()
        .expect_err("component slot lock requires a slot name");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let mut data_with_slot = composition.clone();
    data_with_slot.manual_locks = vec![component_lock(
        "component-1",
        Some("title"),
        LockedProperty::ComponentData,
    )];
    let error = data_with_slot
        .validate()
        .expect_err("component data lock must not name a slot");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let mut native_with_component = composition.clone();
    native_with_component.manual_locks = vec![component_lock(
        "component-1",
        Some("title"),
        LockedProperty::Text,
    )];
    let error = native_with_component
        .validate()
        .expect_err("native lock must not target a component");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let mut scene_mismatch = composition.clone();
    let mut other_scene = scene("scene-b", 1);
    other_scene.layers.clear();
    scene_mismatch.scenes.push(other_scene);
    scene_mismatch.manual_locks[0].scene_id = SceneId::new("scene-b").expect("scene id");
    let error = scene_mismatch
        .validate()
        .expect_err("lock scene must match the component instance scene");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let mut distinct_slots = composition;
    distinct_slots.manual_locks.push(component_lock(
        "component-1",
        Some("body"),
        LockedProperty::ComponentSlot,
    ));
    distinct_slots
        .validate()
        .expect("different slot locks are distinct");
    let duplicate = component_lock("component-1", Some("title"), LockedProperty::ComponentSlot);
    distinct_slots.manual_locks.push(duplicate);
    let error = distinct_slots
        .validate()
        .expect_err("duplicate component slot lock must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

#[test]
fn legacy_v2_snapshots_cannot_smuggle_component_locks() {
    let fixture = fs::read_to_string("tests/fixtures/legacy_v2_composition.json")
        .expect("legacy v2 fixture must exist");
    let legacy: Composition = serde_json::from_str(&fixture).expect("legacy v2 composition");
    let mut disguised = legacy.migrate_to_current().expect("migration");
    disguised.manual_locks.push(component_lock(
        "component-1",
        Some("title"),
        LockedProperty::ComponentSlot,
    ));
    disguised.schema_version = LEGACY_COMPOSITION_SCHEMA_VERSION_V2;

    let error = disguised
        .validate()
        .expect_err("v2 must not carry component locks");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
    let error = disguised
        .migrate_to_current()
        .expect_err("v2 with component locks is not losslessly migratable");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
}

#[test]
fn legacy_v3_composition_with_locks_migrates_and_rejects_manual_overrides() {
    let fixture = fs::read_to_string("tests/fixtures/legacy_v3_composition.json")
        .expect("legacy v3 fixture must exist");
    let legacy: Composition = serde_json::from_str(&fixture).expect("legacy v3 composition");
    assert_eq!(legacy.schema_version, LEGACY_COMPOSITION_SCHEMA_VERSION_V3);
    legacy
        .validate()
        .expect("legacy v3 snapshot remains readable");
    assert_eq!(legacy.components.len(), 1);
    assert_eq!(legacy.manual_locks.len(), 1);

    let migrated = legacy
        .clone()
        .migrate_to_current()
        .expect("v3 with component locks migrates to current");
    assert_eq!(migrated.schema_version, COMPOSITION_SCHEMA_VERSION);
    assert_eq!(migrated.components, legacy.components);
    assert_eq!(migrated.manual_locks, legacy.manual_locks);
    migrated
        .validate()
        .expect("migrated v3 composition is valid");

    let mut disguised = migrated;
    disguised.components[0].manual_override.insert(
        "title".to_owned(),
        ComponentManualOverride {
            text: Some("Manual".to_owned()),
            ..Default::default()
        },
    );
    disguised.schema_version = LEGACY_COMPOSITION_SCHEMA_VERSION_V3;
    let error = disguised
        .validate()
        .expect_err("v3 must not carry manual overrides");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
    let error = disguised
        .migrate_to_current()
        .expect_err("v3 with manual overrides is not losslessly migratable");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
}

#[test]
fn component_manual_overrides_are_bounded_and_consistent() {
    let mut composition = composition_with_component();
    composition.components[0].manual_override.insert(
        "title".to_owned(),
        ComponentManualOverride {
            transform: Some(Transform {
                x: 12.0,
                y: 8.0,
                scale_x: 1.0,
                scale_y: 1.0,
                rotation_deg: 0.0,
            }),
            opacity: Some(0.5),
            text: Some("Manual title".to_owned()),
            color: Some(Color::opaque(10, 20, 30)),
            ..Default::default()
        },
    );
    composition
        .validate()
        .expect("manual override composition is valid");
    let manual = &composition.components[0].manual_override["title"];
    assert!(manual
        .properties()
        .contains(&ComponentOverrideProperty::Text));
    assert!(manual
        .properties()
        .contains(&ComponentOverrideProperty::Opacity));
    let encoded = serde_json::to_string(&composition).expect("serialize override");
    let decoded: Composition = serde_json::from_str(&encoded).expect("deserialize override");
    assert_eq!(decoded, composition);

    let mut unknown = composition.clone();
    unknown.components[0].manual_override.insert(
        "missing".to_owned(),
        ComponentManualOverride {
            text: Some("x".to_owned()),
            ..Default::default()
        },
    );
    let error = unknown
        .validate()
        .expect_err("override on unknown subobject must fail");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_override_unknown_subobject")
    );

    let mut empty = composition.clone();
    empty.components[0]
        .manual_override
        .insert("title".to_owned(), ComponentManualOverride::default());
    let error = empty.validate().expect_err("empty override must fail");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("empty_component_override")
    );

    let mut invalid = composition;
    invalid.components[0]
        .manual_override
        .get_mut("title")
        .expect("override entry")
        .opacity = Some(2.0);
    let error = invalid
        .validate()
        .expect_err("out-of-range override opacity must fail");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("invalid_component_override")
    );
}

#[test]
fn legacy_v4_composition_with_manual_override_migrates_and_rejects_style_intent() {
    let fixture = fs::read_to_string("tests/fixtures/legacy_v4_composition.json")
        .expect("legacy v4 fixture must exist");
    let legacy: Composition = serde_json::from_str(&fixture).expect("legacy v4 composition");
    assert_eq!(legacy.schema_version, LEGACY_COMPOSITION_SCHEMA_VERSION_V4);
    legacy
        .validate()
        .expect("legacy v4 snapshot remains readable");
    assert_eq!(legacy.components.len(), 1);
    assert!(legacy.manual_locks.is_empty());
    assert_eq!(
        legacy.components[0].manual_override["title"]
            .text
            .as_deref(),
        Some("Manual")
    );

    let migrated = legacy
        .clone()
        .migrate_to_current()
        .expect("v4 with manual override migrates");
    assert_eq!(migrated.schema_version, COMPOSITION_SCHEMA_VERSION);
    assert_eq!(migrated.components, legacy.components);
    assert_eq!(migrated.manual_locks, legacy.manual_locks);
    migrated
        .validate()
        .expect("migrated v4 composition is valid");

    let mut styled = migrated.clone();
    styled.components[0].style_override = Some("dark".to_owned());
    styled.schema_version = LEGACY_COMPOSITION_SCHEMA_VERSION_V4;
    let error = styled
        .validate()
        .expect_err("v4 must not carry style overrides");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
    let error = styled
        .migrate_to_current()
        .expect_err("v4 with style override is not migratable");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);

    let mut animated = migrated;
    animated.components[0].animation_intent = Some("fade_in".to_owned());
    animated.schema_version = LEGACY_COMPOSITION_SCHEMA_VERSION_V4;
    let error = animated
        .validate()
        .expect_err("v4 must not carry animation intents");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
    let error = animated
        .migrate_to_current()
        .expect_err("v4 with animation intent is not migratable");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
}

#[test]
fn component_style_and_animation_intents_are_bounded() {
    let mut composition = composition_with_component();
    composition.components[0].style_override = Some("dark".to_owned());
    composition.components[0].animation_intent = Some("fade_in".to_owned());
    composition
        .validate()
        .expect("style override and animation intent are valid");
    let encoded = serde_json::to_string(&composition).expect("serialize style and intent");
    let decoded: Composition =
        serde_json::from_str(&encoded).expect("deserialize style and intent");
    assert_eq!(decoded, composition);

    let mut bad_style = composition.clone();
    bad_style.components[0].style_override = Some("bad style".to_owned());
    let error = bad_style
        .validate()
        .expect_err("style identifier must be bounded");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("invalid_component_style_override")
    );

    let mut bad_intent = composition;
    bad_intent.components[0].animation_intent = Some(String::new());
    let error = bad_intent
        .validate()
        .expect_err("animation intent identifier must be non-empty");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("invalid_component_animation_intent")
    );
}

fn override_lock(subobject_id: &str, property: ComponentOverrideProperty) -> ManualLock {
    ManualLock {
        scene_id: SceneId::new("scene-a").expect("scene id"),
        layer_id: None,
        component_instance_id: Some(ComponentInstanceId::new("component-1").expect("instance id")),
        slot_name: None,
        subobject_id: Some(subobject_id.to_owned()),
        override_property: Some(property),
        property: LockedProperty::ComponentOverride,
    }
}

#[test]
fn legacy_v5_composition_with_style_and_intent_migrates_and_rejects_override_locks() {
    let fixture = fs::read_to_string("tests/fixtures/legacy_v5_composition.json")
        .expect("legacy v5 fixture must exist");
    let legacy: Composition = serde_json::from_str(&fixture).expect("legacy v5 composition");
    assert_eq!(legacy.schema_version, LEGACY_COMPOSITION_SCHEMA_VERSION_V5);
    legacy
        .validate()
        .expect("legacy v5 snapshot remains readable");
    assert_eq!(legacy.components.len(), 1);
    assert!(legacy.manual_locks.is_empty());
    assert_eq!(legacy.components[0].style_override.as_deref(), Some("dark"));
    assert_eq!(
        legacy.components[0].animation_intent.as_deref(),
        Some("slide")
    );
    assert_eq!(
        legacy.components[0].manual_override["title"]
            .text
            .as_deref(),
        Some("Manual")
    );

    let migrated = legacy
        .clone()
        .migrate_to_current()
        .expect("v5 composition migrates");
    assert_eq!(migrated.schema_version, COMPOSITION_SCHEMA_VERSION);
    assert_eq!(migrated.components, legacy.components);
    assert_eq!(migrated.manual_locks, legacy.manual_locks);
    migrated
        .validate()
        .expect("migrated v5 composition is valid");

    let mut locked = migrated;
    locked
        .manual_locks
        .push(override_lock("title", ComponentOverrideProperty::Text));
    locked.schema_version = LEGACY_COMPOSITION_SCHEMA_VERSION_V5;
    let error = locked
        .validate()
        .expect_err("v5 must not carry override-property locks");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
    let error = locked
        .migrate_to_current()
        .expect_err("v5 with override lock is not migratable");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
}

#[test]
fn component_override_locks_are_scoped_validated_and_unique() {
    let mut composition = composition_with_component();
    let lock = override_lock("title", ComponentOverrideProperty::Text);
    composition.manual_locks.push(lock.clone());
    composition
        .validate()
        .expect("valid override-property lock");

    let mut distinct = composition.clone();
    distinct
        .manual_locks
        .push(override_lock("title", ComponentOverrideProperty::Color));
    distinct
        .validate()
        .expect("different override properties are distinct locks");

    let mut duplicate = composition.clone();
    duplicate.manual_locks.push(lock.clone());
    let error = duplicate
        .validate()
        .expect_err("duplicate override lock must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let mut missing_subobject = composition.clone();
    missing_subobject.manual_locks[0].subobject_id = None;
    assert_eq!(
        missing_subobject
            .validate()
            .expect_err("override lock requires a subobject")
            .code,
        ErrorCode::ValidationFailed
    );

    let mut missing_property = composition.clone();
    missing_property.manual_locks[0].override_property = None;
    assert_eq!(
        missing_property
            .validate()
            .expect_err("override lock requires an override property")
            .code,
        ErrorCode::ValidationFailed
    );

    let mut unknown_subobject = composition.clone();
    unknown_subobject.manual_locks[0].subobject_id = Some("missing".to_owned());
    assert_eq!(
        unknown_subobject
            .validate()
            .expect_err("override lock target must be stable")
            .code,
        ErrorCode::ValidationFailed
    );

    let mut slot_name = composition.clone();
    slot_name.manual_locks[0].slot_name = Some("title".to_owned());
    assert_eq!(
        slot_name
            .validate()
            .expect_err("override lock must not name a slot")
            .code,
        ErrorCode::ValidationFailed
    );

    let mut native = composition;
    native.manual_locks.push(ManualLock {
        scene_id: SceneId::new("scene-a").expect("scene id"),
        layer_id: None,
        component_instance_id: None,
        slot_name: None,
        subobject_id: Some("title".to_owned()),
        override_property: None,
        property: LockedProperty::Text,
    });
    assert_eq!(
        native
            .validate()
            .expect_err("native lock must not carry a subobject target")
            .code,
        ErrorCode::ValidationFailed
    );
}

#[test]
fn legacy_v6_composition_with_override_lock_migrates_and_rejects_illustration() {
    let mut composition = composition_with_component();
    composition
        .manual_locks
        .push(override_lock("title", ComponentOverrideProperty::Text));
    composition.schema_version = LEGACY_COMPOSITION_SCHEMA_VERSION_V6;
    composition
        .validate()
        .expect("v6 composition with override lock remains readable");
    let migrated = composition
        .clone()
        .migrate_to_current()
        .expect("v6 composition migrates");
    assert_eq!(migrated.schema_version, COMPOSITION_SCHEMA_VERSION);
    assert_eq!(migrated.manual_locks, composition.manual_locks);
    assert!(migrated.illustration.is_none());
    migrated.validate().expect("migrated composition is valid");

    let mut illustrated = migrated;
    illustrated.illustration = Some(IllustrationKind::Isometric2p5d);
    illustrated.schema_version = LEGACY_COMPOSITION_SCHEMA_VERSION_V6;
    let error = illustrated
        .validate()
        .expect_err("v6 must not carry an illustration marker");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
    let error = illustrated
        .clone()
        .migrate_to_current()
        .expect_err("v6 with illustration marker is not migratable");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);

    let mut current = illustrated;
    current.schema_version = COMPOSITION_SCHEMA_VERSION;
    current
        .validate()
        .expect("current composition accepts the illustration marker");
    let encoded = serde_json::to_string(&current).expect("serialize illustration marker");
    let decoded: Composition = serde_json::from_str(&encoded).expect("deserialize illustration");
    assert_eq!(decoded, current);
}

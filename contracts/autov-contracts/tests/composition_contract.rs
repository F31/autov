use autov_contracts::composition::{
    Canvas, Color, Composition, DurationSpec, PlacementMode, PrimarySceneTrack, Scene,
    SequenceConstraint, Track, TrackItem, TrackItemSource, TrackKind,
};
use autov_contracts::ids::{SceneId, TrackId, TrackItemId};
use autov_contracts::time::{compare_time, RationalTime, TimeInterval};
use std::cmp::Ordering;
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

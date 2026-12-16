use autov_contracts::composition::{Composition, PlacementMode};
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

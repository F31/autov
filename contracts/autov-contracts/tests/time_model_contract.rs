use autov_contracts::composition::DurationSpec;
use autov_contracts::ids::{AnimationId, CueId, SceneId};
use autov_contracts::time::{
    compare_time, frame_range, Fps, PlaybackSpeed, RationalTime, TimeInterval,
};
use autov_contracts::time_model::{
    resolve_cue_binding, resolve_scene_duration, validate_transition_overlap, CueTimeBinding,
    SceneTimeMapping, TimeConstraintCode,
};
use std::cmp::Ordering;

fn rt(ticks: i64, num: u64, den: u64) -> RationalTime {
    RationalTime::new(ticks, num, den).expect("valid time")
}

fn scene(id: &str) -> SceneId {
    SceneId::new(id).expect("scene id")
}

fn assert_exact_time(left: RationalTime, right: RationalTime) {
    assert_eq!(
        compare_time(left, right).expect("compare time"),
        Ordering::Equal,
        "{left:?} != {right:?}"
    );
}

#[test]
fn playback_speed_maps_source_and_timeline_exactly() {
    let source = TimeInterval::new(rt(0, 1, 1), rt(3, 1, 1)).expect("source range");
    let double = PlaybackSpeed::new(2, 1).expect("2x speed");
    assert_exact_time(
        double.timeline_duration(source).expect("2x duration"),
        rt(3, 1, 2),
    );
    assert_exact_time(
        double
            .source_elapsed_to_timeline(rt(1, 1, 3))
            .expect("2x elapsed"),
        rt(1, 1, 6),
    );
    assert_exact_time(
        double
            .timeline_elapsed_to_source(rt(1, 1, 6))
            .expect("2x inverse"),
        rt(1, 1, 3),
    );

    let half = PlaybackSpeed::new(1, 2).expect("0.5x speed");
    assert_exact_time(
        half.timeline_duration(source).expect("0.5x duration"),
        rt(6, 1, 1),
    );
    assert_eq!(
        PlaybackSpeed::new(0, 1)
            .expect_err("zero speed")
            .to_string(),
        "playback speed numerator and denominator must be positive"
    );

    let frame_range = frame_range(
        TimeInterval::new(RationalTime::zero(), rt(3, 1, 2)).expect("timeline interval"),
        Fps::new(30, 1).expect("fps"),
    )
    .expect("frame range");
    assert_eq!(frame_range.frame_count, 45);
}

#[test]
fn fixed_and_auto_durations_return_structured_conflicts_without_truncation() {
    let id = scene("s1");
    let fixed = DurationSpec::Fixed {
        duration: rt(5, 1, 1),
    };
    assert_eq!(
        resolve_scene_duration(&id, &fixed, None, None).expect("fixed"),
        rt(5, 1, 1)
    );
    let error = resolve_scene_duration(&id, &fixed, Some(rt(6, 1, 1)), None)
        .expect_err("fixed overrun must conflict");
    assert_eq!(error.code, TimeConstraintCode::TimelineConstraintViolation);
    assert_eq!(error.pointer, "/scenes/s1/duration");
    assert_eq!(error.targets, vec!["s1"]);

    let auto = DurationSpec::Auto {
        min: Some(rt(2, 1, 1)),
        max: Some(rt(10, 1, 1)),
    };
    assert_eq!(
        resolve_scene_duration(&id, &auto, Some(rt(6, 1, 1)), None).expect("measured"),
        rt(6, 1, 1)
    );
    assert_eq!(
        resolve_scene_duration(&id, &auto, Some(rt(1, 1, 1)), None).expect("min"),
        rt(2, 1, 1)
    );
    let over = resolve_scene_duration(&id, &auto, Some(rt(11, 1, 1)), None)
        .expect_err("auto max overrun must conflict");
    assert_eq!(over.code, TimeConstraintCode::TimelineConstraintViolation);
    let missing = resolve_scene_duration(&id, &auto, None, None).expect_err("auto needs content");
    assert_eq!(missing.code, TimeConstraintCode::AutoDurationUnresolved);
    let locked = resolve_scene_duration(&id, &fixed, Some(rt(6, 1, 1)), Some(rt(5, 1, 1)))
        .expect_err("manual lock overrun must conflict");
    assert_eq!(locked.code, TimeConstraintCode::LockedDurationConflict);
    assert_eq!(
        resolve_scene_duration(&id, &auto, Some(rt(1, 1, 1)), Some(rt(5, 1, 1))).expect("lock"),
        rt(5, 1, 1)
    );
}

#[test]
fn local_global_and_source_mapping_respect_half_open_boundaries() {
    let global = TimeInterval::new(rt(10, 1, 1), rt(15, 1, 1)).expect("global");
    let source = TimeInterval::new(rt(20, 1, 1), rt(30, 1, 1)).expect("source");
    let mapping = SceneTimeMapping::new(
        global,
        Some(source),
        PlaybackSpeed::new(2, 1).expect("speed"),
    )
    .expect("valid mapping");
    assert_exact_time(
        mapping
            .local_to_global(rt(0, 1, 1))
            .expect("local")
            .expect("inside"),
        rt(10, 1, 1),
    );
    assert!(mapping
        .local_to_global(rt(5, 1, 1))
        .expect("local")
        .is_none());
    assert_exact_time(
        mapping
            .global_to_local(rt(10, 1, 1))
            .expect("global")
            .expect("inside"),
        rt(0, 1, 1),
    );
    assert!(mapping
        .global_to_local(rt(15, 1, 1))
        .expect("global")
        .is_none());
    assert_exact_time(
        mapping
            .source_to_global(rt(20, 1, 1))
            .expect("source")
            .expect("inside"),
        rt(10, 1, 1),
    );
    assert!(mapping
        .source_to_global(rt(30, 1, 1))
        .expect("source")
        .is_none());
    assert_exact_time(
        mapping
            .global_to_source(rt(25, 1, 2))
            .expect("global")
            .expect("inside"),
        rt(25, 1, 1),
    );

    let wrong_duration = SceneTimeMapping::new(
        TimeInterval::new(rt(0, 1, 1), rt(6, 1, 1)).expect("global"),
        Some(source),
        PlaybackSpeed::new(2, 1).expect("speed"),
    )
    .expect_err("duration mismatch must fail");
    assert_eq!(
        wrong_duration.code,
        TimeConstraintCode::TimelineConstraintViolation
    );
}

#[test]
fn transition_overlap_must_be_shorter_than_both_scenes() {
    let previous = scene("a");
    let next = scene("b");
    validate_transition_overlap(&previous, &next, rt(5, 1, 1), rt(4, 1, 1), rt(1, 1, 1))
        .expect("valid overlap");
    let error =
        validate_transition_overlap(&previous, &next, rt(5, 1, 1), rt(4, 1, 1), rt(4, 1, 1))
            .expect_err("overlap must fit inside both scenes");
    assert_eq!(
        error.code,
        TimeConstraintCode::TransitionOverlapExceedsScene
    );
    let zero = validate_transition_overlap(&previous, &next, rt(5, 1, 1), rt(4, 1, 1), rt(0, 1, 1))
        .expect_err("zero overlap is not a transition");
    assert_eq!(zero.code, TimeConstraintCode::TimelineConstraintViolation);
    assert!(error.pointer.contains("primary_scene_track"));
}

#[test]
fn cue_binding_resolves_unresolved_cues_and_preserves_absolute_locks() {
    let binding = CueTimeBinding {
        binding_id: "cue-bind-1".to_owned(),
        scene_id: SceneId::new("scene-a").expect("scene id"),
        cue_id: CueId::new("cue-1").expect("cue id"),
        target_id: AnimationId::new("animation-1").expect("animation id"),
        offset: rt(2, 1, 1),
        locked_absolute: None,
    };
    assert_exact_time(
        resolve_cue_binding(&binding, Some(rt(3, 1, 1))).expect("resolved cue"),
        rt(5, 1, 1),
    );
    let unresolved = resolve_cue_binding(&binding, None).expect_err("unresolved cue");
    assert_eq!(unresolved.code, TimeConstraintCode::UnresolvedCue);
    assert_eq!(unresolved.pointer, "/cue_bindings/cue-bind-1");

    let locked = CueTimeBinding {
        locked_absolute: Some(rt(7, 1, 1)),
        ..binding
    };
    assert_exact_time(
        resolve_cue_binding(&locked, Some(rt(1, 1, 1))).expect("locked cue"),
        rt(7, 1, 1),
    );
}

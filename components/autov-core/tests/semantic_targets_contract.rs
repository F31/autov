use autov_contracts::composition::{
    Canvas, Color, Composition, DurationSpec, Layer, LayerContent, RectLayer, Scene,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{ComponentInstanceId, CueId, LayerId, PackId, RevisionId, SceneId};
use autov_contracts::semantic::{
    SemanticContractVersion, SemanticTargetDeclaration, SemanticTargetKey, SemanticTargetQuery,
    SemanticTargetResolution, SemanticTargetScope, SemanticTargetSelection, StableTargetRef,
};
use autov_contracts::time::RationalTime;
use autov_core::semantic_targets::resolve_semantic_target_in_composition;

fn composition() -> Composition {
    let mut composition =
        Composition::empty(Canvas::new(640, 360, Color::opaque(0, 0, 0)).expect("canvas"))
            .expect("composition");
    composition.scenes.push(Scene {
        id: SceneId::new("scene-1").expect("scene"),
        duration: DurationSpec::fixed(RationalTime::new(1, 1, 1).expect("time")).expect("duration"),
        layers: vec![Layer {
            id: LayerId::new("layer-17").expect("layer"),
            parent: None,
            transform: Default::default(),
            opacity: 1.0,
            content: LayerContent::Rect(RectLayer {
                width: 10.0,
                height: 10.0,
                color: Color::opaque(255, 255, 255),
                corner_radius: 0.0,
            }),
        }],
        animations: Vec::new(),
    });
    composition.validate().expect("valid composition");
    composition
}

fn revision() -> RevisionId {
    RevisionId::new("rev-1").expect("revision")
}

fn scene_scope(scene: &str) -> SemanticTargetScope {
    SemanticTargetScope::Scene {
        scene_id: SceneId::new(scene).expect("scene id"),
    }
}

fn slot_query(scene: &str) -> SemanticTargetQuery {
    SemanticTargetQuery {
        revision_id: revision(),
        scope: scene_scope(scene),
        key: SemanticTargetKey::Slot {
            name: "title".to_owned(),
        },
        contract_version: SemanticContractVersion::Revision,
        selection: SemanticTargetSelection::Single,
    }
}

fn layer_declaration(scene: &str, target: &str) -> SemanticTargetDeclaration {
    SemanticTargetDeclaration {
        revision_id: revision(),
        scope: scene_scope(scene),
        key: SemanticTargetKey::Slot {
            name: "title".to_owned(),
        },
        target: StableTargetRef::Layer(LayerId::new(target).expect("layer id")),
        contract_version: SemanticContractVersion::Revision,
        source: "pack:card@1#slot:title".to_owned(),
        locked: false,
    }
}

#[test]
fn existing_layer_target_is_validated_against_scene_scope() {
    let composition = composition();
    let result = resolve_semantic_target_in_composition(
        &composition,
        &slot_query("scene-1"),
        &[layer_declaration("scene-1", "layer-17")],
    )
    .expect("layer exists in scoped scene");
    assert!(matches!(result, SemanticTargetResolution::Unique(_)));
}

#[test]
fn missing_layer_or_scene_target_is_rejected() {
    let composition = composition();
    let missing_layer = resolve_semantic_target_in_composition(
        &composition,
        &slot_query("scene-1"),
        &[layer_declaration("scene-1", "layer-missing")],
    )
    .expect_err("missing layer must fail");
    assert_eq!(missing_layer.code, ErrorCode::NotFound);
    assert_eq!(
        missing_layer
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("target_not_in_composition"))
    );

    let missing_scene = resolve_semantic_target_in_composition(
        &composition,
        &slot_query("scene-missing"),
        &[layer_declaration("scene-missing", "layer-17")],
    )
    .expect_err("missing scoped scene must fail");
    assert_eq!(missing_scene.code, ErrorCode::NotFound);
}

#[test]
fn scene_target_must_match_the_query_scope() {
    let composition = composition();
    let mut declaration = layer_declaration("scene-1", "layer-17");
    declaration.target = StableTargetRef::Scene(SceneId::new("scene-1").expect("scene"));
    let result = resolve_semantic_target_in_composition(
        &composition,
        &slot_query("scene-1"),
        &[declaration.clone()],
    )
    .expect("scoped scene target");
    assert!(matches!(result, SemanticTargetResolution::Unique(_)));

    let error = resolve_semantic_target_in_composition(
        &composition,
        &slot_query("scene-1"),
        &[SemanticTargetDeclaration {
            target: StableTargetRef::Scene(SceneId::new("scene-other").expect("scene")),
            ..declaration
        }],
    )
    .expect_err("scene target outside scope must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("target_outside_scope"))
    );
}

#[test]
fn primary_track_target_is_validated() {
    let composition = composition();
    let mut declaration = layer_declaration("scene-1", "layer-17");
    declaration.target = StableTargetRef::Track(composition.primary_scene_track.id.clone());
    let result = resolve_semantic_target_in_composition(
        &composition,
        &slot_query("scene-1"),
        &[declaration],
    )
    .expect("primary track target");
    assert!(matches!(result, SemanticTargetResolution::Unique(_)));
}

#[test]
fn component_and_cue_targets_are_explicitly_unavailable() {
    let composition = composition();
    let instance = ComponentInstanceId::new("component-1").expect("instance");
    let component_query = SemanticTargetQuery {
        revision_id: revision(),
        scope: SemanticTargetScope::Component {
            instance_id: instance.clone(),
        },
        key: SemanticTargetKey::Slot {
            name: "title".to_owned(),
        },
        contract_version: SemanticContractVersion::ComponentPack {
            pack_id: PackId::new("pack-1").expect("pack"),
            version: "1".to_owned(),
            hash: ContentHash::from_bytes(b"pack-v1"),
        },
        selection: SemanticTargetSelection::Single,
    };
    let component_declaration = SemanticTargetDeclaration {
        revision_id: revision(),
        scope: SemanticTargetScope::Component {
            instance_id: instance,
        },
        key: SemanticTargetKey::Slot {
            name: "title".to_owned(),
        },
        target: StableTargetRef::ComponentSubobject {
            instance_id: ComponentInstanceId::new("component-1").expect("instance"),
            subobject_id: "title-layer".to_owned(),
        },
        contract_version: SemanticContractVersion::ComponentPack {
            pack_id: PackId::new("pack-1").expect("pack"),
            version: "1".to_owned(),
            hash: ContentHash::from_bytes(b"pack-v1"),
        },
        source: "pack:card@1#slot:title".to_owned(),
        locked: false,
    };
    let error = resolve_semantic_target_in_composition(
        &composition,
        &component_query,
        &[component_declaration],
    )
    .expect_err("component target is not in current Base IR");
    assert_eq!(error.code, ErrorCode::UnsupportedCapability);
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("component_model_target_unavailable"))
    );

    let mut cue_declaration = layer_declaration("scene-1", "layer-17");
    cue_declaration.target = StableTargetRef::Cue(CueId::new("cue-1").expect("cue"));
    let error = resolve_semantic_target_in_composition(
        &composition,
        &slot_query("scene-1"),
        &[cue_declaration],
    )
    .expect_err("cue target is not in current Base IR");
    assert_eq!(error.code, ErrorCode::UnsupportedCapability);
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("cue_target_unavailable"))
    );
}

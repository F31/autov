use autov_contracts::component::ComponentInstance;
use autov_contracts::composition::{
    Canvas, Color, Composition, DurationSpec, Layer, LayerContent, RectLayer, Scene,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{
    AssetId, ComponentInstanceId, CueId, LayerId, PackId, RevisionId, SceneId,
};
use autov_contracts::semantic::{
    SemanticContractVersion, SemanticTargetDeclaration, SemanticTargetKey, SemanticTargetQuery,
    SemanticTargetResolution, SemanticTargetScope, SemanticTargetSelection, StableTargetRef,
};
use autov_contracts::semantic_source::{
    component_semantic_declarations, ComponentPackInstanceBinding, ComponentPackSemanticManifest,
    ComponentSemanticDefinition, ComponentSemanticEntry,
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

            clip_rect: None,

            overlay_role: None,

            overlay_target: None,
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
        target: StableTargetRef::Layer {
            layer_id: LayerId::new(target).expect("layer id"),
        },
        contract_version: SemanticContractVersion::Revision,
        source: "pack:card@1#slot:title".to_owned(),
        locked: false,
    }
}

fn pack_id() -> PackId {
    PackId::new("pack-1").expect("pack")
}

fn pack_hash() -> ContentHash {
    ContentHash::from_bytes(b"pack-v1")
}

fn component_instance() -> ComponentInstance {
    ComponentInstance {
        instance_id: ComponentInstanceId::new("component-1").expect("component instance"),
        scene_id: SceneId::new("scene-1").expect("scene"),
        component_id: "card".to_owned(),
        pack_id: pack_id(),
        pack_version: "1".to_owned(),
        pack_hash: pack_hash(),
        stable_subobject_ids: vec!["title-layer".to_owned()],
        slot_values: Default::default(),
        data_ref: None,
        style_override: None,
        animation_intent: None,
        manual_override: Default::default(),
    }
}

fn component_composition() -> Composition {
    let mut composition = composition();
    composition.components.push(component_instance());
    composition
        .validate()
        .expect("valid composition with a component instance");
    composition
}

fn component_manifest() -> ComponentPackSemanticManifest {
    ComponentPackSemanticManifest {
        pack_id: pack_id(),
        version: "1".to_owned(),
        hash: pack_hash(),
        components: vec![ComponentSemanticDefinition {
            component_id: "card".to_owned(),
            stable_subobjects: vec!["title-layer".to_owned()],
            semantics: vec![ComponentSemanticEntry {
                key: SemanticTargetKey::Slot {
                    name: "title".to_owned(),
                },
                targets: vec!["title-layer".to_owned()],
                locked: false,
            }],
        }],
    }
}

fn component_version(version: &str, hash: ContentHash) -> SemanticContractVersion {
    SemanticContractVersion::ComponentPack {
        pack_id: pack_id(),
        version: version.to_owned(),
        hash,
    }
}

fn component_binding(version: &str, hash: ContentHash) -> ComponentPackInstanceBinding {
    ComponentPackInstanceBinding {
        revision_id: revision(),
        instance_id: ComponentInstanceId::new("component-1").expect("component instance"),
        component_id: "card".to_owned(),
        pack_id: pack_id(),
        version: version.to_owned(),
        hash,
    }
}

fn component_query(version: SemanticContractVersion) -> SemanticTargetQuery {
    SemanticTargetQuery {
        revision_id: revision(),
        scope: SemanticTargetScope::Component {
            instance_id: ComponentInstanceId::new("component-1").expect("component instance"),
        },
        key: SemanticTargetKey::Slot {
            name: "title".to_owned(),
        },
        contract_version: version,
        selection: SemanticTargetSelection::Single,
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
    declaration.target = StableTargetRef::Scene {
        scene_id: SceneId::new("scene-1").expect("scene"),
    };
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
            target: StableTargetRef::Scene {
                scene_id: SceneId::new("scene-other").expect("scene"),
            },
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
    declaration.target = StableTargetRef::Track {
        track_id: composition.primary_scene_track.id.clone(),
    };
    let result = resolve_semantic_target_in_composition(
        &composition,
        &slot_query("scene-1"),
        &[declaration],
    )
    .expect("primary track target");
    assert!(matches!(result, SemanticTargetResolution::Unique(_)));
}

#[test]
fn component_semantic_targets_resolve_against_the_fixed_instance_pack() {
    let fixed = component_composition();
    let declarations = component_semantic_declarations(
        &component_manifest(),
        &component_binding("1", pack_hash()),
    )
    .expect("component declarations");
    let result = resolve_semantic_target_in_composition(
        &fixed,
        &component_query(component_version("1", pack_hash())),
        &declarations,
    )
    .expect("component target resolves in the fixed instance");
    let SemanticTargetResolution::Unique(target) = result else {
        panic!("single component target must be unique");
    };
    assert_eq!(
        target.target,
        StableTargetRef::ComponentSubobject {
            instance_id: ComponentInstanceId::new("component-1").expect("component instance"),
            subobject_id: "title-layer".to_owned(),
        }
    );

    let missing_instance = resolve_semantic_target_in_composition(
        &composition(),
        &component_query(component_version("1", pack_hash())),
        &declarations,
    )
    .expect_err("component instance must exist in the fixed Composition");
    assert_eq!(missing_instance.code, ErrorCode::NotFound);
    assert_eq!(
        missing_instance
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("target_not_in_composition"))
    );

    let mut wrong_manifest = component_manifest();
    wrong_manifest.components[0].stable_subobjects = vec!["missing-layer".to_owned()];
    wrong_manifest.components[0].semantics[0].targets = vec!["missing-layer".to_owned()];
    let missing_subobject = resolve_semantic_target_in_composition(
        &fixed,
        &component_query(component_version("1", pack_hash())),
        &component_semantic_declarations(&wrong_manifest, &component_binding("1", pack_hash()))
            .expect("component declarations"),
    )
    .expect_err("component subobject must belong to the fixed instance");
    assert_eq!(missing_subobject.code, ErrorCode::NotFound);

    let new_hash = ContentHash::from_bytes(b"pack-v2");
    let mut new_manifest = component_manifest();
    new_manifest.version = "2".to_owned();
    new_manifest.hash = new_hash.clone();
    let version_mismatch = resolve_semantic_target_in_composition(
        &fixed,
        &component_query(component_version("2", new_hash.clone())),
        &component_semantic_declarations(&new_manifest, &component_binding("2", new_hash))
            .expect("component declarations"),
    )
    .expect_err("query pack version must match the fixed instance");
    assert_eq!(version_mismatch.code, ErrorCode::ValidationFailed);
    assert_eq!(
        version_mismatch
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("component_pack_mismatch"))
    );
}

#[test]
fn model_and_cue_targets_remain_explicitly_unavailable() {
    let composition = composition();
    let mut cue_declaration = layer_declaration("scene-1", "layer-17");
    cue_declaration.target = StableTargetRef::Cue {
        cue_id: CueId::new("cue-1").expect("cue"),
    };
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

    let asset_id = AssetId::new("model-1").expect("asset");
    let model_query = SemanticTargetQuery {
        revision_id: revision(),
        scope: SemanticTargetScope::Model {
            asset_id: asset_id.clone(),
        },
        key: SemanticTargetKey::Slot {
            name: "body".to_owned(),
        },
        contract_version: SemanticContractVersion::ModelAsset {
            asset_id: asset_id.clone(),
            version: "1".to_owned(),
            hash: ContentHash::from_bytes(b"model-v1"),
        },
        selection: SemanticTargetSelection::Single,
    };
    let model_declaration = SemanticTargetDeclaration {
        revision_id: revision(),
        scope: SemanticTargetScope::Model {
            asset_id: asset_id.clone(),
        },
        key: SemanticTargetKey::Slot {
            name: "body".to_owned(),
        },
        target: StableTargetRef::ModelPart {
            asset_id,
            part_id: "part-1".to_owned(),
        },
        contract_version: SemanticContractVersion::ModelAsset {
            asset_id: AssetId::new("model-1").expect("asset"),
            version: "1".to_owned(),
            hash: ContentHash::from_bytes(b"model-v1"),
        },
        source: "model:model-1@1#slot:body".to_owned(),
        locked: false,
    };
    let error =
        resolve_semantic_target_in_composition(&composition, &model_query, &[model_declaration])
            .expect_err("model target is not in current Base IR");
    assert_eq!(error.code, ErrorCode::UnsupportedCapability);
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("model_target_unavailable"))
    );
}

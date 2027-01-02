use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{
    AssetId, ComponentInstanceId, CueId, LayerId, PackId, RevisionId, SceneId, TrackId,
};
use autov_contracts::semantic::{
    resolve_semantic_target, SemanticContractVersion, SemanticTargetDeclaration, SemanticTargetKey,
    SemanticTargetQuery, SemanticTargetResolution, SemanticTargetScope, SemanticTargetSelection,
    StableTargetRef,
};

fn revision() -> RevisionId {
    RevisionId::new("rev-1").expect("revision id")
}

fn scene() -> SceneId {
    SceneId::new("scene-1").expect("scene id")
}

fn layer(id: &str) -> LayerId {
    LayerId::new(id).expect("layer id")
}

fn revision_query(
    key: SemanticTargetKey,
    selection: SemanticTargetSelection,
) -> SemanticTargetQuery {
    SemanticTargetQuery {
        revision_id: revision(),
        scope: SemanticTargetScope::Scene { scene_id: scene() },
        key,
        contract_version: SemanticContractVersion::Revision,
        selection,
    }
}

fn declaration(key: SemanticTargetKey, target: StableTargetRef) -> SemanticTargetDeclaration {
    SemanticTargetDeclaration {
        revision_id: revision(),
        scope: SemanticTargetScope::Scene { scene_id: scene() },
        key,
        target,
        contract_version: SemanticContractVersion::Revision,
        source: "pack:card@1#slot:title".to_owned(),
        locked: false,
    }
}

fn slot(name: &str) -> SemanticTargetKey {
    SemanticTargetKey::Slot {
        name: name.to_owned(),
    }
}

fn group(name: &str) -> SemanticTargetKey {
    SemanticTargetKey::Group {
        name: name.to_owned(),
    }
}

fn role(name: &str) -> SemanticTargetKey {
    SemanticTargetKey::Role {
        name: name.to_owned(),
    }
}

#[test]
fn unique_slot_resolves_to_a_specific_stable_layer() {
    let key = slot("title");
    let target = StableTargetRef::Layer {
        layer_id: layer("layer_17"),
    };
    let result = resolve_semantic_target(
        &revision_query(key.clone(), SemanticTargetSelection::Single),
        &[declaration(key, target.clone())],
    )
    .expect("unique semantic target");
    assert_eq!(
        result,
        SemanticTargetResolution::Unique(autov_contracts::semantic::SemanticTargetMatch {
            target,
            source: "pack:card@1#slot:title".to_owned(),
        })
    );
}

#[test]
fn ambiguous_single_selection_is_rejected_with_structured_reason() {
    let key = slot("title");
    let declarations = [
        declaration(
            key.clone(),
            StableTargetRef::Layer {
                layer_id: layer("layer_a"),
            },
        ),
        declaration(
            key.clone(),
            StableTargetRef::Layer {
                layer_id: layer("layer_b"),
            },
        ),
    ];
    let error = resolve_semantic_target(
        &revision_query(key, SemanticTargetSelection::Single),
        &declarations,
    )
    .expect_err("single selection must reject ambiguity");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("ambiguous"))
    );
}

#[test]
fn explicit_multiple_selection_returns_normalized_sorted_ids_and_enforces_limit() {
    let key = group("gpu_group");
    let declarations = [
        declaration(
            key.clone(),
            StableTargetRef::Layer {
                layer_id: layer("layer_b"),
            },
        ),
        declaration(
            key.clone(),
            StableTargetRef::Layer {
                layer_id: layer("layer_a"),
            },
        ),
    ];
    let result = resolve_semantic_target(
        &revision_query(
            key.clone(),
            SemanticTargetSelection::Multiple { max_matches: 2 },
        ),
        &declarations,
    )
    .expect("explicit multiple selection");
    let SemanticTargetResolution::Multiple { matches } = result else {
        panic!("expected multiple matches");
    };
    assert_eq!(matches.len(), 2);
    assert_eq!(
        matches
            .iter()
            .map(|item| item.target.clone())
            .collect::<Vec<_>>(),
        vec![
            StableTargetRef::Layer {
                layer_id: layer("layer_a"),
            },
            StableTargetRef::Layer {
                layer_id: layer("layer_b"),
            },
        ]
    );

    let error = resolve_semantic_target(
        &revision_query(key, SemanticTargetSelection::Multiple { max_matches: 1 }),
        &declarations,
    )
    .expect_err("selection limit must be enforced");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("selection_limit"))
    );
}

#[test]
fn missing_locked_and_invalid_selections_are_rejected() {
    let key = slot("title");
    let missing = resolve_semantic_target(
        &revision_query(key.clone(), SemanticTargetSelection::Single),
        &[],
    )
    .expect_err("missing target must fail");
    assert_eq!(missing.code, ErrorCode::NotFound);

    let mut locked = declaration(
        key.clone(),
        StableTargetRef::Layer {
            layer_id: layer("layer_17"),
        },
    );
    locked.locked = true;
    let error = resolve_semantic_target(
        &revision_query(key, SemanticTargetSelection::Single),
        &[locked],
    )
    .expect_err("locked target must fail");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("target_locked"))
    );

    let invalid_selection = revision_query(
        slot("title"),
        SemanticTargetSelection::Multiple { max_matches: 0 },
    );
    let error = invalid_selection
        .validate()
        .expect_err("zero-match selection limit must fail");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("invalid_selection_limit"))
    );
}

#[test]
fn stale_component_pack_version_does_not_reuse_old_mapping() {
    let instance = ComponentInstanceId::new("component-1").expect("instance");
    let scope = SemanticTargetScope::Component {
        instance_id: instance.clone(),
    };
    let old_version = SemanticContractVersion::ComponentPack {
        pack_id: PackId::new("pack-1").expect("pack"),
        version: "1".to_owned(),
        hash: ContentHash::from_bytes(b"pack-v1"),
    };
    let new_version = SemanticContractVersion::ComponentPack {
        pack_id: PackId::new("pack-1").expect("pack"),
        version: "2".to_owned(),
        hash: ContentHash::from_bytes(b"pack-v2"),
    };
    let key = slot("title");
    let declaration = SemanticTargetDeclaration {
        revision_id: revision(),
        scope: scope.clone(),
        key: key.clone(),
        target: StableTargetRef::ComponentSubobject {
            instance_id: instance,
            subobject_id: "title_layer".to_owned(),
        },
        contract_version: old_version,
        source: "pack:card@1#slot:title".to_owned(),
        locked: false,
    };
    let error = resolve_semantic_target(
        &SemanticTargetQuery {
            revision_id: revision(),
            scope,
            key,
            contract_version: new_version,
            selection: SemanticTargetSelection::Single,
        },
        &[declaration],
    )
    .expect_err("new component version must not reuse old mapping");
    assert_eq!(error.code, ErrorCode::NotFound);
}

#[test]
fn component_and_model_targets_require_matching_scope_and_version() {
    let instance = ComponentInstanceId::new("component-1").expect("instance");
    let pack = PackId::new("pack-1").expect("pack");
    let component_version = SemanticContractVersion::ComponentPack {
        pack_id: pack,
        version: "1".to_owned(),
        hash: ContentHash::from_bytes(b"pack-v1"),
    };
    let component_key = slot("title");
    let component_query = SemanticTargetQuery {
        revision_id: revision(),
        scope: SemanticTargetScope::Component {
            instance_id: instance.clone(),
        },
        key: component_key.clone(),
        contract_version: component_version.clone(),
        selection: SemanticTargetSelection::Single,
    };
    let component_declaration = SemanticTargetDeclaration {
        revision_id: revision(),
        scope: SemanticTargetScope::Component {
            instance_id: instance,
        },
        key: component_key,
        target: StableTargetRef::ComponentSubobject {
            instance_id: ComponentInstanceId::new("component-1").expect("instance"),
            subobject_id: "title_layer".to_owned(),
        },
        contract_version: component_version,
        source: "pack:card@1#slot:title".to_owned(),
        locked: false,
    };
    assert!(matches!(
        resolve_semantic_target(&component_query, &[component_declaration]),
        Ok(SemanticTargetResolution::Unique(_))
    ));

    let asset = AssetId::new("asset-model-1").expect("asset");
    let model_version = SemanticContractVersion::ModelAsset {
        asset_id: asset.clone(),
        version: "1".to_owned(),
        hash: ContentHash::from_bytes(b"model-v1"),
    };
    let model_key = role("gpu");
    let model_declaration = SemanticTargetDeclaration {
        revision_id: revision(),
        scope: SemanticTargetScope::Model {
            asset_id: asset.clone(),
        },
        key: model_key.clone(),
        target: StableTargetRef::ModelPart {
            asset_id: asset.clone(),
            part_id: "part_gpu".to_owned(),
        },
        contract_version: model_version.clone(),
        source: "model:asset-model-1@1#role:gpu".to_owned(),
        locked: false,
    };
    assert!(matches!(
        resolve_semantic_target(
            &SemanticTargetQuery {
                revision_id: revision(),
                scope: SemanticTargetScope::Model { asset_id: asset },
                key: model_key,
                contract_version: model_version,
                selection: SemanticTargetSelection::Single,
            },
            &[model_declaration],
        ),
        Ok(SemanticTargetResolution::Unique(_))
    ));
}

#[test]
fn scope_and_target_mismatches_are_rejected() {
    let instance = ComponentInstanceId::new("component-1").expect("instance");
    let error = SemanticTargetQuery {
        revision_id: revision(),
        scope: SemanticTargetScope::Scene { scene_id: scene() },
        key: slot("title"),
        contract_version: SemanticContractVersion::ComponentPack {
            pack_id: PackId::new("pack-1").expect("pack"),
            version: "1".to_owned(),
            hash: ContentHash::from_bytes(b"pack-v1"),
        },
        selection: SemanticTargetSelection::Single,
    }
    .validate()
    .expect_err("scene scope must not use component version");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("scope_version_mismatch"))
    );

    let declaration = SemanticTargetDeclaration {
        revision_id: revision(),
        scope: SemanticTargetScope::Component {
            instance_id: instance,
        },
        key: slot("title"),
        target: StableTargetRef::Track {
            track_id: TrackId::new("track-1").expect("track"),
        },
        contract_version: SemanticContractVersion::ComponentPack {
            pack_id: PackId::new("pack-1").expect("pack"),
            version: "1".to_owned(),
            hash: ContentHash::from_bytes(b"pack-v1"),
        },
        source: "fixture".to_owned(),
        locked: false,
    };
    let error = declaration
        .validate()
        .expect_err("component scope must not target a track");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("target_scope_mismatch"))
    );
}

#[test]
fn cue_target_is_an_explicit_scene_scope_stable_reference() {
    let key = role("captions");
    let target = StableTargetRef::Cue {
        cue_id: CueId::new("cue-1").expect("cue"),
    };
    let result = resolve_semantic_target(
        &revision_query(key.clone(), SemanticTargetSelection::Single),
        &[declaration(key, target.clone())],
    )
    .expect("cue target");
    assert!(matches!(
        result,
        SemanticTargetResolution::Unique(autov_contracts::semantic::SemanticTargetMatch {
            target: resolved,
            ..
        }) if resolved == target
    ));
}

#[test]
fn stable_target_refs_round_trip_as_named_tagged_json() {
    let instance = ComponentInstanceId::new("component-1").expect("instance");
    let asset = AssetId::new("asset-1").expect("asset");
    let cases = [
        (
            StableTargetRef::Scene { scene_id: scene() },
            serde_json::json!({"kind": "scene", "scene_id": "scene-1"}),
        ),
        (
            StableTargetRef::Layer {
                layer_id: layer("layer-17"),
            },
            serde_json::json!({"kind": "layer", "layer_id": "layer-17"}),
        ),
        (
            StableTargetRef::Track {
                track_id: TrackId::new("track-1").expect("track"),
            },
            serde_json::json!({"kind": "track", "track_id": "track-1"}),
        ),
        (
            StableTargetRef::Cue {
                cue_id: CueId::new("cue-1").expect("cue"),
            },
            serde_json::json!({"kind": "cue", "cue_id": "cue-1"}),
        ),
        (
            StableTargetRef::ComponentSubobject {
                instance_id: instance.clone(),
                subobject_id: "title_layer".to_owned(),
            },
            serde_json::json!({
                "kind": "component_subobject",
                "instance_id": "component-1",
                "subobject_id": "title_layer"
            }),
        ),
        (
            StableTargetRef::ModelPart {
                asset_id: asset.clone(),
                part_id: "mesh".to_owned(),
            },
            serde_json::json!({
                "kind": "model_part",
                "asset_id": "asset-1",
                "part_id": "mesh"
            }),
        ),
        (
            StableTargetRef::ModelAnchor {
                asset_id: asset,
                anchor_id: "top".to_owned(),
            },
            serde_json::json!({
                "kind": "model_anchor",
                "asset_id": "asset-1",
                "anchor_id": "top"
            }),
        ),
    ];
    for (target, expected) in cases {
        let encoded = serde_json::to_value(&target).expect("serialize stable target");
        assert_eq!(encoded, expected);
        let decoded: StableTargetRef =
            serde_json::from_value(encoded).expect("deserialize stable target");
        assert_eq!(decoded, target);
    }
}

#[test]
fn semantic_resolutions_round_trip_as_tagged_json() {
    let matched = autov_contracts::semantic::SemanticTargetMatch {
        target: StableTargetRef::Layer {
            layer_id: layer("layer-17"),
        },
        source: "fixture:unique".to_owned(),
    };
    let second = autov_contracts::semantic::SemanticTargetMatch {
        target: StableTargetRef::Layer {
            layer_id: layer("layer-18"),
        },
        source: "fixture:second".to_owned(),
    };
    let unique = SemanticTargetResolution::Unique(matched.clone());
    let encoded_unique = serde_json::to_value(&unique).expect("serialize unique resolution");
    assert_eq!(
        encoded_unique,
        serde_json::json!({
            "kind": "unique",
            "target": {"kind": "layer", "layer_id": "layer-17"},
            "source": "fixture:unique"
        })
    );
    let decoded_unique: SemanticTargetResolution =
        serde_json::from_value(encoded_unique).expect("deserialize unique resolution");
    assert_eq!(decoded_unique, unique);

    let multiple = SemanticTargetResolution::Multiple {
        matches: vec![matched, second],
    };
    let encoded_multiple = serde_json::to_value(&multiple).expect("serialize multiple resolution");
    assert_eq!(
        encoded_multiple,
        serde_json::json!({
            "kind": "multiple",
            "matches": [
                {
                    "target": {"kind": "layer", "layer_id": "layer-17"},
                    "source": "fixture:unique"
                },
                {
                    "target": {"kind": "layer", "layer_id": "layer-18"},
                    "source": "fixture:second"
                }
            ]
        })
    );
    let decoded_multiple: SemanticTargetResolution =
        serde_json::from_value(encoded_multiple).expect("deserialize multiple resolution");
    assert_eq!(decoded_multiple, multiple);
}

use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{AssetId, ComponentInstanceId, PackId, RevisionId};
use autov_contracts::semantic::{
    resolve_semantic_target, SemanticContractVersion, SemanticTargetKey, SemanticTargetQuery,
    SemanticTargetResolution, SemanticTargetScope, SemanticTargetSelection, StableTargetRef,
};
use autov_contracts::semantic_source::{
    component_semantic_declarations, model_semantic_declarations, ComponentPackInstanceBinding,
    ComponentPackSemanticManifest, ComponentSemanticDefinition, ComponentSemanticEntry,
    ModelSemanticEntry, ModelSemanticManifest, ModelSemanticTarget,
};

fn revision() -> RevisionId {
    RevisionId::new("rev-1").expect("revision")
}

fn pack_id() -> PackId {
    PackId::new("card-pack").expect("pack")
}

fn instance_id() -> ComponentInstanceId {
    ComponentInstanceId::new("component-1").expect("component instance")
}

fn asset_id() -> AssetId {
    AssetId::new("model-1").expect("asset")
}

fn hash() -> ContentHash {
    ContentHash::from_bytes(b"reviewed-manifest-v1")
}

fn component_manifest() -> ComponentPackSemanticManifest {
    ComponentPackSemanticManifest {
        pack_id: pack_id(),
        version: "1".to_owned(),
        hash: hash(),
        components: vec![ComponentSemanticDefinition {
            component_id: "card".to_owned(),
            stable_subobjects: vec!["title".to_owned(), "body".to_owned(), "badge".to_owned()],
            semantics: vec![
                ComponentSemanticEntry {
                    key: SemanticTargetKey::Slot {
                        name: "title".to_owned(),
                    },
                    targets: vec!["title".to_owned()],
                    locked: false,
                },
                ComponentSemanticEntry {
                    key: SemanticTargetKey::Group {
                        name: "content".to_owned(),
                    },
                    targets: vec!["title".to_owned(), "body".to_owned()],
                    locked: false,
                },
                ComponentSemanticEntry {
                    key: SemanticTargetKey::Role {
                        name: "badge".to_owned(),
                    },
                    targets: vec!["badge".to_owned()],
                    locked: false,
                },
            ],
        }],
    }
}

fn component_binding() -> ComponentPackInstanceBinding {
    ComponentPackInstanceBinding {
        revision_id: revision(),
        instance_id: instance_id(),
        component_id: "card".to_owned(),
        pack_id: pack_id(),
        version: "1".to_owned(),
        hash: hash(),
    }
}

fn component_version() -> SemanticContractVersion {
    SemanticContractVersion::ComponentPack {
        pack_id: pack_id(),
        version: "1".to_owned(),
        hash: hash(),
    }
}

fn model_manifest() -> ModelSemanticManifest {
    ModelSemanticManifest {
        asset_id: asset_id(),
        version: "1".to_owned(),
        hash: hash(),
        parts: vec!["case".to_owned(), "lid".to_owned()],
        anchors: vec!["hinge".to_owned(), "label".to_owned()],
        semantics: vec![
            ModelSemanticEntry {
                key: SemanticTargetKey::Slot {
                    name: "body".to_owned(),
                },
                targets: vec![ModelSemanticTarget::Part {
                    part_id: "case".to_owned(),
                }],
                locked: false,
            },
            ModelSemanticEntry {
                key: SemanticTargetKey::Group {
                    name: "pieces".to_owned(),
                },
                targets: vec![
                    ModelSemanticTarget::Part {
                        part_id: "case".to_owned(),
                    },
                    ModelSemanticTarget::Part {
                        part_id: "lid".to_owned(),
                    },
                ],
                locked: false,
            },
            ModelSemanticEntry {
                key: SemanticTargetKey::Role {
                    name: "pivot".to_owned(),
                },
                targets: vec![ModelSemanticTarget::Anchor {
                    anchor_id: "hinge".to_owned(),
                }],
                locked: false,
            },
            ModelSemanticEntry {
                key: SemanticTargetKey::Slot {
                    name: "label".to_owned(),
                },
                targets: vec![ModelSemanticTarget::Anchor {
                    anchor_id: "label".to_owned(),
                }],
                locked: false,
            },
        ],
    }
}

fn component_query(
    key: SemanticTargetKey,
    selection: SemanticTargetSelection,
) -> SemanticTargetQuery {
    SemanticTargetQuery {
        revision_id: revision(),
        scope: SemanticTargetScope::Component {
            instance_id: instance_id(),
        },
        key,
        contract_version: component_version(),
        selection,
    }
}

fn model_query(key: SemanticTargetKey, selection: SemanticTargetSelection) -> SemanticTargetQuery {
    SemanticTargetQuery {
        revision_id: revision(),
        scope: SemanticTargetScope::Model {
            asset_id: asset_id(),
        },
        key,
        contract_version: SemanticContractVersion::ModelAsset {
            asset_id: asset_id(),
            version: "1".to_owned(),
            hash: hash(),
        },
        selection,
    }
}

#[test]
fn component_manifest_projects_slot_group_and_role_declarations() {
    let manifest = component_manifest();
    let declarations =
        component_semantic_declarations(&manifest, &component_binding()).expect("projection");
    assert_eq!(declarations.len(), 4);
    assert!(declarations.iter().all(|declaration| declaration
        .source
        .starts_with("component_pack:card-pack@1#")));

    let unique = resolve_semantic_target(
        &component_query(
            SemanticTargetKey::Slot {
                name: "title".to_owned(),
            },
            SemanticTargetSelection::Single,
        ),
        &declarations,
    )
    .expect("slot resolves");
    match unique {
        SemanticTargetResolution::Unique(target) => assert_eq!(
            target.target,
            StableTargetRef::ComponentSubobject {
                instance_id: instance_id(),
                subobject_id: "title".to_owned(),
            }
        ),
        other => panic!("expected unique slot target, got {other:?}"),
    }

    let multiple = resolve_semantic_target(
        &component_query(
            SemanticTargetKey::Group {
                name: "content".to_owned(),
            },
            SemanticTargetSelection::Multiple { max_matches: 2 },
        ),
        &declarations,
    )
    .expect("group resolves");
    match multiple {
        SemanticTargetResolution::Multiple { matches: targets } => assert_eq!(targets.len(), 2),
        other => panic!("expected multiple group targets, got {other:?}"),
    }

    let ambiguous = resolve_semantic_target(
        &component_query(
            SemanticTargetKey::Group {
                name: "content".to_owned(),
            },
            SemanticTargetSelection::Single,
        ),
        &declarations,
    )
    .expect_err("single group selection must be ambiguous");
    assert_eq!(ambiguous.code, ErrorCode::ValidationFailed);
    assert_eq!(
        ambiguous
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("ambiguous"))
    );
}

#[test]
fn component_source_rejects_mismatches_and_invalid_targets() {
    let manifest = component_manifest();
    let mut wrong_version = component_binding();
    wrong_version.version = "2".to_owned();
    let mismatch = component_semantic_declarations(&manifest, &wrong_version)
        .expect_err("binding version mismatch must fail");
    assert_eq!(
        mismatch
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("pack_binding_mismatch"))
    );

    let mut wrong_component = component_binding();
    wrong_component.component_id = "unknown-card".to_owned();
    let missing = component_semantic_declarations(&manifest, &wrong_component)
        .expect_err("unknown component must fail");
    assert_eq!(missing.code, ErrorCode::NotFound);

    let mut unknown_target = manifest.clone();
    unknown_target.components[0].semantics[0].targets = vec!["missing-subobject".to_owned()];
    let error = component_semantic_declarations(&unknown_target, &component_binding())
        .expect_err("unknown subobject must fail");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("unknown_semantic_target"))
    );

    let mut duplicate_key = manifest;
    let duplicate = duplicate_key.components[0].semantics[1].clone();
    duplicate_key.components[0].semantics.push(duplicate);
    let error = component_semantic_declarations(&duplicate_key, &component_binding())
        .expect_err("duplicate semantic key must fail");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("duplicate_semantic_key"))
    );
}

#[test]
fn locked_component_declaration_is_rejected_by_the_resolver() {
    let mut manifest = component_manifest();
    manifest.components[0].semantics[2].locked = true;
    let declarations =
        component_semantic_declarations(&manifest, &component_binding()).expect("projection");
    let error = resolve_semantic_target(
        &component_query(
            SemanticTargetKey::Role {
                name: "badge".to_owned(),
            },
            SemanticTargetSelection::Single,
        ),
        &declarations,
    )
    .expect_err("locked semantic target must fail");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("target_locked"))
    );
}

#[test]
fn model_manifest_projects_parts_anchors_and_versions() {
    let declarations =
        model_semantic_declarations(&revision(), &model_manifest()).expect("projection");
    assert_eq!(declarations.len(), 5);
    assert!(declarations
        .iter()
        .all(|declaration| declaration.source.starts_with("model_manifest:model-1@1#")));

    let part = resolve_semantic_target(
        &model_query(
            SemanticTargetKey::Slot {
                name: "body".to_owned(),
            },
            SemanticTargetSelection::Single,
        ),
        &declarations,
    )
    .expect("model part resolves");
    match part {
        SemanticTargetResolution::Unique(target) => assert_eq!(
            target.target,
            StableTargetRef::ModelPart {
                asset_id: asset_id(),
                part_id: "case".to_owned(),
            }
        ),
        other => panic!("expected unique model part, got {other:?}"),
    }

    let anchor = resolve_semantic_target(
        &model_query(
            SemanticTargetKey::Role {
                name: "pivot".to_owned(),
            },
            SemanticTargetSelection::Single,
        ),
        &declarations,
    )
    .expect("model anchor resolves");
    match anchor {
        SemanticTargetResolution::Unique(target) => assert_eq!(
            target.target,
            StableTargetRef::ModelAnchor {
                asset_id: asset_id(),
                anchor_id: "hinge".to_owned(),
            }
        ),
        other => panic!("expected unique model anchor, got {other:?}"),
    }

    let multiple = resolve_semantic_target(
        &model_query(
            SemanticTargetKey::Group {
                name: "pieces".to_owned(),
            },
            SemanticTargetSelection::Multiple { max_matches: 2 },
        ),
        &declarations,
    )
    .expect("model group resolves");
    match multiple {
        SemanticTargetResolution::Multiple { matches: targets } => assert_eq!(targets.len(), 2),
        other => panic!("expected multiple model targets, got {other:?}"),
    }
}

#[test]
fn model_source_rejects_unknown_and_empty_targets() {
    let mut unknown_part = model_manifest();
    unknown_part.semantics[0].targets = vec![ModelSemanticTarget::Part {
        part_id: "missing".to_owned(),
    }];
    let error = model_semantic_declarations(&revision(), &unknown_part)
        .expect_err("unknown model part must fail");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("unknown_semantic_target"))
    );

    let mut empty_targets = model_manifest();
    empty_targets.semantics[0].targets.clear();
    let error = model_semantic_declarations(&revision(), &empty_targets)
        .expect_err("empty semantic target list must fail");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("invalid_semantic_targets"))
    );

    let mut duplicate_part = model_manifest();
    duplicate_part.parts.push("case".to_owned());
    let error = model_semantic_declarations(&revision(), &duplicate_part)
        .expect_err("duplicate model part must fail");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("duplicate_model_part"))
    );
}

use autov_contracts::capability::{CapabilityId, FileSource, MediaProbeRequest, ProviderBuild};
use autov_contracts::component::ComponentSlotValue;
use autov_contracts::content::{ArtifactKind, AssetRef, ContentHash};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{AssetId, PackId, ProjectId, RevisionId, WorkspaceId};
use autov_contracts::plan::{EffectKind, NodeParameters, OutputContract};
use autov_contracts::prerequisite::RecipePrerequisiteDeclaration;
use autov_contracts::recipe::{
    RecipeBranchKind, RecipeBranchSelection, RecipeCandidateQuery, RecipeComponentPin,
    RecipeManifest, RecipeOptionalBranch, RecipePlanRequest, RecipePreparationRequest,
    RecipeProposalRequest, RecipeScene, RecipeSelectionRequest, RecipeSlotAssignment,
    RecipeSlotResolutionRequest, RECIPE_SCHEMA_VERSION,
};
use autov_contracts::time::RationalTime;
use std::collections::{BTreeMap, BTreeSet};

fn manifest() -> RecipeManifest {
    RecipeManifest {
        schema_version: RECIPE_SCHEMA_VERSION,
        recipe_id: "recipe.training.explainer".to_owned(),
        version: "1.0.0".to_owned(),
        title: "Training explainer".to_owned(),
        summary: "Reviewed fixed-topology training explainer recipe".to_owned(),
        scenario_tags: vec!["training".to_owned(), "explainer".to_owned()],
        required_inputs: vec!["script".to_owned(), "visual".to_owned()],
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![RecipeComponentPin {
            pack_id: PackId::new("recipe.component.training").expect("pack id"),
            version: "1.0.0".to_owned(),
            component_id: "title-card".to_owned(),
        }],
        scenes: Vec::new(),
        optional_branches: vec![RecipeOptionalBranch {
            branch_id: "existing-narration".to_owned(),
            description: "Reuse adopted narration instead of synthesizing speech".to_owned(),
            kind: RecipeBranchKind::Note,
        }],
        prerequisites: Vec::new(),
    }
}

#[test]
fn recipe_manifest_validates_and_hashes_deterministically() {
    let recipe = manifest();
    recipe.validate().expect("valid recipe manifest");
    let first = recipe.canonical_hash().expect("canonical hash");
    let second = manifest().canonical_hash().expect("same canonical hash");
    assert_eq!(first, second);
    let mut changed = recipe.clone();
    changed.version = "1.0.1".to_owned();
    assert_ne!(first, changed.canonical_hash().expect("changed hash"));
    let json = serde_json::to_vec(&recipe).expect("serialize recipe");
    let decoded = RecipeManifest::from_json_bytes(&json).expect("decode recipe");
    assert_eq!(decoded, recipe);
    let mut unknown = serde_json::to_value(&recipe).expect("json value");
    unknown["unexpected"] = serde_json::json!(true);
    assert!(serde_json::from_value::<RecipeManifest>(unknown).is_err());
}

#[test]
fn recipe_manifest_rejects_unreviewable_or_duplicated_declarations() {
    let mut no_tags = manifest();
    no_tags.scenario_tags.clear();
    assert!(no_tags.validate().is_err());
    let mut duplicate_tags = manifest();
    duplicate_tags.scenario_tags.push("training".to_owned());
    assert!(duplicate_tags.validate().is_err());
    let mut duplicate_components = manifest();
    duplicate_components
        .components
        .push(duplicate_components.components[0].clone());
    assert!(duplicate_components.validate().is_err());
    let mut duplicate_branches = manifest();
    duplicate_branches
        .optional_branches
        .push(duplicate_branches.optional_branches[0].clone());
    assert!(duplicate_branches.validate().is_err());
    let mut bad_schema = manifest();
    bad_schema.schema_version = 99;
    assert!(bad_schema.validate().is_err());
    let mut empty_id = manifest();
    empty_id.recipe_id.clear();
    assert!(empty_id.validate().is_err());
}

#[test]
fn recipe_candidate_query_requires_unique_bounded_tags_inputs_and_features() {
    let query = RecipeCandidateQuery {
        scenario_tags: vec!["training".to_owned()],
        available_inputs: vec!["script".to_owned()],
        available_features: BTreeSet::from(["2d".to_owned()]),
    };
    query.validate().expect("valid candidate query");
    let json = serde_json::to_vec(&query).expect("serialize candidate query");
    let decoded: RecipeCandidateQuery =
        serde_json::from_slice(&json).expect("deserialize candidate query");
    assert_eq!(decoded, query);
    let mut empty_tags = query.clone();
    empty_tags.scenario_tags.clear();
    assert!(empty_tags.validate().is_err());
    let mut duplicate_tags = query.clone();
    duplicate_tags.scenario_tags.push("training".to_owned());
    assert!(duplicate_tags.validate().is_err());
    let mut duplicate_inputs = query.clone();
    duplicate_inputs.available_inputs.push("script".to_owned());
    assert!(duplicate_inputs.validate().is_err());
    let mut empty_feature = query.clone();
    empty_feature.available_features.insert(String::new());
    assert!(empty_feature.validate().is_err());
    let mut control_tag = query;
    control_tag.scenario_tags.push("bad\u{0}tag".to_owned());
    assert!(control_tag.validate().is_err());
}

#[test]
fn recipe_slot_resolution_request_rejects_duplicate_and_invalid_assignments() {
    let assignment = RecipeSlotAssignment {
        pack_id: PackId::new("pack-card").expect("pack id"),
        version: "1.0.0".to_owned(),
        component_id: "card".to_owned(),
        slot_name: "headline".to_owned(),
        value: ComponentSlotValue::Text {
            text: "Course introduction".to_owned(),
        },
    };
    let request = RecipeSlotResolutionRequest {
        recipe_id: "recipe.training.explainer".to_owned(),
        version: "1.0.0".to_owned(),
        assignments: vec![assignment.clone()],
    };
    request.validate().expect("valid slot resolution request");
    let json = serde_json::to_vec(&request).expect("serialize slot resolution request");
    let decoded: RecipeSlotResolutionRequest =
        serde_json::from_slice(&json).expect("deserialize slot resolution request");
    assert_eq!(decoded, request);
    let mut duplicate = request.clone();
    duplicate.assignments.push(assignment);
    assert!(duplicate.validate().is_err());
    let mut empty_slot = request.clone();
    empty_slot.assignments[0].slot_name.clear();
    assert!(empty_slot.validate().is_err());
    let mut non_finite = request;
    non_finite.assignments[0].value = ComponentSlotValue::Number { value: f64::NAN };
    assert!(non_finite.validate().is_err());
}

#[test]
fn recipe_scenes_require_unique_positive_keys_and_declared_components() {
    let pin = RecipeComponentPin {
        pack_id: PackId::new("recipe.component.training").expect("pack id"),
        version: "1.0.0".to_owned(),
        component_id: "title-card".to_owned(),
    };
    let scene = RecipeScene {
        scene_key: "intro".to_owned(),
        duration: RationalTime::from_seconds(3),
        components: vec![pin],
    };
    let mut recipe = manifest();
    recipe.scenes = vec![scene.clone()];
    recipe.validate().expect("valid fixed scene topology");
    let metadata_json = serde_json::to_value(manifest()).expect("metadata recipe json");
    assert!(metadata_json.get("scenes").is_none());
    assert_ne!(
        recipe.canonical_hash().expect("scene hash"),
        manifest().canonical_hash().expect("metadata hash")
    );
    let mut duplicate_key = recipe.clone();
    duplicate_key.scenes.push(RecipeScene {
        scene_key: "intro".to_owned(),
        duration: RationalTime::from_seconds(1),
        components: Vec::new(),
    });
    assert!(duplicate_key.validate().is_err());
    let mut zero_duration = recipe.clone();
    zero_duration.scenes[0].duration = RationalTime::zero();
    assert!(zero_duration.validate().is_err());
    let mut undeclared_pin = recipe.clone();
    undeclared_pin.scenes[0]
        .components
        .push(RecipeComponentPin {
            pack_id: PackId::new("pack-undeclared").expect("pack id"),
            version: "1.0.0".to_owned(),
            component_id: "other".to_owned(),
        });
    assert!(undeclared_pin.validate().is_err());
    let mut unused_pin = recipe;
    unused_pin.scenes[0].components.clear();
    assert!(unused_pin.validate().is_err());
}

#[test]
fn recipe_proposal_request_validates_actor_and_slot_assignments() {
    let assignment = RecipeSlotAssignment {
        pack_id: PackId::new("pack-card").expect("pack id"),
        version: "1.0.0".to_owned(),
        component_id: "card".to_owned(),
        slot_name: "headline".to_owned(),
        value: ComponentSlotValue::Text {
            text: "Course introduction".to_owned(),
        },
    };
    let request = RecipeProposalRequest {
        workspace_id: WorkspaceId::default_workspace().expect("workspace"),
        project_id: ProjectId::new("recipe-proposal-project").expect("project"),
        actor_id: "planner".to_owned(),
        base_revision_id: RevisionId::new("recipe-proposal-base").expect("revision"),
        recipe_id: "recipe.training.explainer".to_owned(),
        recipe_version: "1.0.0".to_owned(),
        slot_assignments: vec![assignment.clone()],
        branch_selections: Vec::new(),
    };
    request.validate().expect("valid recipe proposal request");
    let mut no_actor = request.clone();
    no_actor.actor_id.clear();
    assert!(no_actor.validate().is_err());
    let mut duplicate = request;
    duplicate.slot_assignments.push(assignment);
    assert!(duplicate.validate().is_err());
}

#[test]
fn recipe_selection_request_validates_actor_and_candidate_query() {
    let request = RecipeSelectionRequest {
        actor_id: "planner".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        available_inputs: vec!["script".to_owned()],
        available_features: BTreeSet::from(["2d".to_owned()]),
    };
    request.validate().expect("valid recipe selection request");
    let mut no_actor = request.clone();
    no_actor.actor_id.clear();
    assert!(no_actor.validate().is_err());
    let mut no_tags = request.clone();
    no_tags.scenario_tags.clear();
    assert!(no_tags.validate().is_err());
    let mut duplicate_input = request;
    duplicate_input.available_inputs.push("script".to_owned());
    assert!(duplicate_input.validate().is_err());
}

#[test]
fn recipe_plan_request_validates_actor_query_and_assignments() {
    let assignment = RecipeSlotAssignment {
        pack_id: PackId::new("pack-card").expect("pack id"),
        version: "1.0.0".to_owned(),
        component_id: "card".to_owned(),
        slot_name: "headline".to_owned(),
        value: ComponentSlotValue::Text {
            text: "Course introduction".to_owned(),
        },
    };
    let request = RecipePlanRequest {
        workspace_id: WorkspaceId::default_workspace().expect("workspace"),
        project_id: ProjectId::new("recipe-plan-project").expect("project"),
        actor_id: "planner".to_owned(),
        base_revision_id: RevisionId::new("recipe-plan-base").expect("revision"),
        scenario_tags: vec!["training".to_owned()],
        available_inputs: vec!["script".to_owned()],
        available_features: BTreeSet::from(["2d".to_owned()]),
        slot_assignments: vec![assignment.clone()],
        branch_selections: Vec::new(),
    };
    request.validate().expect("valid recipe plan request");
    let mut no_actor = request.clone();
    no_actor.actor_id.clear();
    assert!(no_actor.validate().is_err());
    let mut no_tags = request.clone();
    no_tags.scenario_tags.clear();
    assert!(no_tags.validate().is_err());
    let mut duplicate = request;
    duplicate.slot_assignments.push(assignment);
    assert!(duplicate.validate().is_err());
}

#[test]
fn recipe_branch_kind_defaults_to_note_and_branch_selections_are_unique() {
    let note = RecipeOptionalBranch {
        branch_id: "note-branch".to_owned(),
        description: "Metadata-only branch".to_owned(),
        kind: RecipeBranchKind::Note,
    };
    let value = serde_json::to_value(&note).expect("note branch json");
    assert!(value.get("kind").is_none());
    let mut narration = note;
    narration.kind = RecipeBranchKind::ExistingNarration;
    let value = serde_json::to_value(&narration).expect("narration branch json");
    assert_eq!(value["kind"], "existing_narration");
    let asset = AssetRef {
        asset_id: AssetId::new("asset-narration").expect("asset id"),
        content_hash: ContentHash::from_bytes(b"existing narration"),
    };
    let selection = RecipeBranchSelection {
        branch_id: "existing-narration".to_owned(),
        asset,
    };
    let request = RecipePlanRequest {
        workspace_id: WorkspaceId::default_workspace().expect("workspace"),
        project_id: ProjectId::new("recipe-branch-project").expect("project"),
        actor_id: "planner".to_owned(),
        base_revision_id: RevisionId::new("recipe-branch-base").expect("revision"),
        scenario_tags: vec!["training".to_owned()],
        available_inputs: vec!["script".to_owned()],
        available_features: BTreeSet::from(["2d".to_owned()]),
        slot_assignments: Vec::new(),
        branch_selections: vec![selection.clone()],
    };
    request.validate().expect("valid branch selections");
    let mut duplicate = request;
    duplicate.branch_selections.push(selection);
    assert!(duplicate.validate().is_err());
}

#[test]
fn recipe_preparation_request_validates_recipe_query_and_assignments() {
    let assignment = RecipeSlotAssignment {
        pack_id: PackId::new("pack-card").expect("pack id"),
        version: "1.0.0".to_owned(),
        component_id: "card".to_owned(),
        slot_name: "headline".to_owned(),
        value: ComponentSlotValue::Text {
            text: "Course introduction".to_owned(),
        },
    };
    let request = RecipePreparationRequest {
        recipe_id: "recipe.training.explainer".to_owned(),
        version: "1.0.0".to_owned(),
        available_inputs: vec!["script".to_owned()],
        available_features: BTreeSet::from(["2d".to_owned()]),
        slot_assignments: vec![assignment.clone()],
    };
    request.validate().expect("valid preparation request");
    let mut no_recipe = request.clone();
    no_recipe.recipe_id.clear();
    assert!(no_recipe.validate().is_err());
    let mut duplicate_input = request.clone();
    duplicate_input.available_inputs.push("script".to_owned());
    assert!(duplicate_input.validate().is_err());
    let mut duplicate_assignment = request;
    duplicate_assignment.slot_assignments.push(assignment);
    assert!(duplicate_assignment.validate().is_err());
}

#[test]
fn recipe_manifest_validates_branch_prerequisites() {
    let mut recipe = manifest();
    recipe.prerequisites = vec![RecipePrerequisiteDeclaration {
        declaration_id: "probe-narration".to_owned(),
        branch_ids: vec!["existing-narration".to_owned()],
        capability: CapabilityId::MediaProbe,
        parameters: NodeParameters::MediaProbe {
            request: MediaProbeRequest {
                source: FileSource {
                    path: "lesson.mp4".to_owned(),
                    content_hash: ContentHash::from_bytes(b"lesson-source"),
                    byte_len: 1024,
                },
            },
        },
        provider: ProviderBuild {
            provider_id: "ffmpeg-media".to_owned(),
            version: "1".to_owned(),
            build_hash: ContentHash::from_bytes(b"ffmpeg-build"),
        },
        output_contract: OutputContract {
            media_type: "application/json".to_owned(),
            artifact_kind: ArtifactKind::MediaProbe,
            width: None,
            height: None,
            fps: None,
            frame_count: None,
        },
        input_hashes: BTreeMap::from([(
            "source".to_owned(),
            ContentHash::from_bytes(b"lesson-source"),
        )]),
        effects: BTreeSet::from([EffectKind::LocalCompute]),
    }];
    recipe
        .validate()
        .expect("prerequisite may reference an optional recipe branch");
    recipe
        .canonical_hash()
        .expect("reviewed recipe hash includes the prerequisite declaration");

    let mut undeclared_branch = recipe.clone();
    undeclared_branch.prerequisites[0].branch_ids = vec!["missing-branch".to_owned()];
    assert_eq!(
        undeclared_branch
            .validate()
            .expect_err("undeclared branch must be rejected")
            .code,
        ErrorCode::ValidationFailed
    );
    let mut duplicate_declaration = recipe.clone();
    duplicate_declaration
        .prerequisites
        .push(recipe.prerequisites[0].clone());
    assert_eq!(
        duplicate_declaration
            .validate()
            .expect_err("duplicate prerequisite declaration must be rejected")
            .code,
        ErrorCode::ValidationFailed
    );
}

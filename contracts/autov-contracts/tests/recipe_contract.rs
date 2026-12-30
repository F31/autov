use autov_contracts::component::ComponentSlotValue;
use autov_contracts::ids::PackId;
use autov_contracts::recipe::{
    RecipeCandidateQuery, RecipeComponentPin, RecipeManifest, RecipeOptionalBranch,
    RecipeSlotAssignment, RecipeSlotResolutionRequest, RECIPE_SCHEMA_VERSION,
};
use std::collections::BTreeSet;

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
        optional_branches: vec![RecipeOptionalBranch {
            branch_id: "existing-narration".to_owned(),
            description: "Reuse adopted narration instead of synthesizing speech".to_owned(),
        }],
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

use autov_contracts::capability::{CapabilityId, FileSource, MediaProbeRequest, ProviderBuild};
use autov_contracts::content::{ArtifactKind, ContentHash};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::ProjectId;
use autov_contracts::plan::{EffectKind, NodeParameters, OutputContract};
use autov_contracts::prerequisite::{
    CompiledRecipePrerequisiteNode, CompiledRecipePrerequisites, RecipePrerequisiteDeclaration,
    RecipePrerequisiteShareRequest, RECIPE_PREREQUISITE_SCHEMA_VERSION,
};
use autov_contracts::recipe::{
    RecipeBranchKind, RecipeManifest, RecipeOptionalBranch, RECIPE_SCHEMA_VERSION,
};
use autov_core::prerequisite_compiler::{
    compile_recipe_prerequisites, recipe_prerequisite_share_request,
};
use std::collections::{BTreeMap, BTreeSet};

fn declaration(
    id: &str,
    branch: &str,
    source_hash: &[u8],
    provider_version: &str,
    effects: BTreeSet<EffectKind>,
) -> RecipePrerequisiteDeclaration {
    RecipePrerequisiteDeclaration {
        declaration_id: id.to_owned(),
        branch_ids: vec![branch.to_owned()],
        capability: CapabilityId::MediaProbe,
        parameters: NodeParameters::MediaProbe {
            request: MediaProbeRequest {
                source: FileSource {
                    path: "lesson.mp4".to_owned(),
                    content_hash: ContentHash::from_bytes(source_hash),
                    byte_len: 4096,
                },
            },
        },
        provider: ProviderBuild {
            provider_id: "ffmpeg-media".to_owned(),
            version: provider_version.to_owned(),
            build_hash: ContentHash::from_bytes(b"ffmpeg-build-1"),
        },
        output_contract: OutputContract {
            media_type: "application/json".to_owned(),
            artifact_kind: ArtifactKind::MediaProbe,
            width: None,
            height: None,
            fps: None,
            frame_count: None,
        },
        input_hashes: BTreeMap::from([("source".to_owned(), ContentHash::from_bytes(source_hash))]),
        effects,
    }
}

fn request(declarations: Vec<RecipePrerequisiteDeclaration>) -> RecipePrerequisiteShareRequest {
    RecipePrerequisiteShareRequest {
        schema_version: RECIPE_PREREQUISITE_SCHEMA_VERSION,
        workspace_id: autov_contracts::ids::WorkspaceId::default_workspace()
            .expect("default workspace"),
        project_id: ProjectId::new("project-prerequisite").expect("project id"),
        recipe_id: "recipe.prerequisite.training".to_owned(),
        recipe_version: "1.0.0".to_owned(),
        recipe_hash: ContentHash::from_bytes(b"recipe-prerequisite-hash"),
        rules_version: "rules-1".to_owned(),
        budget_units: 100,
        declarations,
    }
}

fn node_for<'a>(
    compiled: &'a CompiledRecipePrerequisites,
    declaration_id: &str,
) -> &'a CompiledRecipePrerequisiteNode {
    compiled
        .nodes
        .iter()
        .find(|node| {
            node.source_declaration_ids
                .iter()
                .any(|source| source == declaration_id)
        })
        .expect("compiled prerequisite for declaration")
}

#[test]
fn identical_pure_prerequisites_share_one_node_and_keep_hash_stable() {
    let pure = BTreeSet::from([EffectKind::LocalCompute]);
    let first = declaration("d1", "intro", b"source-a", "v1", pure.clone());
    let second = declaration("d2", "outro", b"source-a", "v1", pure);
    let forward = compile_recipe_prerequisites(&request(vec![first.clone(), second.clone()]))
        .expect("compile forward declarations");
    let reversed = compile_recipe_prerequisites(&request(vec![second, first.clone()]))
        .expect("compile reversed declarations");
    let repeated = compile_recipe_prerequisites(&request(vec![
        first.clone(),
        declaration(
            "d2",
            "outro",
            b"source-a",
            "v1",
            BTreeSet::from([EffectKind::LocalCompute]),
        ),
    ]))
    .expect("compile repeated declarations (warm-cache equivalent)");

    assert_eq!(forward, reversed, "declaration order must not matter");
    assert_eq!(forward, repeated, "cache warmth must not matter");
    assert_eq!(forward.compiled_hash, reversed.compiled_hash);
    assert_eq!(forward.compiled_hash, repeated.compiled_hash);
    assert_eq!(forward.nodes.len(), 1);
    assert_eq!(forward.merged_declaration_count, 1);
    let node = &forward.nodes[0];
    assert!(node.shared);
    assert!(node.pure_compute);
    assert_eq!(node.required_by, ["intro", "outro"]);
    assert_eq!(node.source_declaration_ids, ["d1", "d2"]);
    assert_eq!(node.capability, CapabilityId::MediaProbe);
    assert_eq!(node.parameters, first.parameters);
    assert_eq!(node.provider, first.provider);
    assert_eq!(node.output_contract, first.output_contract);
    assert_eq!(node.input_hashes, first.input_hashes);
}

#[test]
fn side_effects_unknown_and_changed_implementation_stay_separate() {
    let pure = BTreeSet::from([EffectKind::LocalCompute]);
    let shared_a = declaration("shared-a", "intro", b"source-a", "v1", pure.clone());
    let shared_b = declaration("shared-b", "outro", b"source-a", "v1", pure.clone());
    let network = declaration(
        "network",
        "publish",
        b"source-a",
        "v1",
        BTreeSet::from([EffectKind::LocalCompute, EffectKind::Network]),
    );
    let changed_provider = declaration("provider-v2", "archive", b"source-a", "v2", pure.clone());
    let changed_input = declaration("source-b", "training", b"source-b", "v1", pure.clone());
    let unknown_a = declaration("unknown-a", "unknown-a", b"source-a", "v1", BTreeSet::new());
    let unknown_b = declaration("unknown-b", "unknown-b", b"source-a", "v1", BTreeSet::new());
    let compiled = compile_recipe_prerequisites(&request(vec![
        shared_a,
        shared_b,
        network,
        changed_provider,
        changed_input,
        unknown_a,
        unknown_b,
    ]))
    .expect("compile mixed declarations");

    assert_eq!(compiled.nodes.len(), 6);
    assert_eq!(compiled.merged_declaration_count, 1);
    let shared = node_for(&compiled, "shared-a");
    assert_eq!(shared, node_for(&compiled, "shared-b"));
    assert!(shared.shared);
    assert!(shared.pure_compute);
    assert_eq!(shared.required_by, ["intro", "outro"]);
    let network = node_for(&compiled, "network");
    assert!(!network.shared);
    assert!(!network.pure_compute);
    assert_eq!(network.required_by, ["publish"]);
    let provider = node_for(&compiled, "provider-v2");
    assert!(!provider.shared);
    assert!(provider.pure_compute);
    let input = node_for(&compiled, "source-b");
    assert!(!input.shared);
    assert!(input.pure_compute);
    assert_ne!(input.input_hashes, shared.input_hashes);
    let unknown_a = node_for(&compiled, "unknown-a");
    let unknown_b = node_for(&compiled, "unknown-b");
    assert!(!unknown_a.shared);
    assert!(!unknown_a.pure_compute);
    assert!(!unknown_b.shared);
    assert!(!unknown_b.pure_compute);
    assert_ne!(unknown_a.node_id, unknown_b.node_id);
}

#[test]
fn mismatched_capability_and_parameters_are_rejected() {
    let mut bad = declaration(
        "bad",
        "intro",
        b"source-a",
        "v1",
        BTreeSet::from([EffectKind::LocalCompute]),
    );
    bad.capability = CapabilityId::Scene2DRender;
    let error = compile_recipe_prerequisites(&request(vec![bad]))
        .expect_err("capability/parameter mismatch must be rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

#[test]
fn reviewed_recipe_manifest_projects_shared_branch_prerequisites() {
    let pure = BTreeSet::from([EffectKind::LocalCompute]);
    let recipe = RecipeManifest {
        schema_version: RECIPE_SCHEMA_VERSION,
        recipe_id: "recipe.prerequisite.manifest".to_owned(),
        version: "1.0.0".to_owned(),
        title: "Prerequisite recipe".to_owned(),
        summary: "Reviewed recipe with shared branch prerequisites".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: vec!["script".to_owned()],
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: Vec::new(),
        scenes: Vec::new(),
        optional_branches: vec![
            RecipeOptionalBranch {
                branch_id: "existing-narration".to_owned(),
                description: "Reuse adopted narration".to_owned(),
                kind: RecipeBranchKind::Note,
            },
            RecipeOptionalBranch {
                branch_id: "note".to_owned(),
                description: "Add a note branch".to_owned(),
                kind: RecipeBranchKind::Note,
            },
        ],
        prerequisites: vec![
            declaration("d1", "existing-narration", b"source-a", "v1", pure.clone()),
            declaration("d2", "note", b"source-a", "v1", pure),
        ],
    };
    recipe.validate().expect("recipe prerequisite validates");
    let recipe_hash = recipe.canonical_hash().expect("reviewed recipe hash");
    let share_request = recipe_prerequisite_share_request(
        autov_contracts::ids::WorkspaceId::default_workspace().expect("workspace"),
        ProjectId::new("project-prerequisite").expect("project id"),
        &recipe,
        recipe_hash.clone(),
        "rules-1",
        100,
    )
    .expect("project recipe prerequisites")
    .expect("non-empty prerequisites produce a request");
    assert_eq!(share_request.recipe_id, recipe.recipe_id);
    assert_eq!(share_request.recipe_hash, recipe_hash);
    let compiled =
        compile_recipe_prerequisites(&share_request).expect("compile recipe prerequisites");
    assert_eq!(compiled.nodes.len(), 1);
    assert!(compiled.nodes[0].shared);
    assert_eq!(
        compiled.nodes[0].required_by,
        ["existing-narration", "note"]
    );

    let mut empty = recipe;
    empty.prerequisites.clear();
    let empty_hash = empty.canonical_hash().expect("empty recipe hash");
    assert!(recipe_prerequisite_share_request(
        autov_contracts::ids::WorkspaceId::default_workspace().expect("workspace"),
        ProjectId::new("project-prerequisite").expect("project id"),
        &empty,
        empty_hash,
        "rules-1",
        100,
    )
    .expect("project empty prerequisites")
    .is_none());
}

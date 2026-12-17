use autov_contracts::capability::FileSource;
use autov_contracts::capability::FontResource;
use autov_contracts::component::ComponentInstance;
use autov_contracts::component_pack::{
    build_component_instance, ComponentDefinition, ComponentPackLicense, ComponentPackManifest,
    ComponentSlotDefinition, ComponentSlotKind, COMPONENT_PACK_SCHEMA_VERSION,
};
use autov_contracts::component_template::{
    ComponentLayerContent, ComponentLayerTemplate, ComponentTemplate, ComponentTextTemplate,
    TemplateNumber, TemplateText,
};
use autov_contracts::composition::{
    Canvas, Color, Composition, DurationSpec, Layer, LayerContent, PlacementMode, Scene, TextLayer,
    Transform, COMPOSITION_SCHEMA_VERSION,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{
    ComponentInstanceId, LayerId, PackId, PlanId, ProjectId, RevisionId, SceneId, WorkspaceId,
};
use autov_contracts::plan::{NodeParameters, PlanBody, PlanEnvelope, PlanScope, ResourceLimits};
use autov_contracts::project::{Project, Revision, VideoGoalSpec};
use autov_contracts::time::{Fps, RationalTime};
use autov_core::compiler::{
    compile_probe, compile_production, compile_production_with_packs, ProductionCompileInput,
};
use std::collections::{BTreeMap, BTreeSet};

fn sample_revision() -> (Project, Revision) {
    let workspace_id = WorkspaceId::new("default").expect("workspace");
    let project_id = ProjectId::new("project-1").expect("project");
    let revision_id = RevisionId::new("rev-1").expect("revision");
    let scene_id = SceneId::new("scene-1").expect("scene");
    let layer_id = LayerId::new("title").expect("layer");
    let composition = Composition {
        schema_version: COMPOSITION_SCHEMA_VERSION,
        canvas: Canvas::new(640, 360, Color::opaque(0, 0, 0)).expect("canvas"),
        scenes: vec![Scene {
            id: scene_id.clone(),
            duration: DurationSpec::fixed(RationalTime::new(1, 1, 1).expect("time"))
                .expect("duration"),
            layers: vec![Layer {
                id: layer_id,
                parent: None,
                transform: Transform::default(),
                opacity: 1.0,
                content: LayerContent::Text(TextLayer {
                    text: "你好，autov".to_owned(),
                    font_family: "Noto Sans SC".to_owned(),
                    font_fallbacks: vec![],
                    font_size: 48.0,
                    color: Color::opaque(255, 255, 255),
                    max_width: Some(560.0),
                    line_height: None,
                }),
            }],
            animations: Vec::new(),
        }],
        primary_scene_track: autov_contracts::composition::PrimarySceneTrack {
            id: autov_contracts::ids::TrackId::new("primary").expect("track"),
            muted: false,
            locked: false,
            placement: PlacementMode::Sequential {
                ordered_refs: vec![scene_id],
                constraints: Vec::new(),
            },
        },
        tracks: Vec::new(),
        components: Vec::new(),
        manual_locks: Vec::new(),
    };
    let project = Project {
        project_id: project_id.clone(),
        workspace_id,
        name: "M0 sample".to_owned(),
        goal: VideoGoalSpec::new("M0 sample"),
        head_revision_id: revision_id.clone(),
        head_revision_number: 1,
        aggregate_version: 1,
        created_at_ms: 1,
        updated_at_ms: 1,
    };
    let revision = Revision {
        revision_id,
        project_id,
        revision_number: 1,
        parent_revision_id: None,
        composition,
        adopted_artifacts: Vec::new(),
        command_digest: None,
        idempotency_key: None,
        created_at_ms: 1,
        actor: "test".to_owned(),
    };
    (project, revision)
}

#[test]
fn production_compilation_is_pure_and_has_two_typed_nodes() {
    let (project, revision) = sample_revision();
    let fonts = vec![FontResource {
        family: "Noto Sans SC".to_owned(),
        path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
        sha256: ContentHash::from_bytes(b"font"),
    }];
    let contract = compile_production(
        &project,
        &revision,
        &ProductionCompileInput {
            fps: Fps::new(30, 1).expect("fps"),
            fonts,
            video_codec: None,
        },
    )
    .expect("production compilation");
    assert_eq!(contract.graph.nodes.len(), 2);
    assert_eq!(contract.graph.edges.len(), 1);
    assert!(contract
        .graph
        .nodes
        .iter()
        .any(|node| { matches!(node.parameters, NodeParameters::RenderScene2D { .. }) }));
    let envelope =
        PlanEnvelope::new(PlanId::new("plan-test").expect("plan id"), contract).expect("envelope");
    envelope.verify_hash().expect("hash");
    assert_eq!(envelope.contract.cost_upper_bound, 0);
    assert_eq!(
        envelope.contract.resource_limits,
        ResourceLimits {
            cpu_cores: 1,
            memory_mb: 2048,
            disk_mb: 4096,
            max_workers: 1,
        }
    );
    assert_eq!(envelope.contract.expiry_ms, None);
    let PlanBody::Production(spec) = &envelope.contract.body else {
        panic!("expected production body");
    };
    assert!(spec.acceptance_rule_set.contains("m0.basic"));
}

#[test]
fn production_plan_rejects_workspace_scope_and_purpose_body_mismatch() {
    let (project, revision) = sample_revision();
    let fonts = vec![FontResource {
        family: "Noto Sans SC".to_owned(),
        path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
        sha256: ContentHash::from_bytes(b"font"),
    }];
    let contract = compile_production(
        &project,
        &revision,
        &ProductionCompileInput {
            fps: Fps::new(30, 1).expect("fps"),
            fonts,
            video_codec: None,
        },
    )
    .expect("production plan");
    let mut wrong_scope = contract.clone();
    wrong_scope.scope = PlanScope::Workspace {
        workspace_id: project.workspace_id.clone(),
    };
    assert!(wrong_scope.validate().is_err());
    let mut wrong_purpose = contract;
    wrong_purpose.purpose = autov_contracts::plan::PlanPurpose::Probe;
    assert!(wrong_purpose.validate().is_err());
}

#[test]
fn probe_compilation_is_workspace_operation_without_project() {
    let source = FileSource {
        path: "sample.mp4".to_owned(),
        content_hash: ContentHash::from_bytes(b"sample"),
        byte_len: 6,
    };
    let contract = compile_probe(&WorkspaceId::new("default").expect("workspace"), &source)
        .expect("probe compilation");
    let body = match &contract.body {
        autov_contracts::plan::PlanBody::Operation(operation) => operation,
        _ => panic!("expected operation plan"),
    };
    assert!(body.input_refs.len() == 1);
    assert!(contract.graph.edges.is_empty());
}

fn component_pack_manifest() -> ComponentPackManifest {
    ComponentPackManifest {
        schema_version: COMPONENT_PACK_SCHEMA_VERSION,
        pack_id: PackId::new("pack-card").expect("pack"),
        version: "1.0.0".to_owned(),
        license: ComponentPackLicense {
            identifier: "Apache-2.0".to_owned(),
            notice: None,
        },
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![ComponentDefinition {
            component_id: "card".to_owned(),
            stable_subobjects: vec!["subtitle".to_owned()],
            semantics: Vec::new(),
            slots: vec![ComponentSlotDefinition {
                name: "title".to_owned(),
                kind: ComponentSlotKind::Text,
                required: true,
                max_text_bytes: Some(64),
                minimum: None,
                maximum: None,
                unit: None,
                default: Some(autov_contracts::component::ComponentSlotValue::Text {
                    text: "Component title".to_owned(),
                }),
            }],
            template: ComponentTemplate {
                layers: vec![ComponentLayerTemplate {
                    subobject_id: "subtitle".to_owned(),
                    parent: None,
                    transform: Default::default(),
                    opacity: TemplateNumber::Literal { value: 1.0 },
                    content: ComponentLayerContent::Text(ComponentTextTemplate {
                        text: TemplateText::Slot {
                            name: "title".to_owned(),
                        },
                        font_family: "Noto Sans SC".to_owned(),
                        font_fallbacks: Vec::new(),
                        font_size: TemplateNumber::Literal { value: 20.0 },
                        color: Color::opaque(255, 255, 255),
                        max_width: None,
                        line_height: None,
                    }),
                }],
                animations: Vec::new(),
            },
            required_features: BTreeSet::from(["2d".to_owned()]),
        }],
    }
}

#[test]
fn production_compilation_requires_resolved_component_packs() {
    let (project, mut revision) = sample_revision();
    revision.composition.components.push(ComponentInstance {
        instance_id: ComponentInstanceId::new("component-1").expect("component instance"),
        scene_id: SceneId::new("scene-1").expect("scene"),
        component_id: "card".to_owned(),
        pack_id: PackId::new("pack-card").expect("pack"),
        pack_version: "1.0.0".to_owned(),
        pack_hash: ContentHash::from_bytes(b"pack-card-v1"),
        stable_subobject_ids: vec!["subtitle".to_owned()],
        slot_values: Default::default(),
        data_ref: None,
    });
    let error = compile_production(
        &project,
        &revision,
        &ProductionCompileInput {
            fps: Fps::new(30, 1).expect("fps"),
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,
        },
    )
    .expect_err("component instances need resolved packs");
    assert_eq!(error.code, ErrorCode::MissingInput);
    assert_eq!(error.stage.as_deref(), Some("component.expand"));
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_pack_not_registered")
    );
}

#[test]
fn production_compilation_expands_component_template_into_render_spec() {
    let (project, mut revision) = sample_revision();
    let pack = component_pack_manifest();
    let instance = build_component_instance(
        &pack,
        SceneId::new("scene-1").expect("scene"),
        ComponentInstanceId::new("component-1").expect("component instance"),
        "card",
        BTreeMap::new(),
        None,
    )
    .expect("component instance");
    revision.composition.components.push(instance);
    let contract = compile_production_with_packs(
        &project,
        &revision,
        &ProductionCompileInput {
            fps: Fps::new(30, 1).expect("fps"),
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,
        },
        std::slice::from_ref(&pack),
    )
    .expect("component template compiles");
    let render_spec = contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::RenderScene2D { spec } => Some(spec),
            _ => None,
        })
        .expect("render node");
    assert!(render_spec.composition.components.is_empty());
    let scene = &render_spec.composition.scenes[0];
    assert_eq!(scene.layers.len(), 2);
    assert!(scene.layers.iter().any(|layer| {
        matches!(
            &layer.content,
            LayerContent::Text(text) if text.text == "Component title"
        )
    }));
    assert_eq!(
        contract
            .input_asset_hashes
            .get("component-pack:pack-card@1.0.0"),
        Some(&pack.content_hash().expect("pack hash"))
    );
}

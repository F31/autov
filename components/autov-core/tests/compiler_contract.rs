use autov_contracts::capability::FileSource;
use autov_contracts::capability::FontResource;
use autov_contracts::component::ComponentInstance;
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
use autov_core::compiler::{compile_probe, compile_production, ProductionCompileInput};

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

#[test]
fn production_compilation_rejects_unexpanded_component_instances() {
    let (project, mut revision) = sample_revision();
    revision.composition.components.push(ComponentInstance {
        instance_id: ComponentInstanceId::new("component-1").expect("component instance"),
        scene_id: SceneId::new("scene-1").expect("scene"),
        component_id: "card".to_owned(),
        pack_id: PackId::new("pack-card").expect("pack"),
        pack_version: "1".to_owned(),
        pack_hash: ContentHash::from_bytes(b"pack-card-v1"),
        stable_subobject_ids: vec!["title".to_owned()],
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
    .expect_err("component instances are not yet expanded by the compiler");
    assert_eq!(error.code, ErrorCode::UnsupportedOperation);
    assert_eq!(error.stage.as_deref(), Some("compiler.composition"));
}

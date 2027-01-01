use autov_contracts::capability::FileSource;
use autov_contracts::capability::FontResource;
use autov_contracts::component::ComponentInstance;
use autov_contracts::component_pack::{
    build_component_instance, ComponentDefinition, ComponentPackLicense, ComponentPackManifest,
    ComponentSlotDefinition, ComponentSlotKind, COMPONENT_PACK_SCHEMA_VERSION,
};
use autov_contracts::component_template::{
    ComponentDatasetBarChartTemplate, ComponentDatasetTemplate, ComponentIsoStackTemplate,
    ComponentLayerContent, ComponentLayerTemplate, ComponentTemplate, ComponentTextTemplate,
    TemplateNumber, TemplateText,
};
use autov_contracts::composition::{
    Canvas, Color, Composition, DurationSpec, Layer, LayerContent, PlacementMode, Scene, TextLayer,
    Track, TrackItem, TrackItemSource, TrackKind, Transform, COMPOSITION_SCHEMA_VERSION,
};
use autov_contracts::content::{
    ArtifactKind, AssetRef, ContentHash, DatasetColumnSpec, DatasetReport, DatasetSnapshot,
    DatasetValueKind, DATASET_SNAPSHOT_SCHEMA_VERSION,
};
use autov_contracts::editability::{
    ComponentEditOperation, ComponentEditability, EditabilityLevel,
};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{
    AssetId, ComponentInstanceId, LayerId, PackId, PlanId, ProjectId, RevisionId, SceneId, TrackId,
    TrackItemId, WorkspaceId,
};
use autov_contracts::illustration::{IllustrationKind, FEATURE_2_5D};
use autov_contracts::media_cut::{MediaCutMode, MediaCutRequest};
use autov_contracts::media_decode::MediaDecodeRequest;
use autov_contracts::media_encoder::VideoEncoderSelectionReason;
use autov_contracts::media_ops::MediaOpRequest;
use autov_contracts::plan::{
    NodeParameters, OperationKind, PlanBody, PlanEnvelope, PlanPurpose, PlanScope, ResourceLimits,
};
use autov_contracts::project::{Project, ProjectState, Revision, VideoGoalSpec};
use autov_contracts::time::{Fps, FrameRange, RationalTime, SampleRange, TimeInterval};
use autov_core::compiler::{
    compile_media_op, compile_preview_frame_with_packs, compile_probe, compile_production,
    compile_production_with_packs, ProductionCompileInput,
};
use serde_json::json;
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

                clip_rect: None,

                overlay_role: None,

                overlay_target: None,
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
        illustration: None,

        cue_bindings: Vec::new(),
    };
    let project = Project {
        project_id: project_id.clone(),
        workspace_id,
        name: "M0 sample".to_owned(),
        goal: VideoGoalSpec::new("M0 sample"),
        head_revision_id: revision_id.clone(),
        head_revision_number: 1,
        aggregate_version: 1,
        state: ProjectState::Active,
        metadata_version: 1,
        recycled_from_state: None,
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
        pack_document_pins: Vec::new(),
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

            audio_sample_rate: None,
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
    let encode_spec = contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::MediaCompose { spec } => Some(spec),
            _ => None,
        })
        .expect("media compose spec");
    let selection = encode_spec
        .video_encoder_selection
        .as_ref()
        .expect("software encoder selection in plan");
    assert_eq!(selection.encoder, encode_spec.video_codec);
    assert_eq!(selection.encoder, "libopenh264");
    assert!(!selection.fallback_used);
    assert_eq!(
        selection.reason,
        VideoEncoderSelectionReason::SoftwareBaseline
    );
    let mut mismatched = encode_spec.clone();
    mismatched.video_codec = "h264_nvenc".to_owned();
    let error = mismatched
        .validate_encoder_selection()
        .expect_err("mismatched encoder selection must be rejected");
    assert_eq!(error.code, ErrorCode::PlanStructure);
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

            audio_sample_rate: None,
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
                dataset: None,
            },
            illustration: None,
            styles: Vec::new(),
            animation_intents: Vec::new(),
            required_features: BTreeSet::from(["2d".to_owned()]),
            editability: Some(ComponentEditability {
                levels: BTreeSet::from([EditabilityLevel::E1, EditabilityLevel::E2]),
                operations: BTreeSet::from([
                    ComponentEditOperation::SetSlot,
                    ComponentEditOperation::SetDataRef,
                    ComponentEditOperation::OverrideTransform,
                    ComponentEditOperation::OverrideOpacity,
                    ComponentEditOperation::OverrideText,
                    ComponentEditOperation::OverrideColor,
                ]),
            }),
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
        style_override: None,
        animation_intent: None,
        manual_override: BTreeMap::new(),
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

            audio_sample_rate: None,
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

            audio_sample_rate: None,
        },
        std::slice::from_ref(&pack),
        &BTreeMap::new(),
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

#[test]
fn production_compilation_marks_isometric_illustration_in_render_spec() {
    let (project, mut revision) = sample_revision();
    let mut pack = component_pack_manifest();
    pack.allowed_features.insert(FEATURE_2_5D.to_owned());
    pack.components[0].illustration = Some(IllustrationKind::Isometric2p5d);
    pack.components[0]
        .required_features
        .insert(FEATURE_2_5D.to_owned());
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

            audio_sample_rate: None,
        },
        std::slice::from_ref(&pack),
        &BTreeMap::new(),
    )
    .expect("illustrative component compiles");
    let render_spec = contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::RenderScene2D { spec } => Some(spec),
            _ => None,
        })
        .expect("render node");
    assert_eq!(
        render_spec.composition.illustration,
        Some(IllustrationKind::Isometric2p5d)
    );
}

#[test]
fn production_compilation_expands_isometric_stack_plates() {
    let (project, mut revision) = sample_revision();
    let mut pack = component_pack_manifest();
    pack.allowed_features.insert(FEATURE_2_5D.to_owned());
    pack.components[0].illustration = Some(IllustrationKind::Isometric2p5d);
    pack.components[0]
        .required_features
        .insert(FEATURE_2_5D.to_owned());
    pack.components[0].template.layers[0].content =
        ComponentLayerContent::IsoStack(ComponentIsoStackTemplate {
            plate_count: TemplateNumber::Literal { value: 3.0 },
            plate_width: TemplateNumber::Literal { value: 140.0 },
            plate_height: TemplateNumber::Literal { value: 56.0 },
            plate_gap: TemplateNumber::Literal { value: 9.0 },
            color: Color::opaque(20, 40, 60),
        });
    if let Some(editability) = &mut pack.components[0].editability {
        editability
            .operations
            .remove(&ComponentEditOperation::OverrideText);
    }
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

            audio_sample_rate: None,
        },
        std::slice::from_ref(&pack),
        &BTreeMap::new(),
    )
    .expect("isometric stack component compiles");
    let render_spec = contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::RenderScene2D { spec } => Some(spec),
            _ => None,
        })
        .expect("render node");
    assert_eq!(
        render_spec.composition.illustration,
        Some(IllustrationKind::Isometric2p5d)
    );
    let plates: Vec<_> = render_spec.composition.scenes[0]
        .layers
        .iter()
        .filter(|layer| layer.id.as_str().starts_with("component-iso-"))
        .collect();
    assert_eq!(plates.len(), 3);
    assert!(plates.iter().all(|layer| matches!(
        &layer.content,
        LayerContent::Rect(rect)
            if rect.width == 140.0
                && rect.height == 56.0
                && rect.color == Color::opaque(20, 40, 60)
    )));
}

#[test]
fn production_compilation_expands_dataset_rows_and_records_dataset_hash() {
    let (project, mut revision) = sample_revision();
    let mut pack = component_pack_manifest();
    pack.components[0].stable_subobjects.push("bar".to_owned());
    pack.components[0].template.dataset = Some(ComponentDatasetTemplate::BarChart(
        ComponentDatasetBarChartTemplate {
            key_column: "product_id".to_owned(),
            value_column: "price".to_owned(),
            unit: None,
            max_rows: 8,
            bar_subobject_id: "bar".to_owned(),
            origin_x: 0.0,
            baseline_y: 100.0,
            bar_width: 10.0,
            bar_gap: 5.0,
            max_height: 50.0,
            bar_color: Color::opaque(80, 160, 240),
            label: None,
        },
    ));
    let snapshot = DatasetSnapshot {
        schema_version: DATASET_SNAPSHOT_SCHEMA_VERSION,
        report: DatasetReport {
            source: "inventory".to_owned(),
            source_hash: ContentHash::from_bytes(b"inventory-source"),
            key: "product_id".to_owned(),
            row_count: 2,
            columns: vec![
                DatasetColumnSpec {
                    name: "product_id".to_owned(),
                    kind: DatasetValueKind::String,
                    unit: None,
                    required: true,
                },
                DatasetColumnSpec {
                    name: "price".to_owned(),
                    kind: DatasetValueKind::Number,
                    unit: None,
                    required: true,
                },
            ],
            diagnostics: Vec::new(),
        },
        rows: vec![
            json!({ "product_id": "p1", "price": 10.0 }),
            json!({ "product_id": "p2", "price": 20.0 }),
        ],
    };
    let snapshot_bytes = serde_json::to_vec(&snapshot).expect("serialize snapshot");
    let dataset_hash = ContentHash::from_bytes(&snapshot_bytes);
    let instance = build_component_instance(
        &pack,
        SceneId::new("scene-1").expect("scene"),
        ComponentInstanceId::new("component-1").expect("component instance"),
        "card",
        BTreeMap::new(),
        Some(AssetRef {
            asset_id: AssetId::new("dataset-1").expect("asset id"),
            content_hash: dataset_hash.clone(),
        }),
    )
    .expect("dataset component instance");
    revision.composition.components.push(instance);
    let datasets = BTreeMap::from([(dataset_hash.clone(), snapshot)]);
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

            audio_sample_rate: None,
        },
        std::slice::from_ref(&pack),
        &datasets,
    )
    .expect("dataset component compiles");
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
    let bar_color = Color::opaque(80, 160, 240);
    assert_eq!(
        scene
            .layers
            .iter()
            .filter(|layer| matches!(
                &layer.content,
                LayerContent::Rect(rect) if rect.color == bar_color
            ))
            .count(),
        2
    );
    assert_eq!(
        contract.input_asset_hashes.get(&format!(
            "component-dataset:dataset-1@{}",
            dataset_hash.as_str()
        )),
        Some(&dataset_hash)
    );
    assert_eq!(
        contract
            .input_asset_hashes
            .get("component-pack:pack-card@1.0.0"),
        Some(&pack.content_hash().expect("pack hash"))
    );
}

#[test]
fn preview_frame_compilation_reuses_production_render_basis_for_one_frame() {
    let (project, revision) = sample_revision();
    let fonts = vec![FontResource {
        family: "Noto Sans SC".to_owned(),
        path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
        sha256: ContentHash::from_bytes(b"font"),
    }];
    let input = ProductionCompileInput {
        fps: Fps::new(30, 1).expect("fps"),
        fonts: fonts.clone(),
        video_codec: None,

        audio_sample_rate: None,
    };
    let production = compile_production(&project, &revision, &input).expect("production plan");
    let preview =
        compile_preview_frame_with_packs(&project, &revision, &input, &[], &BTreeMap::new(), 7)
            .expect("preview plan");
    assert_eq!(preview.purpose, PlanPurpose::Preview);
    match &preview.body {
        PlanBody::Operation(spec) => {
            assert_eq!(spec.operation_kind, OperationKind::Preview);
            assert_eq!(spec.output_contract.media_type, "image/png");
            assert_eq!(
                spec.output_contract.artifact_kind,
                ArtifactKind::PreviewFrame
            );
            assert_eq!(spec.output_contract.frame_count, Some(1));
        }
        other => panic!("unexpected preview body: {other:?}"),
    }
    let render_spec = |contract: &autov_contracts::plan::PlanContract| {
        contract
            .graph
            .nodes
            .iter()
            .find_map(|node| match &node.parameters {
                NodeParameters::RenderScene2D { spec } => Some(spec.clone()),
                _ => None,
            })
            .expect("render spec")
    };
    let preview_spec = render_spec(&preview);
    let production_spec = render_spec(&production);
    assert_eq!(preview_spec.composition, production_spec.composition);
    assert_eq!(preview_spec.timeline, production_spec.timeline);
    assert_eq!(preview_spec.fonts, production_spec.fonts);
    assert_eq!(preview_spec.width, production_spec.width);
    assert_eq!(preview_spec.height, production_spec.height);
    assert_eq!(
        preview_spec.frame_range,
        FrameRange {
            first_frame: 7,
            end_frame_exclusive: 8,
            frame_count: 1,
        }
    );
    assert!(production_spec.frame_range.frame_count > 7);

    let total_frames = production_spec.frame_range.frame_count;
    let error = compile_preview_frame_with_packs(
        &project,
        &revision,
        &input,
        &[],
        &BTreeMap::new(),
        total_frames,
    )
    .expect_err("frame index at the exclusive end must be rejected");
    assert_eq!(error.code, ErrorCode::InvalidInput);
}

#[test]
fn per_node_manifest_keys_invalidate_font_and_provider_changes() {
    use autov_contracts::capability::FontResource;
    use autov_contracts::content::ContentHash;
    use autov_contracts::ids::PlanId;
    use autov_contracts::plan::PlanEnvelope;
    use autov_core::render_cache::manifest_for_node;

    let (project, revision) = sample_revision();
    let base_font = FontResource {
        family: "Noto Sans SC".to_owned(),
        path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
        sha256: ContentHash::from_bytes(b"font-v1"),
    };
    let input = autov_core::compiler::ProductionCompileInput {
        fps: Fps::new(30, 1).expect("fps"),
        fonts: vec![base_font.clone()],
        video_codec: None,

        audio_sample_rate: None,
    };
    let first = compile_production(&project, &revision, &input).expect("first compile");
    let render_id = first
        .graph
        .nodes
        .iter()
        .find(|node| matches!(node.parameters, NodeParameters::RenderScene2D { .. }))
        .expect("render node")
        .node_id
        .clone();
    let first_envelope =
        PlanEnvelope::new(PlanId::new("plan-seg-font-1").expect("id"), first).expect("envelope");
    let first_manifest = manifest_for_node(&first_envelope, &render_id)
        .expect("manifest")
        .expect("render manifest");
    let first_key = first_manifest.cache_key().expect("key");

    let mut changed_font = base_font;
    changed_font.sha256 = ContentHash::from_bytes(b"font-v2");
    let changed_input = autov_core::compiler::ProductionCompileInput {
        fps: Fps::new(30, 1).expect("fps"),
        fonts: vec![changed_font],
        video_codec: None,

        audio_sample_rate: None,
    };
    let second = compile_production(&project, &revision, &changed_input).expect("second compile");
    let second_envelope =
        PlanEnvelope::new(PlanId::new("plan-seg-font-2").expect("id"), second).expect("envelope");
    let second_manifest = manifest_for_node(&second_envelope, &render_id)
        .expect("manifest")
        .expect("render manifest");
    assert_ne!(first_key, second_manifest.cache_key().expect("key"));

    let mut changed_contract = first_envelope.contract.clone();
    for build in changed_contract.provider_builds.values_mut() {
        build.version.push_str("-changed");
    }
    for binding in changed_contract.node_bindings.values_mut() {
        binding.provider_version.push_str("-changed");
    }
    let provider_envelope = PlanEnvelope::new(
        PlanId::new("plan-seg-provider").expect("id"),
        changed_contract,
    )
    .expect("provider envelope");
    let provider_manifest = manifest_for_node(&provider_envelope, &render_id)
        .expect("provider manifest")
        .expect("render manifest");
    assert_ne!(first_key, provider_manifest.cache_key().expect("key"));
    let observed =
        autov_core::render_cache::observed_dependencies_for_node(&first_envelope, &render_id)
            .expect("observed dependencies");
    assert!(!observed.is_empty());
    assert!(!autov_core::render_cache::has_undeclared_dependencies(
        &first_manifest,
        &observed,
    ));
    let mut undeclared = first_manifest;
    undeclared.refs.clear();
    assert!(autov_core::render_cache::has_undeclared_dependencies(
        &undeclared,
        &observed,
    ));
}

#[test]
fn segment_manifest_changes_with_cross_segment_track_or_global_pack_hash() {
    use autov_contracts::capability::FontResource;
    use autov_contracts::content::ContentHash;
    use autov_contracts::ids::PlanId;
    use autov_contracts::plan::PlanEnvelope;
    use autov_core::render_cache::manifest_for_node;

    let (project, revision) = sample_revision();
    let contract = compile_production(
        &project,
        &revision,
        &ProductionCompileInput {
            fps: Fps::new(30, 1).expect("fps"),
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font-v1"),
            }],
            video_codec: None,

            audio_sample_rate: None,
        },
    )
    .expect("compile");
    let render_id = contract
        .graph
        .nodes
        .iter()
        .find(|node| matches!(node.parameters, NodeParameters::RenderScene2D { .. }))
        .expect("render node")
        .node_id
        .clone();
    let base = PlanEnvelope::new(PlanId::new("plan-seg-cue-base").expect("id"), contract)
        .expect("base envelope");
    let base_key = manifest_for_node(&base, &render_id)
        .expect("base manifest")
        .expect("render manifest")
        .cache_key()
        .expect("key");

    let mut cue_contract = base.contract.clone();
    for node in &mut cue_contract.graph.nodes {
        if let NodeParameters::RenderScene2D { spec } = &mut node.parameters {
            spec.composition
                .tracks
                .push(autov_contracts::composition::Track {
                    id: autov_contracts::ids::TrackId::new("cue-track").expect("track id"),
                    kind: autov_contracts::composition::TrackKind::Overlay,
                    z_order: 0,
                    muted: false,
                    locked: false,
                    items: Vec::new(),
                });
        }
    }
    let cue_envelope = PlanEnvelope::new(PlanId::new("plan-seg-cue").expect("id"), cue_contract)
        .expect("cue envelope");
    assert_ne!(
        base_key,
        manifest_for_node(&cue_envelope, &render_id)
            .expect("cue manifest")
            .expect("render manifest")
            .cache_key()
            .expect("key")
    );

    let mut pack_contract = base.contract.clone();
    pack_contract.input_asset_hashes.insert(
        "brand:global".to_owned(),
        ContentHash::from_bytes(b"brand-v2"),
    );
    let pack_envelope =
        PlanEnvelope::new(PlanId::new("plan-seg-brand").expect("id"), pack_contract)
            .expect("brand envelope");
    assert_ne!(
        base_key,
        manifest_for_node(&pack_envelope, &render_id)
            .expect("brand manifest")
            .expect("render manifest")
            .cache_key()
            .expect("key")
    );
}

#[test]
fn pure_compiler_is_deterministic_and_rejects_typed_graph_errors() {
    use autov_contracts::capability::FontResource;
    use autov_contracts::content::ContentHash;
    use autov_contracts::ids::PlanId;
    use autov_contracts::plan::PlanEnvelope;

    let (project, revision) = sample_revision();
    let input = ProductionCompileInput {
        fps: Fps::new(30, 1).expect("fps"),
        fonts: vec![FontResource {
            family: "Noto Sans SC".to_owned(),
            path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
            sha256: ContentHash::from_bytes(b"font-v1"),
        }],
        video_codec: None,

        audio_sample_rate: None,
    };
    let first = compile_production(&project, &revision, &input).expect("first compile");
    let second = compile_production(&project, &revision, &input).expect("second compile");
    assert_eq!(first, second);

    let mut bad_port = first.clone();
    bad_port.graph.edges[0].to_port = "untyped_frames".to_owned();
    let error = PlanEnvelope::new(PlanId::new("plan-bad-port").expect("id"), bad_port)
        .expect_err("unknown typed input port must be rejected");
    assert_eq!(error.code, ErrorCode::PlanStructure);

    let mut reverse_edge = first.clone();
    let render_id = first
        .graph
        .nodes
        .iter()
        .find(|node| matches!(node.parameters, NodeParameters::RenderScene2D { .. }))
        .expect("render node")
        .node_id
        .clone();
    let encode_id = first
        .graph
        .nodes
        .iter()
        .find(|node| matches!(node.parameters, NodeParameters::MediaCompose { .. }))
        .expect("encode node")
        .node_id
        .clone();
    reverse_edge
        .graph
        .edges
        .push(autov_contracts::plan::GraphEdge {
            from: encode_id,
            to: render_id,
            from_port: "frames".to_owned(),
            to_port: "frames".to_owned(),
        });
    let error = PlanEnvelope::new(PlanId::new("plan-reverse-port").expect("id"), reverse_edge)
        .expect_err("reverse typed edge must be rejected");
    assert_eq!(error.code, ErrorCode::PlanStructure);

    let mut too_many = first.clone();
    let template = too_many
        .graph
        .nodes
        .iter()
        .find(|node| matches!(node.parameters, NodeParameters::RenderScene2D { .. }))
        .expect("render node")
        .clone();
    for index in 0..autov_contracts::plan::MAX_PLAN_NODES {
        let mut cloned = template.clone();
        cloned.node_id = autov_contracts::ids::NodeId::new(format!("zz-clone-{index:03}"))
            .expect("clone node id");
        too_many.graph.nodes.push(cloned);
    }
    let error = PlanEnvelope::new(PlanId::new("plan-too-many-nodes").expect("id"), too_many)
        .expect_err("graph node limit must be enforced");
    assert_eq!(error.code, ErrorCode::PlanLimitReached);

    let no_fonts = ProductionCompileInput {
        fonts: Vec::new(),
        ..input
    };
    let error = compile_production(&project, &revision, &no_fonts)
        .expect_err("missing fonts must fail as missing input");
    assert_eq!(error.code, ErrorCode::MissingInput);
}

#[test]
fn production_render_segments_use_absolute_timeline_frame_ranges() {
    let (project, mut revision) = sample_revision();
    let first = SceneId::new("scene-a").expect("scene id");
    let second = SceneId::new("scene-b").expect("scene id");
    let mut scene_a = revision.composition.scenes[0].clone();
    scene_a.id = first.clone();
    scene_a.duration =
        DurationSpec::fixed(RationalTime::new(1, 1, 3).expect("time")).expect("duration");
    let mut scene_b = scene_a.clone();
    scene_b.id = second.clone();
    scene_b.layers[0].id = LayerId::new("title-b").expect("layer id");
    revision.composition.scenes = vec![scene_a, scene_b];
    revision.composition.primary_scene_track.placement = PlacementMode::Sequential {
        ordered_refs: vec![first, second],
        constraints: Vec::new(),
    };
    let fonts = vec![FontResource {
        family: "Noto Sans SC".to_owned(),
        path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
        sha256: ContentHash::from_bytes(b"font"),
    }];
    let contract = compile_production(
        &project,
        &revision,
        &ProductionCompileInput {
            fps: Fps::new(30_000, 1001).expect("fps"),
            fonts,
            video_codec: None,

            audio_sample_rate: Some(48_000),
        },
    )
    .expect("production compilation");
    let mut ranges: Vec<FrameRange> = contract
        .graph
        .nodes
        .iter()
        .filter_map(|node| match &node.parameters {
            NodeParameters::RenderScene2D { spec } => Some(spec.frame_range),
            _ => None,
        })
        .collect();
    ranges.sort_by_key(|range| range.first_frame);
    assert_eq!(
        ranges,
        vec![
            FrameRange {
                first_frame: 0,
                end_frame_exclusive: 10,
                frame_count: 10,
            },
            FrameRange {
                first_frame: 10,
                end_frame_exclusive: 20,
                frame_count: 10,
            },
        ]
    );
    let mux_timing = contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::MediaCompose { spec } => spec.mux_timing,
            _ => None,
        })
        .expect("audio sample rate must produce mux timing");
    assert_eq!(mux_timing.fps, Fps::new(30_000, 1001).expect("fps"));
    assert_eq!(mux_timing.sample_rate, 48_000);
    assert_eq!(
        mux_timing.audio_timing.presentation,
        SampleRange {
            first_sample: 0,
            end_sample_exclusive: 32_000,
            sample_count: 32_000,
        }
    );
    assert_eq!(mux_timing.audio_timing.encoded_sample_count, 32_000);
    assert_eq!(
        mux_timing.video_first_pts,
        RationalTime::new(0, 1001, 30_000).expect("video pts")
    );
}

#[test]
fn media_op_compilation_builds_workspace_operation_plan() {
    let workspace = WorkspaceId::new("default").expect("workspace");
    let source = FileSource {
        path: "source.mp4".to_owned(),
        content_hash: ContentHash::from_bytes(b"media-op-source"),
        byte_len: 123,
    };
    let fps = Fps::new(30, 1).expect("fps");
    let request = MediaOpRequest::Cut {
        request: MediaCutRequest {
            source: source.clone(),
            output_path: "staging/cut.mp4".to_owned(),
            interval: TimeInterval::new(
                RationalTime::zero(),
                RationalTime::new(1, 1, 10).expect("end"),
            )
            .expect("interval"),
            fps,
            video_codec: "libopenh264".to_owned(),
            mode: MediaCutMode::ReencodeExact,
            preserve_audio: false,
        },
    };
    let contract = compile_media_op(&workspace, &request).expect("media op plan");
    assert_eq!(contract.purpose, PlanPurpose::MediaOp);
    match &contract.body {
        PlanBody::Operation(spec) => assert_eq!(spec.operation_kind, OperationKind::MediaOp),
        other => panic!("unexpected media op plan body: {other:?}"),
    }
    assert_eq!(contract.graph.nodes.len(), 1);
    assert_eq!(
        contract.graph.nodes[0].capability,
        autov_contracts::capability::CapabilityId::MediaOps
    );
    assert!(matches!(
        contract.graph.nodes[0].parameters,
        NodeParameters::MediaOp { .. }
    ));
    let binding = contract
        .node_bindings
        .values()
        .next()
        .expect("media op node binding");
    assert_eq!(binding.provider_id, "autov-providers-ffmpeg");
    assert!(contract
        .input_asset_hashes
        .values()
        .any(|hash| hash == &source.content_hash));

    let decode = MediaOpRequest::Decode {
        request: MediaDecodeRequest {
            source,
            output_dir: "frames".to_owned(),
            fps,
            width: None,
            height: None,
            start_ms: None,
            end_ms: None,
        },
    };
    let error = compile_media_op(&workspace, &decode)
        .expect_err("decode directory is not a final artifact");
    assert_eq!(error.code, ErrorCode::UnsupportedOperation);
}

#[test]
fn production_narration_track_compiles_imported_audio_input_and_timing() {
    let (project, mut revision) = sample_revision();
    let audio_hash = ContentHash::from_bytes(b"narration wav fixture");
    revision.composition.tracks = vec![Track {
        id: TrackId::new("audio-track").expect("track id"),
        kind: TrackKind::Audio,
        z_order: 0,
        muted: false,
        locked: false,
        items: vec![TrackItem {
            id: TrackItemId::new("narration-item").expect("item id"),
            source: TrackItemSource::Asset {
                asset: AssetRef {
                    asset_id: AssetId::new("asset-narration").expect("asset id"),
                    content_hash: audio_hash.clone(),
                },
            },
            start: RationalTime::zero(),
            duration: RationalTime::new(1, 1, 1).expect("duration"),
            source_range: None,
            speed: Default::default(),
        }],
    }];
    let fonts = vec![FontResource {
        family: "Noto Sans SC".to_owned(),
        path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
        sha256: ContentHash::from_bytes(b"font"),
    }];
    let input = ProductionCompileInput {
        fps: Fps::new(30, 1).expect("fps"),
        fonts,
        video_codec: None,
        audio_sample_rate: Some(48_000),
    };
    let contract = compile_production(&project, &revision, &input).expect("production plan");
    let spec = contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::MediaCompose { spec } => Some(spec),
            _ => None,
        })
        .expect("media compose node");
    assert_eq!(
        spec.audio_input
            .as_ref()
            .map(|audio| audio.content_hash.clone()),
        Some(audio_hash.clone())
    );
    let timing = spec.mux_timing.as_ref().expect("narration mux timing");
    assert_eq!(timing.sample_rate, 48_000);
    assert_eq!(
        timing.audio_timing.presentation,
        SampleRange {
            first_sample: 0,
            end_sample_exclusive: 48_000,
            sample_count: 48_000,
        }
    );
    assert_eq!(
        contract.input_asset_hashes.get("audio:narration"),
        Some(&audio_hash)
    );

    let mut no_rate = input.clone();
    no_rate.audio_sample_rate = None;
    let error = compile_production(&project, &revision, &no_rate)
        .expect_err("narration audio requires a probed sample rate");
    assert_eq!(error.code, ErrorCode::MissingInput);

    revision.composition.tracks[0].items[0].start =
        RationalTime::new(1, 1, 2).expect("offset start");
    revision.composition.tracks[0].items[0].duration =
        RationalTime::new(1, 1, 2).expect("shortened duration");
    let error = compile_production(&project, &revision, &input)
        .expect_err("offset narration must not be silently trimmed");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

#[test]
fn production_video_source_clip_compiles_frame_aligned_overlay() {
    let (project, mut revision) = sample_revision();
    let video_hash = ContentHash::from_bytes(b"video source clip fixture");
    revision.composition.tracks = vec![Track {
        id: TrackId::new("video-track").expect("track id"),
        kind: TrackKind::Overlay,
        z_order: 1,
        muted: false,
        locked: false,
        items: vec![TrackItem {
            id: TrackItemId::new("video-clip").expect("item id"),
            source: TrackItemSource::Asset {
                asset: AssetRef {
                    asset_id: AssetId::new("asset-video").expect("asset id"),
                    content_hash: video_hash.clone(),
                },
            },
            start: RationalTime::new(15, 1, 30).expect("start frame 15"),
            duration: RationalTime::new(15, 1, 30).expect("15 frames"),
            source_range: Some(
                TimeInterval::new(
                    RationalTime::zero(),
                    RationalTime::new(15, 1, 30).expect("15 source frames"),
                )
                .expect("source interval"),
            ),
            speed: Default::default(),
        }],
    }];
    let fonts = vec![FontResource {
        family: "Noto Sans SC".to_owned(),
        path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
        sha256: ContentHash::from_bytes(b"font"),
    }];
    let input = ProductionCompileInput {
        fps: Fps::new(30, 1).expect("fps"),
        fonts,
        video_codec: None,
        audio_sample_rate: None,
    };
    let contract = compile_production(&project, &revision, &input).expect("production plan");
    let spec = contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::MediaCompose { spec } => Some(spec),
            _ => None,
        })
        .expect("media compose node");
    assert_eq!(spec.video_clips.len(), 1);
    let clip = &spec.video_clips[0];
    assert_eq!(clip.content_hash, video_hash);
    assert_eq!(clip.start_frame, 15);
    assert_eq!(clip.frame_count, 15);
    assert_eq!(clip.source_start_frame, 0);
    assert_eq!(
        contract.input_asset_hashes.get("video:source-0"),
        Some(&clip.content_hash)
    );

    revision.composition.tracks[0].items[0].start =
        RationalTime::new(1, 1, 31).expect("non-frame-aligned start");
    revision.composition.tracks[0].items[0].duration =
        RationalTime::new(15, 1, 30).expect("duration");
    let error = compile_production(&project, &revision, &input)
        .expect_err("non-frame-aligned video clips must be rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

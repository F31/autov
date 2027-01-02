use autov_app::service::HostService;
use autov_app::worker_heartbeat::WorkerHeartbeatRegistry;
use autov_app::worker_proxy::{worker_providers, WorkerProcessClient};
use autov_contracts::analysis::{
    AdoptClipCandidateRequest, AnalysisArtifact, AnalysisArtifactKind, AnalysisArtifactRecord,
    AnalysisSourceRef, AnalysisTimeRange, CandidateReviewState, CandidateSeed, CandidateSeedKind,
    ClipCandidate, ClipCandidateSet, GenerateClipCandidatesRequest, RegisterAuthorSubtitleRequest,
    TranscriptArtifact, TranscriptCue, ANALYSIS_SCHEMA_VERSION,
};
use autov_contracts::analysis::{
    NormalizedRect as AnalysisNormalizedRect, ReframeAspect, VisualContentKind,
};
use autov_contracts::analysis_chunks::{
    AnalysisCoverageStatus, ChunkCheckpoint, PlanAnalysisChunksRequest,
};
use autov_contracts::analysis_reframe::{BuildReframePlansRequest, KeyContentRegion};
use autov_contracts::analysis_subtitles::SubtitleFormat;
use autov_contracts::api::{
    CreateAcceptanceReportRequest, CreateMediaOpPlanRequest, CreateProductionPlanRequest,
    HostRequest, HostResponse, InstallHostSkillRequest, PreviewComponentDetachRequest,
    RegisterComponentPackRequest, SetComponentPackLifecycleRequest, SetHostSkillLifecycleRequest,
    StartJobRequest,
};
use autov_contracts::capability::{
    FileSource, FontResource, MediaComposeRequest, MediaComposeResult, MediaProbeRequest,
    MediaProbeResult, RenderSpec, RenderedFrames,
};
use autov_contracts::checks::CheckTarget;
use autov_contracts::component::{
    ComponentOverrideProperty, ComponentOverrideValue, ComponentSlotValue,
};
use autov_contracts::component_detach::ComponentDetachLossKind;
use autov_contracts::component_pack::{
    build_component_instance, ComponentAnimationIntentDefinition, ComponentDefinition,
    ComponentPackLicense, ComponentPackManifest, ComponentSlotDefinition, ComponentSlotKind,
    ComponentStyleDefinition, ComponentStyleOverride, RegisteredComponentPack,
    COMPONENT_PACK_SCHEMA_VERSION,
};
use autov_contracts::component_template::{
    ComponentAnimationTemplate, ComponentDatasetBarChartTemplate, ComponentDatasetTemplate,
    ComponentIsoStackTemplate, ComponentKeyframe, ComponentLayerContent, ComponentLayerTemplate,
    ComponentRectTemplate, ComponentTemplate, ComponentTextTemplate, TemplateNumber, TemplateText,
};
use autov_contracts::composition::{
    AnimationProperty, Canvas, Color, Composition, DurationSpec, LayerContent, LockedProperty,
    ManualLock, PlacementMode, Scene, Track, TrackItemSource, TrackKind,
};
use autov_contracts::content::{
    ArtifactRef, Asset, AssetKind, AssetRef, ContentHash, DatasetColumnSpec, DatasetReport,
    DatasetSnapshot, DatasetValueKind, Representation, RepresentationKind, RightsRecord,
    DATASET_SNAPSHOT_SCHEMA_VERSION,
};
use autov_contracts::context_builder::{
    BuildContextBundleRequest, ContextAuthority, ContextCandidate, ContextSourceRef,
};
use autov_contracts::delivery::{
    AcceptanceReport, DeliveryStatus, PolicyStatus, ReviewStatus, TechnicalStatus,
};
use autov_contracts::delivery_profile::{
    CreateDeliveryRevisionRequest, DeliveryProfile, DeliveryRevisionStatus,
    DeliveryVariantOverride, SubtitlePolicy,
};
use autov_contracts::editability::{
    ComponentEditOperation, ComponentEditability, EditabilityLevel,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{
    AcceptanceId, AssetId, ComponentInstanceId, JobId, PackId, PlanId, ProjectId, RevisionId,
    SceneId, TrackId, TrackItemId, WorkspaceId,
};
use autov_contracts::illustration::{IllustrationKind, FEATURE_2_5D};
use autov_contracts::media_decode::MediaDecodeRequest;
use autov_contracts::media_ops::{MediaOpRequest, MediaOpResult};
use autov_contracts::media_subtitle::{MediaSubtitleCue, MediaSubtitleRequest};
use autov_contracts::pack_lifecycle::{
    CapabilityPackLifecycleState, CapabilityPackSupplyChain, HostSkillInstallRecord,
};
use autov_contracts::plan::NodeParameters;
use autov_contracts::ports::{
    BlobStore, CancelToken, MediaComposeProvider, MediaProbeProvider, Providers, Scene2DRenderer,
    UnitOfWork,
};
use autov_contracts::project::{
    AdoptPreparedArtifactsRequest, ApplyCommandsRequest, CommandResult, CompositionCommand,
    CreateProjectRequest, VideoGoalSpec,
};
use autov_contracts::publish_kit::{
    PublishItemRole, PublishItemState, PublishMetadata, PublishProvenance,
    PUBLISH_KIT_SCHEMA_VERSION,
};
use autov_contracts::quality_checks::{EvaluateQualityChecksRequest, Q1LimitedCheckInput};
use autov_contracts::settings::WorkspaceSettings;
use autov_contracts::time::{Fps, RationalTime, TimeInterval};
use autov_core::publish_kit::{
    verify_publish_kit_directory, write_publish_kit, write_publish_metadata_update,
    PublishKitWriteRequest,
};
use autov_infra::{FileBlobStore, SqliteUnitOfWork};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path =
            std::env::temp_dir().join(format!("autov-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(path.join(".autov"))?;
        Ok(Self { path })
    }

    fn database(&self) -> PathBuf {
        self.path.join(".autov").join("autov.db")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn golden_b_cut_aligned_srt(
    srt: &str,
    interval: &TimeInterval,
) -> Result<String, Box<dyn std::error::Error>> {
    fn parse_time_ms(value: &str) -> Result<i64, Box<dyn std::error::Error>> {
        let (clock, millis) = value
            .trim()
            .split_once(',')
            .ok_or("srt time lacks milliseconds")?;
        let parts = clock.split(':').collect::<Vec<_>>();
        if parts.len() != 3 {
            return Err("srt clock must be HH:MM:SS".into());
        }
        let hours: i64 = parts[0].parse()?;
        let minutes: i64 = parts[1].parse()?;
        let seconds: i64 = parts[2].parse()?;
        let millis: i64 = millis.parse()?;
        Ok(((hours * 60 + minutes) * 60 + seconds) * 1_000 + millis)
    }
    fn render_time_ms(ms: i64) -> String {
        format!(
            "{:02}:{:02}:{:02},{:03}",
            ms / 3_600_000,
            (ms / 60_000) % 60,
            (ms / 1_000) % 60,
            ms % 1_000
        )
    }
    let base_ms = (interval.start.seconds_f64() * 1_000.0).round() as i64;
    let limit_ms = (interval.end.seconds_f64() * 1_000.0).round() as i64;
    let normalized = srt.replace("\r\n", "\n").replace('\r', "\n");
    let mut output = String::new();
    let mut sequence = 0;
    for block in normalized.split("\n\n") {
        let block = block.trim();
        if block.is_empty() {
            continue;
        }
        let mut lines = block.lines();
        let _index = lines.next().ok_or("srt block lacks index")?;
        let timing = lines.next().ok_or("srt block lacks timing")?;
        let (start, end) = timing.split_once(" --> ").ok_or("srt timing lacks arrow")?;
        let start_ms = parse_time_ms(start)?;
        let end_ms = parse_time_ms(end)?;
        let overlap_start = start_ms.max(base_ms);
        let overlap_end = end_ms.min(limit_ms);
        if overlap_start >= overlap_end {
            continue;
        }
        sequence += 1;
        output.push_str(&format!(
            "{sequence}\n{} --> {}\n{}\n\n",
            render_time_ms(overlap_start - base_ms),
            render_time_ms(overlap_end - base_ms),
            lines.collect::<Vec<_>>().join("\n")
        ));
    }
    Ok(output)
}

fn golden_b_srt_cues(srt: &str) -> Result<Vec<MediaSubtitleCue>, Box<dyn std::error::Error>> {
    fn parse_time_ms(value: &str) -> Result<u64, Box<dyn std::error::Error>> {
        let (clock, millis) = value
            .trim()
            .split_once(',')
            .ok_or("srt time lacks milliseconds")?;
        let parts = clock.split(':').collect::<Vec<_>>();
        if parts.len() != 3 {
            return Err("srt clock must be HH:MM:SS".into());
        }
        let hours: u64 = parts[0].parse()?;
        let minutes: u64 = parts[1].parse()?;
        let seconds: u64 = parts[2].parse()?;
        let millis: u64 = millis.parse()?;
        Ok(((hours * 60 + minutes) * 60 + seconds) * 1_000 + millis)
    }
    let normalized = srt.replace("\r\n", "\n").replace('\r', "\n");
    let mut cues = Vec::new();
    for block in normalized.split("\n\n") {
        let block = block.trim();
        if block.is_empty() {
            continue;
        }
        let mut lines = block.lines();
        let _index = lines.next().ok_or("srt block lacks index")?;
        let timing = lines.next().ok_or("srt block lacks timing")?;
        let (start, end) = timing.split_once(" --> ").ok_or("srt timing lacks arrow")?;
        cues.push(MediaSubtitleCue {
            start_ms: parse_time_ms(start)?,
            end_ms: parse_time_ms(end)?,
            text: lines.collect::<Vec<_>>().join("\n"),
        });
    }
    Ok(cues)
}

struct UnusedRenderer;
impl Scene2DRenderer for UnusedRenderer {
    fn render_frames(
        &self,
        _spec: &RenderSpec,
        _output_dir: &Path,
        _cancel: &CancelToken,
    ) -> CoreResult<RenderedFrames> {
        Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "component pack test does not execute render nodes",
        ))
    }
}

struct UnusedProbe;
impl MediaProbeProvider for UnusedProbe {
    fn probe(
        &self,
        _request: &MediaProbeRequest,
        _cancel: &CancelToken,
    ) -> CoreResult<MediaProbeResult> {
        Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "component pack test does not execute probe nodes",
        ))
    }
}

struct UnusedComposer;
impl MediaComposeProvider for UnusedComposer {
    fn compose_frames(
        &self,
        _request: &MediaComposeRequest,
        _cancel: &CancelToken,
    ) -> CoreResult<MediaComposeResult> {
        Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "component pack test does not execute compose nodes",
        ))
    }
}

fn providers() -> Arc<Providers> {
    Arc::new(Providers {
        renderer: Arc::new(UnusedRenderer),
        media_probe: Arc::new(UnusedProbe),
        media_compose: Arc::new(UnusedComposer),
        media_ops: None,
        source_fetch: None,
        local_import: None,
    })
}

fn manifest() -> ComponentPackManifest {
    ComponentPackManifest {
        schema_version: COMPONENT_PACK_SCHEMA_VERSION,
        pack_id: PackId::new("pack-card").expect("pack id"),
        version: "1.0.0".to_owned(),
        license: ComponentPackLicense {
            identifier: "Apache-2.0".to_owned(),
            notice: Some("Component pack test".to_owned()),
        },
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![ComponentDefinition {
            component_id: "card".to_owned(),
            stable_subobjects: vec![
                "background".to_owned(),
                "title".to_owned(),
                "subtitle".to_owned(),
            ],
            semantics: Vec::new(),
            slots: vec![
                ComponentSlotDefinition {
                    name: "title".to_owned(),
                    kind: ComponentSlotKind::Text,
                    required: true,
                    max_text_bytes: Some(32),
                    minimum: None,
                    maximum: None,
                    unit: None,
                    default: Some(ComponentSlotValue::Text {
                        text: "Untitled".to_owned(),
                    }),
                },
                ComponentSlotDefinition {
                    name: "headline".to_owned(),
                    kind: ComponentSlotKind::Text,
                    required: true,
                    max_text_bytes: Some(64),
                    minimum: None,
                    maximum: None,
                    unit: None,
                    default: None,
                },
                ComponentSlotDefinition {
                    name: "count".to_owned(),
                    kind: ComponentSlotKind::Number,
                    required: false,
                    max_text_bytes: None,
                    minimum: Some(0.0),
                    maximum: Some(10.0),
                    unit: Some("items".to_owned()),
                    default: None,
                },
                ComponentSlotDefinition {
                    name: "dataset".to_owned(),
                    kind: ComponentSlotKind::Asset,
                    required: false,
                    max_text_bytes: None,
                    minimum: None,
                    maximum: None,
                    unit: None,
                    default: None,
                },
            ],
            template: ComponentTemplate {
                layers: vec![
                    ComponentLayerTemplate {
                        subobject_id: "background".to_owned(),
                        parent: None,
                        transform: Default::default(),
                        opacity: TemplateNumber::Literal { value: 1.0 },
                        content: ComponentLayerContent::Rect(ComponentRectTemplate {
                            width: TemplateNumber::Literal { value: 320.0 },
                            height: TemplateNumber::Literal { value: 180.0 },
                            color: Color::opaque(12, 20, 32),
                            corner_radius: 8.0,
                        }),
                    },
                    ComponentLayerTemplate {
                        subobject_id: "title".to_owned(),
                        parent: None,
                        transform: Default::default(),
                        opacity: TemplateNumber::Literal { value: 1.0 },
                        content: ComponentLayerContent::Text(ComponentTextTemplate {
                            text: TemplateText::Slot {
                                name: "title".to_owned(),
                            },
                            font_family: "Noto Sans SC".to_owned(),
                            font_fallbacks: Vec::new(),
                            font_size: TemplateNumber::Literal { value: 28.0 },
                            color: Color::opaque(255, 255, 255),
                            max_width: Some(280.0),
                            line_height: None,
                        }),
                    },
                    ComponentLayerTemplate {
                        subobject_id: "subtitle".to_owned(),
                        parent: None,
                        transform: Default::default(),
                        opacity: TemplateNumber::Literal { value: 1.0 },
                        content: ComponentLayerContent::Text(ComponentTextTemplate {
                            text: TemplateText::Slot {
                                name: "headline".to_owned(),
                            },
                            font_family: "Noto Sans SC".to_owned(),
                            font_fallbacks: Vec::new(),
                            font_size: TemplateNumber::Literal { value: 18.0 },
                            color: Color::opaque(190, 200, 220),
                            max_width: Some(280.0),
                            line_height: None,
                        }),
                    },
                ],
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
                    ComponentEditOperation::OverrideWidth,
                    ComponentEditOperation::OverrideHeight,
                    ComponentEditOperation::OverrideCornerRadius,
                ]),
            }),
        }],
    }
}

fn valid_values() -> BTreeMap<String, ComponentSlotValue> {
    BTreeMap::from([
        (
            "headline".to_owned(),
            ComponentSlotValue::Text {
                text: "GPU facts".to_owned(),
            },
        ),
        (
            "count".to_owned(),
            ComponentSlotValue::Number { value: 5.0 },
        ),
    ])
}

fn service(workspace: &TestDir) -> HostService {
    HostService::new(
        workspace.path.clone(),
        WorkspaceId::default_workspace().expect("workspace"),
        1,
        providers(),
    )
    .with_trusted_approver(Some(std::env::current_exe().expect("current executable")))
}

fn write_manifest(workspace: &TestDir, name: &str, manifest: &ComponentPackManifest) -> PathBuf {
    let path = workspace.path.join(name);
    let bytes = serde_json::to_vec(manifest).expect("serialize manifest");
    std::fs::write(&path, bytes).expect("write manifest");
    path
}

fn register_pack(
    service: &HostService,
    manifest_path: &Path,
    review_ref: &str,
    client: &Path,
) -> Result<RegisteredComponentPack, CoreError> {
    let response = service.handle_for_client(
        HostRequest::RegisterComponentPack(RegisterComponentPackRequest {
            source_path: manifest_path.to_string_lossy().into_owned(),
            review_ref: review_ref.to_owned(),
        }),
        Some(client),
    );
    match response {
        HostResponse::ComponentPack(Some(pack)) => Ok(pack),
        HostResponse::Error(error) => Err(error),
        other => panic!("unexpected component pack registration response: {other:?}"),
    }
}

#[test]
fn host_rejects_component_pack_with_script_field_without_persisting(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("component-pack-script-rejected")?;
    let service = service(&workspace);
    let manifest = manifest();
    let pack_id = manifest.pack_id.clone();
    let version = manifest.version.clone();
    let mut payload = serde_json::to_value(&manifest)?;
    payload.as_object_mut().expect("manifest object").insert(
        "script".to_owned(),
        serde_json::json!("process.mainModule.require('child_process').execSync('whoami')"),
    );
    let path = workspace.path.join("component-pack-script.json");
    std::fs::write(&path, serde_json::to_vec(&payload)?)?;
    let response = service.handle_for_client(
        HostRequest::RegisterComponentPack(RegisterComponentPackRequest {
            source_path: path.to_string_lossy().into_owned(),
            review_ref: "review:pack-script@1.0.0".to_owned(),
        }),
        Some(Path::new(&std::env::current_exe()?)),
    );
    match response {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::ValidationFailed),
        other => {
            return Err(format!("script-bearing component pack must be rejected: {other:?}").into())
        }
    }
    match service.handle(HostRequest::GetComponentPack {
        pack_id: pack_id.clone(),
        version: version.clone(),
    }) {
        HostResponse::ComponentPack(None) => {}
        other => return Err(format!("rejected component pack must not persist: {other:?}").into()),
    }
    match service.handle(HostRequest::ListComponentPacks) {
        HostResponse::ComponentPacks(packs) => assert!(packs.is_empty()),
        other => return Err(format!("list component packs failed: {other:?}").into()),
    }
    Ok(())
}

#[test]
fn component_pack_lifecycle_persists_and_disabled_pack_reports_render_gap(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("component-pack-lifecycle")?;
    let service = service(&workspace);
    let manifest = manifest();
    let pack_id = manifest.pack_id.clone();
    let version = manifest.version.clone();
    let manifest_path = write_manifest(&workspace, "component-pack-lifecycle.json", &manifest);
    let registered = register_pack(
        &service,
        &manifest_path,
        "review:pack-lifecycle@1.0.0",
        Path::new(&std::env::current_exe()?),
    )?;
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let disabled = autov_core::component_packs::transition_component_pack_lifecycle(
        &mut uow,
        &pack_id,
        &version,
        CapabilityPackLifecycleState::Disabled,
        registered.registered_at_ms + 10,
    )?;
    assert_eq!(
        disabled.lifecycle_state,
        CapabilityPackLifecycleState::Disabled
    );
    drop(uow);

    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let stored = autov_core::component_packs::get_component_pack(&mut uow, &pack_id, &version)?
        .expect("registered record remains for history");
    assert_eq!(
        stored.lifecycle_state,
        CapabilityPackLifecycleState::Disabled
    );
    let error = autov_core::component_packs::manifests_for_pins(
        &mut uow,
        &[(pack_id.clone(), version.clone())],
    )
    .expect_err("disabled pack must report a render gap");
    assert_eq!(error.code, ErrorCode::MissingInput);
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_pack_not_enabled")
    );
    autov_core::component_packs::transition_component_pack_lifecycle(
        &mut uow,
        &pack_id,
        &version,
        CapabilityPackLifecycleState::Enabled,
        registered.registered_at_ms + 20,
    )?;
    let manifests = autov_core::component_packs::manifests_for_pins(
        &mut uow,
        &[(pack_id.clone(), version.clone())],
    )?;
    assert_eq!(manifests.len(), 1);
    autov_core::component_packs::transition_component_pack_lifecycle(
        &mut uow,
        &pack_id,
        &version,
        CapabilityPackLifecycleState::Uninstalled,
        registered.registered_at_ms + 30,
    )?;
    let error = autov_core::component_packs::transition_component_pack_lifecycle(
        &mut uow,
        &pack_id,
        &version,
        CapabilityPackLifecycleState::Enabled,
        registered.registered_at_ms + 40,
    )
    .expect_err("uninstalled pack remains terminal");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    let stored = autov_core::component_packs::get_component_pack(&mut uow, &pack_id, &version)?
        .expect("uninstalled record retained");
    assert_eq!(
        stored.lifecycle_state,
        CapabilityPackLifecycleState::Uninstalled
    );
    Ok(())
}

#[test]
fn agent_tool_gateway_cannot_override_manual_scene_duration_lock(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("gateway-manual-lock")?;
    let service = service(&workspace);
    let (project_id, initial_revision) = create_project(&service)?;
    let scene_id = SceneId::new("gateway-locked-scene")?;
    let applied = apply_commands(
        &service,
        &project_id,
        &initial_revision,
        "gateway-lock-add-scene",
        vec![
            CompositionCommand::AddScene {
                scene_id: scene_id.clone(),
                duration: RationalTime::new(1, 1, 1)?,
            },
            CompositionCommand::SetPrimaryPlacement {
                placement: PlacementMode::Sequential {
                    ordered_refs: vec![scene_id.clone()],
                    constraints: Vec::new(),
                },
            },
        ],
    )?;
    let lock = autov_contracts::composition::ManualLock {
        scene_id: scene_id.clone(),
        layer_id: None,
        component_instance_id: None,
        slot_name: None,
        subobject_id: None,
        override_property: None,
        property: autov_contracts::composition::LockedProperty::Duration,
    };
    let locked = apply_commands(
        &service,
        &project_id,
        &applied.revision_id,
        "gateway-lock-duration",
        vec![CompositionCommand::AddManualLock { lock }],
    )?;
    let run = autov_contracts::agent_run::AgentRunRecord::new(
        "run-gateway-lock".to_owned(),
        project_id.clone(),
        locked.revision_id.clone(),
        autov_contracts::agent_run::AgentRunMode::Assisted,
        autov_contracts::agent_run::AgentRunLimits {
            max_steps: 5,
            max_elapsed_ms: 10_000,
            max_cost_units: 100,
            max_consecutive_failures: 3,
        },
        Vec::new(),
        1_000,
    )?;
    match service.handle(HostRequest::CreateAgentRun(Box::new(run.clone()))) {
        HostResponse::AgentRun(Some(saved)) => assert_eq!(saved, run),
        other => panic!("create AgentRun for lock gateway failed: {other:?}"),
    }
    let blocked_request = autov_contracts::project::ApplyCommandsRequest {
        project_id: project_id.clone(),
        base_revision_id: locked.revision_id.clone(),
        idempotency_key: "gateway-blocked-duration".to_owned(),
        commands: vec![CompositionCommand::SetSceneDuration {
            scene_id: scene_id.clone(),
            duration: RationalTime::new(2, 1, 1)?,
        }],
        actor: "agent".to_owned(),
    };
    let call = autov_contracts::mcp::McpToolCall {
        name: "apply_commands".to_owned(),
        arguments: serde_json::to_value(&blocked_request)?,
    };
    match service.handle(HostRequest::InvokeAgentTool {
        run_id: "run-gateway-lock".to_owned(),
        call,
    }) {
        HostResponse::Error(error) => {
            assert_eq!(error.code, ErrorCode::ValidationFailed);
            assert!(
                error.message.contains("manually locked"),
                "expected manual lock rejection, got {error:?}"
            );
        }
        other => panic!("manual lock must reject the agent tool call: {other:?}"),
    }
    assert_eq!(project_head(&service, &project_id), locked.revision_id);
    match service.handle(HostRequest::GetAgentRun {
        run_id: "run-gateway-lock".to_owned(),
    }) {
        HostResponse::AgentRun(Some(loaded)) => {
            assert_eq!(loaded.usage.steps, 1);
            assert_eq!(loaded.usage.consecutive_failures, 1);
            assert_eq!(loaded.tool_calls.len(), 1);
            assert_eq!(loaded.tool_calls[0].tool_name, "apply_commands");
            assert!(!loaded.tool_calls[0].succeeded);
            assert_eq!(
                loaded.tool_calls[0].error_code.as_deref(),
                Some("validation_failed")
            );
        }
        other => panic!("get AgentRun after locked tool call failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn compare_component_semantic_versions_reports_mapping_changes(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("semantic-version-diff")?;
    let service = service(&workspace);
    let entry = |key, targets: &[&str]| autov_contracts::semantic_source::ComponentSemanticEntry {
        key,
        targets: targets.iter().map(|target| (*target).to_owned()).collect(),
        locked: false,
    };
    let make_pack =
        |version: &str,
         semantics: Vec<autov_contracts::semantic_source::ComponentSemanticEntry>| {
            let mut pack = manifest();
            pack.version = version.to_owned();
            pack.components[0].semantics = semantics;
            pack
        };
    let pack_v1 = make_pack(
        "1.0.0",
        vec![
            entry(
                autov_contracts::semantic::SemanticTargetKey::Slot {
                    name: "title".to_owned(),
                },
                &["title"],
            ),
            entry(
                autov_contracts::semantic::SemanticTargetKey::Slot {
                    name: "body".to_owned(),
                },
                &["subtitle"],
            ),
            entry(
                autov_contracts::semantic::SemanticTargetKey::Role {
                    name: "card-parts".to_owned(),
                },
                &["title"],
            ),
        ],
    );
    let pack_v11 = make_pack(
        "1.1.0",
        vec![
            entry(
                autov_contracts::semantic::SemanticTargetKey::Slot {
                    name: "title".to_owned(),
                },
                &["subtitle"],
            ),
            entry(
                autov_contracts::semantic::SemanticTargetKey::Slot {
                    name: "body".to_owned(),
                },
                &["subtitle"],
            ),
            entry(
                autov_contracts::semantic::SemanticTargetKey::Group {
                    name: "header".to_owned(),
                },
                &["title"],
            ),
        ],
    );
    let v1_path = write_manifest(&workspace, "semantic-diff-v1.json", &pack_v1);
    let registered_v1 = register_pack(
        &service,
        &v1_path,
        "review:semantic-diff@1.0.0",
        &std::env::current_exe()?,
    )?;
    let v11_path = write_manifest(&workspace, "semantic-diff-v11.json", &pack_v11);
    let registered_v11 = register_pack(
        &service,
        &v11_path,
        "review:semantic-diff@1.1.0",
        &std::env::current_exe()?,
    )?;
    match service.handle(HostRequest::CompareComponentSemanticVersions(
        autov_contracts::semantic::CompareComponentSemanticVersionsRequest {
            pack_id: registered_v1.manifest.pack_id.clone(),
            from_version: "1.0.0".to_owned(),
            to_version: "1.1.0".to_owned(),
        },
    )) {
        HostResponse::ComponentSemanticVersionDiff(diff) => {
            assert_eq!(diff.from_hash, registered_v1.content_hash);
            assert_eq!(diff.to_hash, registered_v11.content_hash);
            assert_eq!(diff.unchanged_count, 1);
            assert_eq!(
                diff.changes,
                vec![
                    autov_contracts::semantic::ComponentSemanticMappingChange::Changed {
                        component_id: "card".to_owned(),
                        key: autov_contracts::semantic::SemanticTargetKey::Slot {
                            name: "title".to_owned(),
                        },
                        from_targets: vec!["title".to_owned()],
                        to_targets: vec!["subtitle".to_owned()],
                    },
                    autov_contracts::semantic::ComponentSemanticMappingChange::Added {
                        component_id: "card".to_owned(),
                        key: autov_contracts::semantic::SemanticTargetKey::Group {
                            name: "header".to_owned(),
                        },
                        to_targets: vec!["title".to_owned()],
                    },
                    autov_contracts::semantic::ComponentSemanticMappingChange::Removed {
                        component_id: "card".to_owned(),
                        key: autov_contracts::semantic::SemanticTargetKey::Role {
                            name: "card-parts".to_owned(),
                        },
                        from_targets: vec!["title".to_owned()],
                    },
                ]
            );
        }
        other => panic!("component semantic version comparison failed: {other:?}"),
    }
    match service.handle(HostRequest::CompareComponentSemanticVersions(
        autov_contracts::semantic::CompareComponentSemanticVersionsRequest {
            pack_id: registered_v1.manifest.pack_id,
            from_version: "9.0.0".to_owned(),
            to_version: "1.1.0".to_owned(),
        },
    )) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::NotFound),
        other => panic!("unknown semantic pack version must be rejected: {other:?}"),
    }
    Ok(())
}

#[test]
fn resolve_component_semantic_target_uses_trusted_pack_declarations(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("semantic-trusted-pack")?;
    let service = service(&workspace);
    let mut pack_manifest = manifest();
    pack_manifest.components[0].semantics =
        vec![autov_contracts::semantic_source::ComponentSemanticEntry {
            key: autov_contracts::semantic::SemanticTargetKey::Slot {
                name: "title".to_owned(),
            },
            targets: vec!["title".to_owned()],
            locked: false,
        }];
    let pack_path = write_manifest(&workspace, "semantic-trusted-pack.json", &pack_manifest);
    let registered_pack = register_pack(
        &service,
        &pack_path,
        "review:pack-semantic@1",
        &std::env::current_exe()?,
    )?;
    let (project_id, initial_revision) = create_project(&service)?;
    let scene_id = SceneId::new("semantic-packed-scene")?;
    let instance_id = ComponentInstanceId::new("semantic-packed-instance")?;
    let instance = build_component_instance(
        &pack_manifest,
        scene_id.clone(),
        instance_id.clone(),
        "card",
        valid_values(),
        None,
    )?;
    let applied = apply_commands(
        &service,
        &project_id,
        &initial_revision,
        "semantic-packed-add",
        vec![
            CompositionCommand::AddScene {
                scene_id: scene_id.clone(),
                duration: RationalTime::new(1, 1, 1)?,
            },
            CompositionCommand::InstantiateComponent { instance },
        ],
    )?;
    let query = autov_contracts::semantic::SemanticTargetQuery {
        revision_id: applied.revision_id.clone(),
        scope: autov_contracts::semantic::SemanticTargetScope::Component {
            instance_id: instance_id.clone(),
        },
        key: autov_contracts::semantic::SemanticTargetKey::Slot {
            name: "title".to_owned(),
        },
        contract_version: autov_contracts::semantic::SemanticContractVersion::ComponentPack {
            pack_id: registered_pack.manifest.pack_id.clone(),
            version: registered_pack.manifest.version.clone(),
            hash: registered_pack.content_hash.clone(),
        },
        selection: autov_contracts::semantic::SemanticTargetSelection::Single,
    };
    match service.handle(HostRequest::ResolveComponentSemanticTarget(
        autov_contracts::semantic::ResolveComponentSemanticTargetRequest {
            query: query.clone(),
        },
    )) {
        HostResponse::SemanticTarget(
            autov_contracts::semantic::SemanticTargetResolution::Unique(matched),
        ) => assert_eq!(
            matched.target,
            autov_contracts::semantic::StableTargetRef::ComponentSubobject {
                instance_id: instance_id.clone(),
                subobject_id: "title".to_owned(),
            }
        ),
        other => panic!("trusted component semantic target failed: {other:?}"),
    }
    let mut wrong_version = query.clone();
    match &mut wrong_version.contract_version {
        autov_contracts::semantic::SemanticContractVersion::ComponentPack { version, .. } => {
            *version = "2.0.0".to_owned();
        }
        other => panic!("unexpected query contract version: {other:?}"),
    }
    match service.handle(HostRequest::ResolveComponentSemanticTarget(
        autov_contracts::semantic::ResolveComponentSemanticTargetRequest {
            query: wrong_version,
        },
    )) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::NotFound),
        other => panic!("changed pack version must not resolve: {other:?}"),
    }
    let scene_query = autov_contracts::semantic::SemanticTargetQuery {
        revision_id: applied.revision_id,
        scope: autov_contracts::semantic::SemanticTargetScope::Scene {
            scene_id: scene_id.clone(),
        },
        key: autov_contracts::semantic::SemanticTargetKey::Slot {
            name: "title".to_owned(),
        },
        contract_version: autov_contracts::semantic::SemanticContractVersion::Revision,
        selection: autov_contracts::semantic::SemanticTargetSelection::Single,
    };
    match service.handle(HostRequest::ResolveComponentSemanticTarget(
        autov_contracts::semantic::ResolveComponentSemanticTargetRequest { query: scene_query },
    )) {
        HostResponse::Error(error) => {
            assert_eq!(error.code, ErrorCode::ValidationFailed);
            assert_eq!(error.stage.as_deref(), Some("semantic.target"));
        }
        other => panic!("trusted component semantic target requires component scope: {other:?}"),
    }
    Ok(())
}

#[test]
fn get_experience_statistics_host_api_derives_real_evidence(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("experience-statistics-host")?;
    let service = service(&workspace);
    let (project_id, initial_revision) = create_project(&service)?;
    let scene_id = SceneId::new("experience-host-scene")?;
    let applied = apply_commands(
        &service,
        &project_id,
        &initial_revision,
        "experience-host-add-scene",
        vec![
            CompositionCommand::AddScene {
                scene_id: scene_id.clone(),
                duration: RationalTime::new(1, 1, 1)?,
            },
            CompositionCommand::SetPrimaryPlacement {
                placement: PlacementMode::Sequential {
                    ordered_refs: vec![scene_id.clone()],
                    constraints: Vec::new(),
                },
            },
        ],
    )?;
    let plan = match service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id: project_id.clone(),
            revision_id: Some(applied.revision_id),
            fps: Fps::new(30, 1)?,
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "unused.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,
        },
    )) {
        HostResponse::Plan(plan) => plan,
        other => panic!("production plan for experience statistics failed: {other:?}"),
    };
    let job_id = JobId::new("experience-stats-host-job")?;
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        uow.transaction(&mut |repositories| {
            repositories.jobs().insert_job(&autov_contracts::job::Job {
                job_id: job_id.clone(),
                plan_id: plan.plan_id.clone(),
                plan_hash: plan.canonical_plan_hash.clone(),
                kind: autov_contracts::job::JobKind::Production,
                state: autov_contracts::job::JobState::Succeeded,
                progress: autov_contracts::job::JobProgress::default(),
                cancel_requested: false,
                aggregate_version: 1,
                created_at_ms: 1_000,
                updated_at_ms: 1_100,
                terminal_reason: Some("ok".to_owned()),
            })?;
            repositories.execution_records().insert_execution_record(
                &autov_contracts::job::ExecutionRecord {
                    job_id: job_id.clone(),
                    plan_hash: plan.canonical_plan_hash.clone(),
                    node_id: autov_contracts::ids::NodeId::new("experience-host-node")?,
                    attempt_no: 1,
                    lease_epoch: 1,
                    actual_provider: "provider-host-experience".to_owned(),
                    actual_route: "local".to_owned(),
                    actual_cache_hit: true,
                    input_output_hashes: vec![ContentHash::from_bytes(b"experience-host-hash")],
                    actual_duration_ms: Some(100),
                    resource_use: None,
                    billed_or_unknown_cost: 0,
                    cost_unknown: false,
                    diagnostic_refs: Vec::new(),
                    observed_dependencies: Vec::new(),
                    cache_undeclared: false,
                },
                1_050,
            )?;
            repositories.content().insert_knowledge_entry(
                &autov_contracts::content::KnowledgeEntry {
                    knowledge_id: autov_contracts::ids::KnowledgeEntryId::new(
                        "experience-host-playbook",
                    )?,
                    kind: autov_contracts::content::KnowledgeKind::ToolPlaybook,
                    scope: autov_contracts::content::KnowledgeScope::Workspace,
                    project_id: None,
                    source_ref: "experience-handbook".to_owned(),
                    source_hash: ContentHash::from_bytes(b"experience-host-playbook-source"),
                    locator: "section-1".to_owned(),
                    version: 1,
                    status: autov_contracts::content::KnowledgeStatus::Reviewed,
                    trust_tier: autov_contracts::content::KnowledgeTrustTier::T2,
                    applicability: autov_contracts::content::KnowledgeApplicability::default(),
                    rights_ref: "internal-reviewed".to_owned(),
                    review_ref: Some("review-1".to_owned()),
                    title: "Host experience playbook".to_owned(),
                    body: "Reviewed host playbook body".to_owned(),
                    tags: Vec::new(),
                    keywords: Vec::new(),
                    created_at_ms: 1_000,
                    updated_at_ms: 1_000,
                },
            )
        })?;
    }
    match service.handle(HostRequest::GetExperienceStatistics(
        autov_contracts::experience::ExperienceStatisticsRequest {
            project_id: project_id.clone(),
        },
    )) {
        HostResponse::ExperienceStatistics(statistics) => {
            assert_eq!(statistics.project_id, project_id);
            assert_eq!(statistics.total_jobs, 1);
            assert_eq!(statistics.succeeded_jobs, 1);
            assert_eq!(statistics.execution_records, 1);
            assert_eq!(statistics.providers.len(), 1);
            assert_eq!(
                statistics.providers[0].provider_id,
                "provider-host-experience"
            );
            assert_eq!(statistics.providers[0].cache_hits, 1);
            assert_eq!(statistics.acceptance_reports, 0);
            assert_eq!(statistics.reviewed_experience.len(), 1);
            assert_eq!(
                statistics.reviewed_experience[0].knowledge_id.as_str(),
                "experience-host-playbook"
            );
            assert_eq!(
                statistics.reviewed_experience[0].kind,
                autov_contracts::content::KnowledgeKind::ToolPlaybook
            );
            assert_eq!(
                statistics.reviewed_experience[0].trust_tier,
                autov_contracts::content::KnowledgeTrustTier::T2
            );
        }
        other => panic!("get experience statistics Host API failed: {other:?}"),
    }
    match service.handle(HostRequest::GetExperienceStatistics(
        autov_contracts::experience::ExperienceStatisticsRequest {
            project_id: ProjectId::new("experience-stats-host-missing")?,
        },
    )) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::NotFound),
        other => panic!("missing project experience statistics must be NotFound: {other:?}"),
    }
    Ok(())
}

#[test]
fn agent_tool_invocation_host_gateway_dispatches_and_records_step(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("agent-tool-invoke-host")?;
    let service = service(&workspace);
    let (project_id, initial_revision) = create_project(&service)?;
    let run = autov_contracts::agent_run::AgentRunRecord::new(
        "run-tool-invoke".to_owned(),
        project_id,
        initial_revision.clone(),
        autov_contracts::agent_run::AgentRunMode::Assisted,
        autov_contracts::agent_run::AgentRunLimits {
            max_steps: 5,
            max_elapsed_ms: 10_000,
            max_cost_units: 100,
            max_consecutive_failures: 3,
        },
        Vec::new(),
        1_000,
    )?;
    match service.handle(HostRequest::CreateAgentRun(Box::new(run.clone()))) {
        HostResponse::AgentRun(Some(saved)) => assert_eq!(saved, run),
        other => panic!("create AgentRun for tool invocation failed: {other:?}"),
    }
    let call = autov_contracts::mcp::McpToolCall {
        name: "get_revision".to_owned(),
        arguments: serde_json::json!({ "revision_id": initial_revision.as_str() }),
    };
    match service.handle(HostRequest::InvokeAgentTool {
        run_id: "run-tool-invoke".to_owned(),
        call,
    }) {
        HostResponse::AgentToolCall(outcome) => {
            assert!(matches!(*outcome.response, HostResponse::Revision(Some(_))));
            assert_eq!(outcome.run.usage.steps, 1);
            assert_eq!(
                outcome.run.status,
                autov_contracts::agent_run::AgentRunStatus::Running
            );
            assert_eq!(outcome.run.tool_calls.len(), 1);
            assert_eq!(outcome.run.tool_calls[0].tool_name, "get_revision");
            assert!(outcome.run.tool_calls[0].succeeded);
            assert_eq!(outcome.run.tool_calls[0].error_code, None);
            assert_eq!(outcome.run.tool_calls[0].proposal_id, None);
            assert_eq!(outcome.run.tool_calls[0].revision_id, None);
        }
        other => panic!("invoke agent tool Host API failed: {other:?}"),
    }
    let invalid_call = autov_contracts::mcp::McpToolCall {
        name: "execute".to_owned(),
        arguments: serde_json::json!({}),
    };
    match service.handle(HostRequest::InvokeAgentTool {
        run_id: "run-tool-invoke".to_owned(),
        call: invalid_call,
    }) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::UnsupportedOperation),
        other => panic!("execute tool must be rejected by the gateway: {other:?}"),
    }
    match service.handle(HostRequest::GetAgentRun {
        run_id: "run-tool-invoke".to_owned(),
    }) {
        HostResponse::AgentRun(Some(loaded)) => {
            assert_eq!(loaded.usage.steps, 1);
            assert_eq!(loaded.tool_calls.len(), 1);
        }
        other => panic!("get AgentRun after rejected tool failed: {other:?}"),
    }
    let failing_call = autov_contracts::mcp::McpToolCall {
        name: "cancel_job".to_owned(),
        arguments: serde_json::json!({ "job_id": "job-does-not-exist" }),
    };
    match service.handle(HostRequest::InvokeAgentTool {
        run_id: "run-tool-invoke".to_owned(),
        call: failing_call,
    }) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::NotFound),
        other => panic!("failing dispatched tool must surface its error: {other:?}"),
    }
    match service.handle(HostRequest::GetAgentRun {
        run_id: "run-tool-invoke".to_owned(),
    }) {
        HostResponse::AgentRun(Some(loaded)) => {
            assert_eq!(loaded.usage.steps, 2);
            assert_eq!(loaded.usage.consecutive_failures, 1);
            assert_eq!(loaded.tool_calls.len(), 2);
            assert_eq!(loaded.tool_calls[1].tool_name, "cancel_job");
            assert!(!loaded.tool_calls[1].succeeded);
            assert_eq!(
                loaded.tool_calls[1].error_code.as_deref(),
                Some("not_found")
            );
        }
        other => panic!("get AgentRun after failing tool failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn agent_run_host_api_persists_updates_and_lists_records() -> Result<(), Box<dyn std::error::Error>>
{
    let workspace = TestDir::new("agent-run-host")?;
    let service = service(&workspace);
    let (project_id, revision_id) = create_project(&service)?;
    let run = autov_contracts::agent_run::AgentRunRecord::new(
        "run-host-1".to_owned(),
        project_id.clone(),
        revision_id,
        autov_contracts::agent_run::AgentRunMode::Assisted,
        autov_contracts::agent_run::AgentRunLimits {
            max_steps: 5,
            max_elapsed_ms: 10_000,
            max_cost_units: 100,
            max_consecutive_failures: 3,
        },
        Vec::new(),
        1_000,
    )?;
    match service.handle(HostRequest::CreateAgentRun(Box::new(run.clone()))) {
        HostResponse::AgentRun(Some(saved)) => assert_eq!(saved, run),
        other => panic!("create AgentRun Host API failed: {other:?}"),
    }
    let mut loaded = match service.handle(HostRequest::GetAgentRun {
        run_id: "run-host-1".to_owned(),
    }) {
        HostResponse::AgentRun(Some(record)) => record,
        other => panic!("get AgentRun Host API failed: {other:?}"),
    };
    assert_eq!(loaded.usage.steps, 0);
    assert_eq!(loaded.record_step(true, 25, 2, 1_100)?, None);
    match service.handle(HostRequest::UpdateAgentRun(Box::new(loaded.clone()))) {
        HostResponse::AgentRun(Some(updated)) => {
            assert_eq!(updated.usage.steps, 1);
            assert_eq!(updated.usage.elapsed_ms, 25);
        }
        other => panic!("update AgentRun Host API failed: {other:?}"),
    }
    match service.handle(HostRequest::InterruptAgentRun {
        run_id: "run-host-1".to_owned(),
    }) {
        HostResponse::AgentRunInterrupted(outcome) => {
            assert_eq!(
                outcome.run.status,
                autov_contracts::agent_run::AgentRunStatus::Interrupted
            );
            assert!(outcome.recovery.cancel_job_ids.is_empty());
            assert!(outcome.recovery.preserved_job_ids.is_empty());
            assert!(outcome.recovery.must_reload_current_revision);
            assert!(outcome.recovery.must_reload_authorization);
            assert!(outcome.recovery.must_reload_job_state);
        }
        other => panic!("interrupt AgentRun Host API failed: {other:?}"),
    }
    match service.handle(HostRequest::GetAgentRun {
        run_id: "run-host-1".to_owned(),
    }) {
        HostResponse::AgentRun(Some(found)) => assert_eq!(
            found.status,
            autov_contracts::agent_run::AgentRunStatus::Interrupted
        ),
        other => panic!("get interrupted AgentRun Host API failed: {other:?}"),
    }
    match service.handle(HostRequest::ListProjectAgentRuns { project_id }) {
        HostResponse::AgentRuns(runs) => {
            assert_eq!(runs.len(), 1);
            assert_eq!(runs[0].run_id, "run-host-1");
        }
        other => panic!("list AgentRuns Host API failed: {other:?}"),
    }
    match service.handle(HostRequest::ResumeAgentRun {
        run_id: "run-host-1".to_owned(),
    }) {
        HostResponse::AgentRun(Some(resumed)) => assert_eq!(
            resumed.status,
            autov_contracts::agent_run::AgentRunStatus::Running
        ),
        other => panic!("resume AgentRun Host API failed: {other:?}"),
    }
    match service.handle(HostRequest::RecordAgentRunStep(
        autov_contracts::agent_run::AgentRunStepRequest {
            run_id: "run-host-1".to_owned(),
            succeeded: false,
            elapsed_delta_ms: 10,
            cost_delta_units: 1,
        },
    )) {
        HostResponse::AgentRunStep(stepped) => {
            assert_eq!(stepped.usage.steps, 2);
            assert_eq!(stepped.usage.consecutive_failures, 1);
            assert_eq!(
                stepped.status,
                autov_contracts::agent_run::AgentRunStatus::Running
            );
        }
        other => panic!("record AgentRunStep Host API failed: {other:?}"),
    }
    match service.handle(HostRequest::CancelAgentRun {
        run_id: "run-host-1".to_owned(),
    }) {
        HostResponse::AgentRun(Some(cancelled)) => {
            assert_eq!(
                cancelled.status,
                autov_contracts::agent_run::AgentRunStatus::Stopped
            );
            assert_eq!(
                cancelled.stop_reason,
                Some(autov_contracts::agent_run::AgentRunStopReason::Cancelled)
            );
        }
        other => panic!("cancel AgentRun Host API failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn build_context_bundle_host_api_filters_other_projects_and_keeps_hard_constraints(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("context-bundle-host")?;
    let service = service(&workspace);
    let project_id = ProjectId::new("context-host-project")?;
    let other_project = ProjectId::new("context-host-other")?;
    let revision_id = RevisionId::new("context-host-revision")?;
    let candidate = |id: &str, project: &ProjectId, tokens: u32, hard: bool, priority: u8| {
        let content = format!("context-{id}");
        ContextCandidate {
            item_id: id.to_owned(),
            source: ContextSourceRef {
                source_kind: ContextAuthority::Policy,
                trust_tier: None,
                source_id: format!("source-{id}"),
                version: "1.0.0".to_owned(),
                reason: "current project context".to_owned(),
                content_hash: ContentHash::from_bytes(content.as_bytes()),
                project_id: Some(project.clone()),
            },
            content,
            token_count: tokens,
            hard_constraint: hard,
            authorized: true,
            priority,
        }
    };
    let request = BuildContextBundleRequest {
        project_id: project_id.clone(),
        revision_id,
        token_budget: 40,
        query: None,
        tool_schema_candidates: Vec::new(),
        actor_id: None,
        candidates: vec![
            candidate("policy", &project_id, 20, true, 0),
            candidate("private-other", &other_project, 10, false, 100),
            candidate("high", &project_id, 20, false, 9),
            candidate("low", &project_id, 10, false, 1),
        ],
    };
    match service.handle(HostRequest::BuildContextBundle(request)) {
        HostResponse::ContextBundle(bundle) => {
            bundle.validate()?;
            assert_eq!(bundle.used_tokens, 40);
            assert_eq!(bundle.excluded_unauthorized_items, 1);
            assert_eq!(bundle.omitted_authorized_items, 1);
            assert!(bundle.truncated);
            assert!(bundle.hard_constraints_preserved);
            assert!(bundle.items.iter().any(|item| item.item_id == "policy"));
            assert!(bundle.items.iter().any(|item| item.item_id == "high"));
            assert!(!bundle
                .items
                .iter()
                .any(|item| item.item_id == "private-other"));
            assert!(!bundle.items.iter().any(|item| item.item_id == "low"));
        }
        other => panic!("build context bundle Host API failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn golden_b_author_subtitle_candidates_adopt_reframe_and_delivery_variants(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("golden-b-author-analysis")?;
    let service = service(&workspace);
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("examples")
        .join("golden-b");
    let video = std::fs::read(fixture.join("lesson.mp4"))?;
    let srt = std::fs::read_to_string(fixture.join("lesson.zh.srt"))?;
    let cover = std::fs::read(fixture.join("cover.png"))?;
    assert!(video.len() > 10_000);
    assert_eq!(&video[4..8], b"ftyp", "fixture must be a real MP4");
    assert_eq!(
        &cover[..8],
        b"\x89PNG\r\n\x1a\n",
        "fixture must be a real PNG"
    );
    let source_hash = ContentHash::from_bytes(&video);
    let source = AnalysisSourceRef {
        asset_id: AssetId::new("asset-golden-b-lesson")?,
        content_hash: source_hash.clone(),
    };
    {
        let asset = Asset {
            asset_id: source.asset_id.clone(),
            content_hash: source_hash,
            media_type: "video/mp4".to_owned(),
            byte_len: video.len() as u64,
            original_name: Some("lesson.mp4".to_owned()),
            rights: RightsRecord::default(),
            created_at_ms: 1_000,
            kind: AssetKind::SourceAsset,
        };
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        uow.transaction(&mut |repositories| repositories.content().insert_asset(&asset))?;
    }
    let analysis_version = "golden-b-author-1";
    match service.handle(HostRequest::RegisterAuthorSubtitle(
        RegisterAuthorSubtitleRequest {
            analysis_version: analysis_version.to_owned(),
            source: source.clone(),
            language: "zh".to_owned(),
            format: SubtitleFormat::Srt,
            content: srt.clone(),
        },
    )) {
        HostResponse::AnalysisArtifact(Some(record)) => {
            let AnalysisArtifact::Transcript(transcript) = &record.artifact else {
                panic!("expected transcript artifact");
            };
            assert_eq!(transcript.cues.len(), 4);
            assert_eq!(transcript.cues[0].text, "第一句：课程目标与核心问题。");
        }
        other => panic!("register author subtitle failed: {other:?}"),
    }
    let outcome = match service.handle(HostRequest::GenerateClipCandidates(
        GenerateClipCandidatesRequest {
            analysis_version: analysis_version.to_owned(),
            seeds: vec![CandidateSeed {
                kind: CandidateSeedKind::TimeWindow,
                range: AnalysisTimeRange {
                    start_ms: 1_500,
                    end_ms: 4_300,
                },
                label: Some("lesson core".to_owned()),
            }],
            candidate_prefix: "golden-b".to_owned(),
        },
    )) {
        HostResponse::ClipCandidateGeneration(outcome) => outcome,
        other => panic!("generate candidates failed: {other:?}"),
    };
    let AnalysisArtifact::ClipCandidateSet(set) = &outcome.record.artifact else {
        panic!("expected clip candidate set");
    };
    assert!(!set.candidates.is_empty());
    assert!(set
        .candidates
        .iter()
        .all(|candidate| { candidate.review_state == CandidateReviewState::Pending }));
    let candidate_id = set.candidates[0].candidate_id.clone();
    let (project_id, initial_revision) = create_project(&service)?;
    let track_id = TrackId::new("golden-b-clip-track")?;
    let added = apply_commands(
        &service,
        &project_id,
        &initial_revision,
        "golden-b-add-track",
        vec![CompositionCommand::AddTrack {
            track: Track {
                id: track_id.clone(),
                kind: TrackKind::Overlay,
                z_order: 0,
                muted: false,
                locked: false,
                items: Vec::new(),
            },
        }],
    )?;
    let adopted = match service.handle(HostRequest::AdoptClipCandidate(AdoptClipCandidateRequest {
        project_id: project_id.clone(),
        base_revision_id: added.revision_id.clone(),
        idempotency_key: "golden-b-adopt-1".to_owned(),
        analysis_version: analysis_version.to_owned(),
        candidate_id,
        track_id,
        item_id: TrackItemId::new("golden-b-clip-1")?,
        timeline_start_ms: 0,
        actor: "golden-b-e2e".to_owned(),
    })) {
        HostResponse::CommandsApplied(result) => result,
        other => panic!("adopt golden B candidate failed: {other:?}"),
    };
    assert_eq!(adopted.parent_revision_id, added.revision_id);
    let adopted_source_range = match service.handle(HostRequest::RevisionGet {
        revision_id: adopted.revision_id.clone(),
    }) {
        HostResponse::Revision(Some(revision)) => {
            let item = revision.composition.tracks[0]
                .items
                .iter()
                .find(|item| item.id.as_str() == "golden-b-clip-1")
                .expect("adopted source clip");
            item.source_range
                .clone()
                .ok_or("adopted source clip must have a source range")?
        }
        other => panic!("get adopted revision failed: {other:?}"),
    };
    match service.handle(HostRequest::BuildReframePlans(BuildReframePlansRequest {
        source: source.clone(),
        analysis_version: analysis_version.to_owned(),
        source_width: 320,
        source_height: 180,
        key_content_regions: vec![KeyContentRegion {
            kind: VisualContentKind::Person,
            rect: AnalysisNormalizedRect {
                x: 0.35,
                y: 0.1,
                width: 0.3,
                height: 0.8,
            },
            label: "presenter".to_owned(),
        }],
    })) {
        HostResponse::ReframePlans(set) => {
            set.validate()?;
            assert_eq!(set.plans.len(), 2);
            assert_ne!(set.plans[0].crop.width, set.plans[1].crop.width);
        }
        other => panic!("build golden B reframe plans failed: {other:?}"),
    }
    let profile = DeliveryProfile {
        profile_id: "golden-b-profile".to_owned(),
        version: "1.0.0".to_owned(),
        width: 1_920,
        height: 1_080,
        fps_num: 30,
        fps_den: 1,
        container: "mp4".to_owned(),
        video_codec: "h264".to_owned(),
        audio_codec: Some("aac".to_owned()),
        subtitle_policy: SubtitlePolicy::Required,
        subtitle_format: Some("srt".to_owned()),
        cover_required: true,
        cover_width: Some(320),
        cover_height: Some(180),
    };
    match service.handle(HostRequest::SaveDeliveryProfile(profile.clone())) {
        HostResponse::DeliveryProfile(Some(saved)) => assert_eq!(saved, profile),
        other => panic!("save golden B profile failed: {other:?}"),
    }
    let mut created_revisions = Vec::new();
    for (id, variant_id, aspect, width, height) in [
        (
            "golden-b-delivery-landscape",
            "landscape",
            ReframeAspect::Landscape16x9,
            None,
            None,
        ),
        (
            "golden-b-delivery-portrait",
            "portrait",
            ReframeAspect::Portrait9x16,
            Some(1_080),
            Some(1_920),
        ),
    ] {
        let revision = match service.handle(HostRequest::CreateDeliveryRevision(
            CreateDeliveryRevisionRequest {
                delivery_revision_id: id.to_owned(),
                project_id: project_id.clone(),
                revision_id: adopted.revision_id.clone(),
                profile_id: profile.profile_id.clone(),
                profile_version: profile.version.clone(),
                variant: DeliveryVariantOverride {
                    variant_id: variant_id.to_owned(),
                    aspect,
                    width,
                    height,
                    subtitle_policy: None,
                    cover_required: None,
                },
            },
        )) {
            HostResponse::DeliveryRevision(Some(revision)) => revision,
            other => panic!("create golden B delivery revision failed: {other:?}"),
        };
        assert_eq!(revision.revision_id, adopted.revision_id);
        assert_eq!(revision.status, DeliveryRevisionStatus::Pending);
        assert_eq!(revision.aspect, aspect);
        created_revisions.push(revision);
    }
    let landscape = created_revisions
        .iter()
        .find(|revision| revision.aspect == ReframeAspect::Landscape16x9)
        .expect("landscape delivery revision");
    let publish_root = workspace.path.join("golden-b-publish");
    let metadata = PublishMetadata {
        schema_version: PUBLISH_KIT_SCHEMA_VERSION,
        title: "黄金 B 课程切片".to_owned(),
        description: "作者字幕驱动的课程长视频切片".to_owned(),
        tags: vec!["course".to_owned(), "golden-b".to_owned()],
        locale: Some("zh".to_owned()),
    };
    let provenance = PublishProvenance {
        schema_version: PUBLISH_KIT_SCHEMA_VERSION,
        project_id: project_id.clone(),
        revision_id: adopted.revision_id.clone(),
        delivery_revision_id: landscape.delivery_revision_id.clone(),
        profile_id: landscape.profile_id.clone(),
        profile_version: landscape.profile_version.clone(),
        profile_hash: landscape.profile_hash.clone(),
        source_artifacts: Vec::new(),
        generated_at_ms: 5_000,
    };
    let acceptance = AcceptanceReport {
        acceptance_id: AcceptanceId::new("golden-b-acceptance")?,
        job_id: JobId::new("golden-b-job")?,
        plan_id: PlanId::new("golden-b-plan")?,
        plan_hash: ContentHash::from_bytes(b"golden-b-plan"),
        project_id: Some(project_id.clone()),
        revision_id: Some(adopted.revision_id.clone()),
        goal: None,
        required_outputs: Vec::new(),
        technical_status: TechnicalStatus::Passed,
        policy_status: PolicyStatus::NotRequired,
        review_status: ReviewStatus::Pending,
        delivery_status: DeliveryStatus::ReadyForReview,
        losses: Vec::new(),
        warnings: Vec::new(),
        evidence_refs: Vec::new(),
        review: None,
        created_at_ms: 5_000,
        updated_at_ms: 5_000,
    };
    let manifest = write_publish_kit(
        &publish_root,
        &PublishKitWriteRequest {
            delivery_revision: landscape,
            metadata: &metadata,
            provenance: &provenance,
            acceptance: &acceptance,
            video: &video,
            subtitle: Some(srt.as_bytes()),
            cover: Some(&cover),
            kit_version: 1,
            generated_at_ms: 5_000,
        },
    )?;
    assert_eq!(manifest.kit_version, 1);
    verify_publish_kit_directory(&publish_root.join("v0001"))?;
    assert_eq!(
        std::fs::read(publish_root.join("v0001").join("video.mp4"))?,
        video
    );
    assert!(manifest.items.iter().any(|item| matches!(
        item,
        PublishItemState::Present(file) if file.role == PublishItemRole::Subtitle
    )));
    assert!(manifest.items.iter().any(|item| matches!(
        item,
        PublishItemState::Present(file) if file.role == PublishItemRole::Cover
    )));
    assert_eq!(
        std::fs::read(publish_root.join("v0001").join("cover.png"))?,
        cover
    );
    let updated_metadata = PublishMetadata {
        title: "黄金 B 课程切片（修订标题）".to_owned(),
        ..metadata
    };
    let update = write_publish_metadata_update(&publish_root, 1, 2, &updated_metadata, 6_000)?;
    assert_eq!(update.changes.changed_fields, vec!["title"]);
    assert!(publish_root.join("v0001").exists());
    verify_publish_kit_directory(&publish_root.join("v0002"))?;
    assert!(publish_root.join("v0002").join("changes.json").exists());
    assert_eq!(
        std::fs::read(publish_root.join("v0002").join("video.mp4"))?,
        video
    );
    assert_eq!(
        std::fs::read(publish_root.join("v0002").join("cover.png"))?,
        cover
    );
    if std::env::var_os("AUTOV_FFMPEG").is_some() && std::env::var_os("AUTOV_FFPROBE").is_some() {
        std::env::set_var("AUTOV_WORKER", env!("CARGO_BIN_EXE_autov-worker"));
        let heartbeats = Arc::new(WorkerHeartbeatRegistry::new());
        let worker = Arc::new(
            WorkerProcessClient::from_env()?.with_heartbeat_registry(Arc::clone(&heartbeats)),
        );
        let real_providers = Arc::new(worker_providers(worker));
        let probe_providers = Arc::clone(&real_providers);
        let real_service = HostService::new_with_worker_heartbeats(
            workspace.path.clone(),
            WorkspaceId::default_workspace()?,
            1,
            real_providers,
            heartbeats,
        );
        real_service.recover_on_start()?;
        let video_path = fixture.join("lesson.mp4");
        let cut_request = autov_contracts::media_cut::MediaCutRequest {
            source: autov_contracts::capability::FileSource {
                path: video_path.to_string_lossy().into_owned(),
                content_hash: ContentHash::from_bytes(&video),
                byte_len: video.len() as u64,
            },
            output_path: workspace
                .path
                .join("golden-b-real-cut.mp4")
                .to_string_lossy()
                .into_owned(),
            interval: adopted_source_range.clone(),
            fps: Fps::new(30, 1)?,
            video_codec: "libopenh264".to_owned(),
            mode: autov_contracts::media_cut::MediaCutMode::ReencodeExact,
            preserve_audio: true,
        };
        let plan =
            match real_service.handle(HostRequest::CreateMediaOpPlan(CreateMediaOpPlanRequest {
                request: autov_contracts::media_ops::MediaOpRequest::Cut {
                    request: cut_request,
                },
            })) {
                HostResponse::Plan(plan) => plan,
                HostResponse::Error(error) => return Err(Box::new(error)),
                other => panic!("create real golden B cut plan failed: {other:?}"),
            };
        let started = match real_service.handle(HostRequest::StartJob(StartJobRequest {
            plan_id: plan.plan_id,
            actor: "golden-b-real".to_owned(),
            idempotency_key: "golden-b-real-cut".to_owned(),
            grant_ids: Vec::new(),
        })) {
            HostResponse::JobStarted(started) => started,
            HostResponse::Error(error) => return Err(Box::new(error)),
            other => panic!("start real golden B cut job failed: {other:?}"),
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
        let job = loop {
            match real_service.handle(HostRequest::GetJob {
                job_id: started.job.job_id.clone(),
            }) {
                HostResponse::Job(Some(job)) if job.state.is_terminal() => break job,
                HostResponse::Job(Some(_)) => {}
                HostResponse::Error(error) => return Err(Box::new(error)),
                other => panic!("get real golden B cut job failed: {other:?}"),
            }
            if std::time::Instant::now() >= deadline {
                return Err("timed out waiting for real golden B cut job".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        };
        if job.state != autov_contracts::job::JobState::Succeeded {
            return Err(format!(
                "real golden B cut job failed: state={:?} reason={:?}",
                job.state, job.terminal_reason
            )
            .into());
        }
        let media_acceptance = match real_service.handle(HostRequest::CreateAcceptanceReport(
            CreateAcceptanceReportRequest {
                job_id: job.job_id.clone(),
            },
        )) {
            HostResponse::AcceptanceReport(Some(report)) => report,
            HostResponse::Error(error) => return Err(Box::new(error)),
            other => panic!("real MediaOp acceptance failed: {other:?}"),
        };
        assert_eq!(media_acceptance.technical_status, TechnicalStatus::Passed);
        assert_eq!(media_acceptance.policy_status, PolicyStatus::NotRequired);
        assert_eq!(media_acceptance.review_status, ReviewStatus::Pending);
        assert_eq!(media_acceptance.project_id, None);
        assert_eq!(media_acceptance.revision_id, None);
        assert_eq!(media_acceptance.goal, None);
        assert_eq!(media_acceptance.required_outputs.len(), 1);
        assert!(media_acceptance.required_outputs[0].satisfied);
        let result = match real_service.handle(HostRequest::GetJobResult {
            job_id: job.job_id.clone(),
        }) {
            HostResponse::JobResult(result) => result,
            HostResponse::Error(error) => return Err(Box::new(error)),
            other => panic!("get real golden B cut result failed: {other:?}"),
        };
        let clip = result
            .artifacts
            .iter()
            .find(|artifact| {
                artifact.artifact.kind == autov_contracts::content::ArtifactKind::RenderedVideo
            })
            .ok_or("real golden B cut must produce a rendered video artifact")?;
        if clip.artifact.byte_len <= 1_000 || !Path::new(&clip.path).is_file() {
            return Err("real golden B cut produced no real MP4 file".into());
        }
        let clip_bytes = std::fs::read(&clip.path)?;
        if clip_bytes.len() <= 8 || &clip_bytes[4..8] != b"ftyp" {
            return Err("real golden B cut artifact is not an MP4".into());
        }
        let probed = probe_providers.media_probe.probe(
            &MediaProbeRequest {
                source: autov_contracts::capability::FileSource {
                    path: clip.path.clone(),
                    content_hash: ContentHash::from_bytes(&clip_bytes),
                    byte_len: clip_bytes.len() as u64,
                },
            },
            &CancelToken::new(),
        )?;
        if !probed.has_video
            || !probed.has_audio
            || probed.width != Some(320)
            || probed.height != Some(180)
        {
            return Err(format!("real golden B cut probe mismatch: {probed:?}").into());
        }
        if probed.duration_ms < 2_000 || probed.duration_ms > 4_000 {
            return Err(format!(
                "real golden B cut duration out of range: {}ms",
                probed.duration_ms
            )
            .into());
        }
        let aligned_subtitle = golden_b_cut_aligned_srt(&srt, &adopted_source_range)?;
        let aligned_cue_count = aligned_subtitle.matches(" --> ").count();
        if aligned_cue_count != 2 {
            return Err(format!(
                "cut-aligned subtitle must keep exactly 2 cues, got {aligned_cue_count}"
            )
            .into());
        }
        if aligned_subtitle.contains("第一句") || aligned_subtitle.contains("第四句") {
            return Err("cut-aligned subtitle must drop cues outside the adopted range".into());
        }
        if !aligned_subtitle.contains("00:00:00,100 --> 00:00:01,300")
            || !aligned_subtitle.contains("00:00:01,500 --> 00:00:02,700")
        {
            return Err("cut-aligned subtitle cues were not rebased to the cut".into());
        }
        let mut cut_provenance = provenance.clone();
        cut_provenance.generated_at_ms = 7_000;
        cut_provenance.source_artifacts = vec![ArtifactRef::new(
            clip.artifact.artifact_id.clone(),
            clip.artifact.content_hash.clone(),
        )];
        let cut_manifest = write_publish_kit(
            &publish_root,
            &PublishKitWriteRequest {
                delivery_revision: landscape,
                metadata: &updated_metadata,
                provenance: &cut_provenance,
                acceptance: &media_acceptance,
                video: &clip_bytes,
                subtitle: Some(aligned_subtitle.as_bytes()),
                cover: Some(&cover),
                kit_version: 3,
                generated_at_ms: 7_000,
            },
        )?;
        if cut_manifest.kit_version != 3 {
            return Err("cut-bound publish kit must be version 3".into());
        }
        verify_publish_kit_directory(&publish_root.join("v0003"))?;
        let delivered_video = std::fs::read(publish_root.join("v0003").join("video.mp4"))?;
        if delivered_video != clip_bytes || delivered_video == video {
            return Err(
                "publish kit v3 video must be the real cut artifact, not fixture video".into(),
            );
        }
        if std::fs::read(publish_root.join("v0003").join("subtitles.srt"))?
            != aligned_subtitle.as_bytes()
        {
            return Err("publish kit v3 subtitle must be cut-aligned".into());
        }
        if std::fs::read(publish_root.join("v0003").join("cover.png"))? != cover {
            return Err("publish kit v3 must retain the verified cover".into());
        }
        let provenance_json =
            std::fs::read_to_string(publish_root.join("v0003").join("provenance.json"))?;
        if !provenance_json.contains(clip.artifact.artifact_id.as_str())
            || !provenance_json.contains(clip.artifact.content_hash.as_str())
        {
            return Err("publish kit v3 provenance must reference the real cut artifact".into());
        }
        if std::fs::read(publish_root.join("v0001").join("video.mp4"))? != video
            || std::fs::read(publish_root.join("v0002").join("video.mp4"))? != video
        {
            return Err("cut delivery must not rewrite earlier publish kit versions".into());
        }
        let font_path = "C:/Windows/Fonts/NotoSansSC-VF.ttf";
        if Path::new(font_path).is_file() {
            let subtitle_cues = golden_b_srt_cues(&aligned_subtitle)?;
            if subtitle_cues.len() != 2
                || subtitle_cues[0].start_ms != 100
                || subtitle_cues[0].end_ms != 1_300
                || subtitle_cues[1].start_ms != 1_500
                || subtitle_cues[1].end_ms != 2_700
            {
                return Err("cut-aligned subtitle cues were not parsed as expected".into());
            }
            let burned_output = workspace.path.join("golden-b-subtitled.mp4");
            let subtitle_request = MediaSubtitleRequest {
                source: FileSource {
                    path: clip.path.clone(),
                    content_hash: ContentHash::from_bytes(&clip_bytes),
                    byte_len: clip_bytes.len() as u64,
                },
                output_path: burned_output.to_string_lossy().into_owned(),
                fps: Fps::new(30, 1)?,
                video_codec: "libopenh264".to_owned(),
                font_path: font_path.to_owned(),
                font_size_px: 16,
                safe_bottom_margin_px: 4,
                cues: subtitle_cues,
                preserve_audio: true,
            };
            let subtitle_plan = match real_service.handle(HostRequest::CreateMediaOpPlan(
                CreateMediaOpPlanRequest {
                    request: MediaOpRequest::Subtitle {
                        request: subtitle_request,
                    },
                },
            )) {
                HostResponse::Plan(plan) => plan,
                HostResponse::Error(error) => return Err(Box::new(error)),
                other => panic!("create real golden B subtitle plan failed: {other:?}"),
            };
            let subtitle_started =
                match real_service.handle(HostRequest::StartJob(StartJobRequest {
                    plan_id: subtitle_plan.plan_id,
                    actor: "golden-b-real".to_owned(),
                    idempotency_key: "golden-b-real-subtitle".to_owned(),
                    grant_ids: Vec::new(),
                })) {
                    HostResponse::JobStarted(started) => started,
                    HostResponse::Error(error) => return Err(Box::new(error)),
                    other => panic!("start real golden B subtitle job failed: {other:?}"),
                };
            let subtitle_job = loop {
                match real_service.handle(HostRequest::GetJob {
                    job_id: subtitle_started.job.job_id.clone(),
                }) {
                    HostResponse::Job(Some(job)) if job.state.is_terminal() => break job,
                    HostResponse::Job(Some(_)) => {}
                    HostResponse::Error(error) => return Err(Box::new(error)),
                    other => panic!("get real golden B subtitle job failed: {other:?}"),
                }
                if std::time::Instant::now() >= deadline {
                    return Err("timed out waiting for real golden B subtitle job".into());
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            };
            if subtitle_job.state != autov_contracts::job::JobState::Succeeded {
                return Err(format!(
                    "real golden B subtitle job failed: state={:?} reason={:?}",
                    subtitle_job.state, subtitle_job.terminal_reason
                )
                .into());
            }
            let subtitle_result = match real_service.handle(HostRequest::GetJobResult {
                job_id: subtitle_job.job_id.clone(),
            }) {
                HostResponse::JobResult(result) => result,
                HostResponse::Error(error) => return Err(Box::new(error)),
                other => panic!("get real golden B subtitle result failed: {other:?}"),
            };
            let subtitle_acceptance = match real_service.handle(
                HostRequest::CreateAcceptanceReport(CreateAcceptanceReportRequest {
                    job_id: subtitle_job.job_id.clone(),
                }),
            ) {
                HostResponse::AcceptanceReport(Some(report)) => report,
                HostResponse::Error(error) => return Err(Box::new(error)),
                other => panic!("real subtitle acceptance failed: {other:?}"),
            };
            assert_eq!(
                subtitle_acceptance.technical_status,
                TechnicalStatus::Passed
            );
            assert_eq!(subtitle_acceptance.project_id, None);
            assert_eq!(subtitle_acceptance.revision_id, None);
            assert_eq!(subtitle_acceptance.goal, None);
            assert_eq!(subtitle_acceptance.required_outputs.len(), 1);
            assert!(subtitle_acceptance.required_outputs[0].satisfied);
            let subtitled = subtitle_result
                .artifacts
                .iter()
                .find(|artifact| {
                    artifact.artifact.kind == autov_contracts::content::ArtifactKind::RenderedVideo
                })
                .ok_or("real golden B subtitle job must produce a rendered video artifact")?;
            let burned_bytes = std::fs::read(&subtitled.path)?;
            if burned_bytes.len() <= 8 || &burned_bytes[4..8] != b"ftyp" {
                return Err("real golden B subtitle artifact is not an MP4".into());
            }
            if burned_bytes == clip_bytes {
                return Err("real golden B subtitle burn-in must produce new bytes".into());
            }
            let burned_probe = probe_providers.media_probe.probe(
                &MediaProbeRequest {
                    source: FileSource {
                        path: subtitled.path.clone(),
                        content_hash: ContentHash::from_bytes(&burned_bytes),
                        byte_len: burned_bytes.len() as u64,
                    },
                },
                &CancelToken::new(),
            )?;
            if !burned_probe.has_video
                || !burned_probe.has_audio
                || burned_probe.width != Some(320)
                || burned_probe.height != Some(180)
            {
                return Err(
                    format!("real golden B subtitle probe mismatch: {burned_probe:?}").into(),
                );
            }
            if burned_probe.duration_ms < 2_000 || burned_probe.duration_ms > 4_000 {
                return Err(format!(
                    "real golden B subtitle duration out of range: {}ms",
                    burned_probe.duration_ms
                )
                .into());
            }
            let cover_dir = workspace.path.join("golden-b-cover-frames");
            let media_ops = probe_providers
                .media_ops
                .as_ref()
                .ok_or("worker media.ops must be wired")?;
            let decoded = media_ops.execute(
                &MediaOpRequest::Decode {
                    request: MediaDecodeRequest {
                        source: FileSource {
                            path: subtitled.path.clone(),
                            content_hash: ContentHash::from_bytes(&burned_bytes),
                            byte_len: burned_bytes.len() as u64,
                        },
                        output_dir: cover_dir.to_string_lossy().into_owned(),
                        fps: Fps::new(1, 1)?,
                        width: Some(320),
                        height: Some(180),
                        start_ms: Some(0),
                        end_ms: Some(1_000),
                    },
                },
                &CancelToken::new(),
            )?;
            let decoded_frames = match decoded {
                MediaOpResult::Decode { result } => result.frame_count,
                other => return Err(format!("unexpected decode result: {other:?}").into()),
            };
            if decoded_frames == 0 {
                return Err("real golden B cover decode produced no frames".into());
            }
            let cover_frame_path = cover_dir.join("frame_000000.png");
            let cover_frame = std::fs::read(&cover_frame_path)?;
            if cover_frame.len() <= 1_000 || &cover_frame[..8] != b"\x89PNG\r\n\x1a\n" {
                return Err("real golden B decoded cover is not a real PNG".into());
            }
            if cover_frame == cover {
                return Err("decoded cover must come from the real cut, not fixture cover".into());
            }
            let mut final_provenance = provenance.clone();
            final_provenance.generated_at_ms = 8_000;
            final_provenance.source_artifacts = vec![
                ArtifactRef::new(
                    clip.artifact.artifact_id.clone(),
                    clip.artifact.content_hash.clone(),
                ),
                ArtifactRef::new(
                    subtitled.artifact.artifact_id.clone(),
                    subtitled.artifact.content_hash.clone(),
                ),
            ];
            let final_manifest = write_publish_kit(
                &publish_root,
                &PublishKitWriteRequest {
                    delivery_revision: landscape,
                    metadata: &updated_metadata,
                    provenance: &final_provenance,
                    acceptance: &subtitle_acceptance,
                    video: &burned_bytes,
                    subtitle: Some(aligned_subtitle.as_bytes()),
                    cover: Some(&cover_frame),
                    kit_version: 4,
                    generated_at_ms: 8_000,
                },
            )?;
            if final_manifest.kit_version != 4 {
                return Err("subtitled publish kit must be version 4".into());
            }
            verify_publish_kit_directory(&publish_root.join("v0004"))?;
            if std::fs::read(publish_root.join("v0004").join("video.mp4"))? != burned_bytes
                || std::fs::read(publish_root.join("v0004").join("cover.png"))? != cover_frame
                || std::fs::read(publish_root.join("v0004").join("subtitles.srt"))?
                    != aligned_subtitle.as_bytes()
            {
                return Err(
                    "publish kit v4 must bind the real subtitled video and decoded cover".into(),
                );
            }
            let final_provenance_json =
                std::fs::read_to_string(publish_root.join("v0004").join("provenance.json"))?;
            if !final_provenance_json.contains(subtitled.artifact.artifact_id.as_str())
                || !final_provenance_json.contains(subtitled.artifact.content_hash.as_str())
            {
                return Err(
                    "publish kit v4 provenance must reference the real subtitled video".into(),
                );
            }
            if std::fs::read(publish_root.join("v0003").join("video.mp4"))? != clip_bytes {
                return Err("v4 delivery must not rewrite v3 cut delivery".into());
            }
        } else {
            eprintln!("not_run: real golden B subtitle burn-in requires the CJK font");
        }
    } else {
        eprintln!("not_run: real golden B cut requires AUTOV_FFMPEG/AUTOV_FFPROBE");
    }
    Ok(())
}

#[test]
fn golden_b_missing_subtitles_are_limited_and_analysis_records_reuse(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("golden-b-missing-subtitles")?;
    let service = service(&workspace);
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("examples")
        .join("golden-b");
    let video = std::fs::read(fixture.join("lesson.mp4"))?;
    let srt = std::fs::read_to_string(fixture.join("lesson.zh.srt"))?;
    assert!(video.len() > 10_000);
    let source_hash = ContentHash::from_bytes(&video);
    let source = AnalysisSourceRef {
        asset_id: AssetId::new("asset-golden-b-limits")?,
        content_hash: source_hash.clone(),
    };
    {
        let asset = Asset {
            asset_id: source.asset_id.clone(),
            content_hash: source_hash,
            media_type: "video/mp4".to_owned(),
            byte_len: video.len() as u64,
            original_name: Some("lesson.mp4".to_owned()),
            rights: RightsRecord::default(),
            created_at_ms: 1_000,
            kind: AssetKind::SourceAsset,
        };
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        uow.transaction(&mut |repositories| repositories.content().insert_asset(&asset))?;
    }
    let seed = CandidateSeed {
        kind: CandidateSeedKind::TimeWindow,
        range: AnalysisTimeRange {
            start_ms: 1_500,
            end_ms: 4_300,
        },
        label: Some("lesson core".to_owned()),
    };
    let missing_version = "golden-b-limits-missing";
    match service.handle(HostRequest::GenerateClipCandidates(
        GenerateClipCandidatesRequest {
            analysis_version: missing_version.to_owned(),
            seeds: vec![seed.clone()],
            candidate_prefix: "golden-b-missing".to_owned(),
        },
    )) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::NotFound),
        other => {
            return Err(format!(
                "candidate generation without author subtitles must fail with NotFound: {other:?}"
            )
            .into())
        }
    }
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        let mut records = Vec::new();
        uow.transaction(&mut |repositories| {
            records = repositories.analysis().list_analysis_artifacts()?;
            Ok(())
        })?;
        if records
            .iter()
            .any(|record| record.analysis_version == missing_version)
        {
            return Err(
                "missing-subtitle candidate generation must not persist an analysis record".into(),
            );
        }
    }
    let version = "golden-b-limits-1";
    let register = |content: &str| {
        HostRequest::RegisterAuthorSubtitle(RegisterAuthorSubtitleRequest {
            analysis_version: version.to_owned(),
            source: source.clone(),
            language: "zh".to_owned(),
            format: SubtitleFormat::Srt,
            content: content.to_owned(),
        })
    };
    let first_subtitle = match service.handle(register(&srt)) {
        HostResponse::AnalysisArtifact(Some(record)) => record,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("register author subtitle failed: {other:?}"),
    };
    let reused_subtitle = match service.handle(register(&srt)) {
        HostResponse::AnalysisArtifact(Some(record)) => record,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("re-register author subtitle failed: {other:?}"),
    };
    if first_subtitle != reused_subtitle {
        return Err("identical author subtitle registration must reuse the stored record".into());
    }
    let changed_srt = srt.replace("第一句", "改写的字幕");
    match service.handle(register(&changed_srt)) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::AlreadyExists),
        other => {
            return Err(format!(
                "changed subtitle content for one analysis version must be rejected: {other:?}"
            )
            .into())
        }
    }
    let generate = |analysis_version: &str, prefix: &str, seeds: Vec<CandidateSeed>| {
        HostRequest::GenerateClipCandidates(GenerateClipCandidatesRequest {
            analysis_version: analysis_version.to_owned(),
            seeds,
            candidate_prefix: prefix.to_owned(),
        })
    };
    let first_candidates =
        match service.handle(generate(version, "golden-b-limits", vec![seed.clone()])) {
            HostResponse::ClipCandidateGeneration(outcome) => outcome,
            HostResponse::Error(error) => return Err(Box::new(error)),
            other => panic!("generate candidates failed: {other:?}"),
        };
    let reused_candidates =
        match service.handle(generate(version, "golden-b-limits", vec![seed.clone()])) {
            HostResponse::ClipCandidateGeneration(outcome) => outcome,
            HostResponse::Error(error) => return Err(Box::new(error)),
            other => panic!("re-generate candidates failed: {other:?}"),
        };
    if first_candidates.record != reused_candidates.record {
        return Err("identical candidate generation must reuse the stored record".into());
    }
    let AnalysisArtifact::ClipCandidateSet(set) = &first_candidates.record.artifact else {
        return Err("expected clip candidate set".into());
    };
    if set.candidates.len() != 1 || set.candidates[0].cue_ids.is_empty() {
        return Err("author subtitle candidates must bind transcript cues".into());
    }
    if set.source != source {
        return Err("candidate set must bind the real source hash".into());
    }
    let different_seed = CandidateSeed {
        kind: CandidateSeedKind::TimeWindow,
        range: AnalysisTimeRange {
            start_ms: 3_000,
            end_ms: 4_200,
        },
        label: Some("different window".to_owned()),
    };
    match service.handle(generate(version, "golden-b-limits", vec![different_seed])) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::AlreadyExists),
        other => {
            return Err(format!(
                "different candidates for one analysis version must be rejected: {other:?}"
            )
            .into())
        }
    }
    let gap_version = "golden-b-limits-gap";
    match service.handle(HostRequest::RegisterAuthorSubtitle(
        RegisterAuthorSubtitleRequest {
            analysis_version: gap_version.to_owned(),
            source: source.clone(),
            language: "zh".to_owned(),
            format: SubtitleFormat::Srt,
            content: srt.clone(),
        },
    )) {
        HostResponse::AnalysisArtifact(Some(_)) => {}
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("register gap subtitle failed: {other:?}"),
    }
    let gap_seed = CandidateSeed {
        kind: CandidateSeedKind::TimeWindow,
        range: AnalysisTimeRange {
            start_ms: 4_300,
            end_ms: 4_500,
        },
        label: Some("between author cues".to_owned()),
    };
    let gap_outcome = match service.handle(generate(
        gap_version,
        "golden-b-gap",
        vec![gap_seed.clone()],
    )) {
        HostResponse::ClipCandidateGeneration(outcome) => outcome,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("generate gap candidates failed: {other:?}"),
    };
    if !gap_outcome.skipped_seeds.contains(&gap_seed) {
        return Err("seed without contained subtitle cues must be reported as skipped".into());
    }
    let AnalysisArtifact::ClipCandidateSet(gap_set) = &gap_outcome.record.artifact else {
        return Err("expected gap clip candidate set".into());
    };
    if !gap_set.candidates.is_empty() {
        return Err("a seed without contained subtitle cues must not fabricate candidates".into());
    }
    Ok(())
}

#[test]
fn component_pack_lifecycle_host_api_requires_trusted_client(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("component-pack-lifecycle-api")?;
    let service = service(&workspace);
    let manifest = manifest();
    let pack_id = manifest.pack_id.clone();
    let version = manifest.version.clone();
    let manifest_path = write_manifest(&workspace, "component-pack-lifecycle-api.json", &manifest);
    register_pack(
        &service,
        &manifest_path,
        "review:pack-lifecycle-api@1.0.0",
        Path::new(&std::env::current_exe()?),
    )?;
    let request = HostRequest::SetComponentPackLifecycle(SetComponentPackLifecycleRequest {
        pack_id: pack_id.clone(),
        version: version.clone(),
        state: CapabilityPackLifecycleState::Disabled,
    });
    match service.handle_for_client(
        request.clone(),
        Some(Path::new("C:/untrusted/autov-approve.exe")),
    ) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::AuthorizationRequired),
        other => panic!("untrusted lifecycle change must be rejected: {other:?}"),
    }
    match service.handle_for_client(request, Some(Path::new(&std::env::current_exe()?))) {
        HostResponse::ComponentPack(Some(pack)) => {
            assert_eq!(pack.manifest.pack_id, pack_id);
            assert_eq!(pack.lifecycle_state, CapabilityPackLifecycleState::Disabled);
        }
        other => panic!("trusted lifecycle change failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn uninstalled_component_pack_keeps_history_readable_but_blocks_replan(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("component-pack-uninstall-history")?;
    let service = service(&workspace);
    let manifest = manifest();
    let manifest_path = write_manifest(&workspace, "component-pack-uninstall.json", &manifest);
    register_pack(
        &service,
        &manifest_path,
        "review:pack-uninstall-history@1.0.0",
        Path::new(&std::env::current_exe()?),
    )?;
    let (project_id, initial_revision) = create_project(&service)?;
    let scene_revision = add_scene(&service, &project_id, &initial_revision, "uninstall-scene")?;
    let instance = build_component_instance(
        &manifest,
        SceneId::new("scene-1")?,
        ComponentInstanceId::new("component-history")?,
        "card",
        valid_values(),
        None,
    )?;
    let applied = apply_commands(
        &service,
        &project_id,
        &scene_revision,
        "uninstall-instantiate",
        vec![CompositionCommand::InstantiateComponent { instance }],
    )?;
    let revision_id = applied.revision_id.clone();
    match service.handle_for_client(
        HostRequest::SetComponentPackLifecycle(SetComponentPackLifecycleRequest {
            pack_id: manifest.pack_id.clone(),
            version: manifest.version.clone(),
            state: CapabilityPackLifecycleState::Uninstalled,
        }),
        Some(Path::new(&std::env::current_exe()?)),
    ) {
        HostResponse::ComponentPack(Some(pack)) => assert_eq!(
            pack.lifecycle_state,
            CapabilityPackLifecycleState::Uninstalled
        ),
        other => panic!("uninstall failed: {other:?}"),
    }
    match service.handle(HostRequest::RevisionGet {
        revision_id: revision_id.clone(),
    }) {
        HostResponse::Revision(Some(revision)) => assert!(revision
            .composition
            .components
            .iter()
            .any(|component| component.component_id == "card")),
        other => panic!("historical revision must remain readable: {other:?}"),
    }
    match service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id,
            revision_id: Some(revision_id),
            fps: Fps::new(30, 1).expect("fps"),
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,
        },
    )) {
        HostResponse::Error(error) => {
            assert_eq!(error.code, ErrorCode::MissingInput);
            assert_eq!(
                error
                    .details
                    .as_ref()
                    .and_then(|details| details.get("reason"))
                    .and_then(|reason| reason.as_str()),
                Some("component_pack_not_enabled")
            );
        }
        other => panic!("replan must report missing uninstalled pack: {other:?}"),
    }
    Ok(())
}

#[test]
fn host_skill_install_persists_and_conflicts_on_changed_content(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("host-skill-install")?;
    let _service = service(&workspace);
    let supply_chain = CapabilityPackSupplyChain {
        license_identifier: "Apache-2.0".to_owned(),
        license_notice: Some("skill notice".to_owned()),
        sbom_hash: ContentHash::from_bytes(b"skill-sbom"),
    };
    let record = HostSkillInstallRecord::install(
        "skill-test".to_owned(),
        "1.0.0".to_owned(),
        ContentHash::from_bytes(b"skill-content"),
        supply_chain.clone(),
        1_000,
    )?;
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let installed = autov_core::host_skills::install_host_skill(&mut uow, record)?;
    assert_eq!(installed.state, CapabilityPackLifecycleState::Enabled);
    drop(uow);
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let stored = autov_core::host_skills::get_host_skill(&mut uow, "skill-test", "1.0.0")?
        .expect("skill persisted");
    assert_eq!(
        stored.content_hash,
        ContentHash::from_bytes(b"skill-content")
    );
    let disabled = autov_core::host_skills::transition_host_skill_lifecycle(
        &mut uow,
        "skill-test",
        "1.0.0",
        CapabilityPackLifecycleState::Disabled,
        1_100,
    )?;
    assert_eq!(disabled.state, CapabilityPackLifecycleState::Disabled);
    let conflict = HostSkillInstallRecord::install(
        "skill-test".to_owned(),
        "1.0.0".to_owned(),
        ContentHash::from_bytes(b"changed-skill-content"),
        supply_chain,
        1_200,
    )?;
    let error = autov_core::host_skills::install_host_skill(&mut uow, conflict)
        .expect_err("changed content must conflict");
    assert_eq!(error.code, ErrorCode::AlreadyExists);
    assert_eq!(
        autov_core::host_skills::list_host_skills(&mut uow)?.len(),
        1
    );
    Ok(())
}

#[test]
fn host_skill_api_is_trusted_and_persists_lifecycle() -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("host-skill-api")?;
    let service = service(&workspace);
    let skill = HostSkillInstallRecord::install(
        "skill-api".to_owned(),
        "1.0.0".to_owned(),
        ContentHash::from_bytes(b"skill-api-content"),
        CapabilityPackSupplyChain {
            license_identifier: "Apache-2.0".to_owned(),
            license_notice: None,
            sbom_hash: ContentHash::from_bytes(b"skill-api-sbom"),
        },
        1_000,
    )?;
    let install_request = HostRequest::InstallHostSkill(InstallHostSkillRequest {
        skill: skill.clone(),
    });
    match service.handle_for_client(
        install_request.clone(),
        Some(Path::new("C:/untrusted/autov-approve.exe")),
    ) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::AuthorizationRequired),
        other => panic!("untrusted skill install must be rejected: {other:?}"),
    }
    match service.handle_for_client(install_request, Some(Path::new(&std::env::current_exe()?))) {
        HostResponse::HostSkill(Some(installed)) => {
            assert_eq!(installed.skill_id, "skill-api");
            assert_eq!(installed.state, CapabilityPackLifecycleState::Enabled);
        }
        other => panic!("trusted skill install failed: {other:?}"),
    }
    match service.handle(HostRequest::GetHostSkill {
        skill_id: "skill-api".to_owned(),
        version: "1.0.0".to_owned(),
    }) {
        HostResponse::HostSkill(Some(found)) => assert_eq!(found, skill),
        other => panic!("host skill not found: {other:?}"),
    }
    match service.handle(HostRequest::ListHostSkills) {
        HostResponse::HostSkills(skills) => assert_eq!(skills.len(), 1),
        other => panic!("unexpected host skill list: {other:?}"),
    }
    match service.handle_for_client(
        HostRequest::SetHostSkillLifecycle(SetHostSkillLifecycleRequest {
            skill_id: "skill-api".to_owned(),
            version: "1.0.0".to_owned(),
            state: CapabilityPackLifecycleState::Disabled,
        }),
        Some(Path::new(&std::env::current_exe()?)),
    ) {
        HostResponse::HostSkill(Some(disabled)) => {
            assert_eq!(disabled.state, CapabilityPackLifecycleState::Disabled)
        }
        other => panic!("trusted host skill disable failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn workspace_settings_host_api_requires_trusted_update() -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("workspace-settings-api")?;
    let service = service(&workspace);
    let defaults = match service.handle(HostRequest::GetWorkspaceSettings) {
        HostResponse::WorkspaceSettings(settings) => settings,
        other => panic!("unexpected default settings response: {other:?}"),
    };
    assert_eq!(defaults, WorkspaceSettings::default());
    let mut settings = defaults;
    settings.paths.cache_dir = Some("C:/autov/cache".to_owned());
    settings.model_connection.enabled = true;
    settings.model_connection.endpoint = Some("http://127.0.0.1:11434".to_owned());
    settings.privacy.background_analysis_enabled = true;
    let request = HostRequest::UpdateWorkspaceSettings(settings.clone());
    match service.handle_for_client(
        request.clone(),
        Some(Path::new("C:/untrusted/autov-approve.exe")),
    ) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::AuthorizationRequired),
        other => panic!("untrusted settings update must be rejected: {other:?}"),
    }
    match service.handle_for_client(request, Some(Path::new(&std::env::current_exe()?))) {
        HostResponse::WorkspaceSettings(saved) => assert_eq!(saved, settings),
        other => panic!("trusted settings update failed: {other:?}"),
    }
    match service.handle(HostRequest::GetWorkspaceSettings) {
        HostResponse::WorkspaceSettings(saved) => assert_eq!(saved, settings),
        other => panic!("unexpected settings readback: {other:?}"),
    }
    let saved_preference = match service.handle(HostRequest::SaveUserPreference(
        autov_contracts::settings::SaveUserPreferenceRequest {
            preference_id: "pref-host-1".to_owned(),
            actor_id: "alice".to_owned(),
            key: "caption_tone".to_owned(),
            value: "concise Chinese".to_owned(),
            enabled: true,
        },
    )) {
        HostResponse::UserPreference(preference) => preference,
        other => panic!("save user preference Host API failed: {other:?}"),
    };
    assert_eq!(saved_preference.preference_id, "pref-host-1");
    assert!(saved_preference.enabled);
    match service.handle(HostRequest::ListUserPreferences(
        autov_contracts::settings::ListUserPreferencesRequest {
            actor_id: Some("alice".to_owned()),
        },
    )) {
        HostResponse::UserPreferences(preferences) => {
            assert_eq!(preferences.len(), 1);
            assert_eq!(preferences[0].preference_id, "pref-host-1");
        }
        other => panic!("list user preferences Host API failed: {other:?}"),
    }
    match service.handle(HostRequest::DeleteUserPreference(
        autov_contracts::settings::DeleteUserPreferenceRequest {
            preference_id: "pref-host-1".to_owned(),
        },
    )) {
        HostResponse::UserPreferenceDeleted(removed) => assert!(removed),
        other => panic!("delete user preference Host API failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn analysis_artifact_host_api_requires_trusted_store() -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("analysis-artifact-api")?;
    let service = service(&workspace);
    let source = AnalysisSourceRef {
        asset_id: AssetId::new("asset-analysis-api")?,
        content_hash: ContentHash::from_bytes(b"source-analysis-api"),
    };
    let record = AnalysisArtifactRecord {
        analysis_version: "analysis-api-1".to_owned(),
        source: source.clone(),
        artifact: AnalysisArtifact::Transcript(TranscriptArtifact {
            schema_version: ANALYSIS_SCHEMA_VERSION,
            analysis_version: "analysis-api-1".to_owned(),
            source,
            language: "zh".to_owned(),
            cues: vec![TranscriptCue {
                cue_id: "cue-1".to_owned(),
                range: AnalysisTimeRange {
                    start_ms: 0,
                    end_ms: 1_000,
                },
                text: "第一句".to_owned(),
            }],
        }),
        created_at_ms: 1_000,
    };
    let request = HostRequest::StoreAnalysisArtifact(record.clone());
    match service.handle_for_client(
        request.clone(),
        Some(Path::new("C:/untrusted/autov-approve.exe")),
    ) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::AuthorizationRequired),
        other => panic!("untrusted analysis artifact store must be rejected: {other:?}"),
    }
    match service.handle_for_client(request, Some(Path::new(&std::env::current_exe()?))) {
        HostResponse::AnalysisArtifact(Some(saved)) => assert_eq!(saved, record),
        other => panic!("trusted analysis artifact store failed: {other:?}"),
    }
    match service.handle(HostRequest::GetAnalysisArtifact {
        analysis_version: "analysis-api-1".to_owned(),
        kind: AnalysisArtifactKind::Transcript,
    }) {
        HostResponse::AnalysisArtifact(Some(found)) => assert_eq!(found, record),
        other => panic!("analysis artifact readback failed: {other:?}"),
    }
    match service.handle(HostRequest::ListAnalysisArtifacts) {
        HostResponse::AnalysisArtifacts(records) => assert_eq!(records.len(), 1),
        other => panic!("unexpected analysis artifact list: {other:?}"),
    }
    Ok(())
}

#[test]
fn adopting_clip_candidate_atomically_creates_source_clip_revision(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("analysis-adoption")?;
    let service = service(&workspace);
    let source = AnalysisSourceRef {
        asset_id: AssetId::new("asset-adopt")?,
        content_hash: ContentHash::from_bytes(b"source-adopt-v1"),
    };
    {
        let asset = Asset {
            asset_id: source.asset_id.clone(),
            content_hash: source.content_hash.clone(),
            media_type: "video/mp4".to_owned(),
            byte_len: 123,
            original_name: Some("source-adopt.mp4".to_owned()),
            rights: RightsRecord::default(),
            created_at_ms: 1_000,
            kind: AssetKind::SourceAsset,
        };
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        uow.transaction(&mut |repositories| repositories.content().insert_asset(&asset))?;
    }
    let transcript = TranscriptArtifact {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        analysis_version: "analysis-adopt-1".to_owned(),
        source: source.clone(),
        language: "zh".to_owned(),
        cues: vec![TranscriptCue {
            cue_id: "cue-1".to_owned(),
            range: AnalysisTimeRange {
                start_ms: 0,
                end_ms: 1_000,
            },
            text: "采用候选".to_owned(),
        }],
    };
    let set = ClipCandidateSet {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        analysis_version: "analysis-adopt-1".to_owned(),
        source: source.clone(),
        candidates: vec![ClipCandidate {
            candidate_id: "candidate-1".to_owned(),
            source: source.clone(),
            analysis_version: "analysis-adopt-1".to_owned(),
            range: AnalysisTimeRange {
                start_ms: 0,
                end_ms: 1_000,
            },
            cue_ids: vec!["cue-1".to_owned()],
            score: 0.8,
            reasons: vec!["complete semantic boundary".to_owned()],
            review_state: CandidateReviewState::Pending,
            requires_review: false,
        }],
    };
    set.validate_against(&transcript)?;
    let record = AnalysisArtifactRecord {
        analysis_version: "analysis-adopt-1".to_owned(),
        source: source.clone(),
        artifact: AnalysisArtifact::ClipCandidateSet(set),
        created_at_ms: 1_000,
    };
    match service.handle_for_client(
        HostRequest::StoreAnalysisArtifact(record),
        Some(Path::new(&std::env::current_exe()?)),
    ) {
        HostResponse::AnalysisArtifact(Some(_)) => {}
        other => panic!("store candidate set failed: {other:?}"),
    }
    let (project_id, initial_revision) = create_project(&service)?;
    let track_id = TrackId::new("clip-track")?;
    let added = apply_commands(
        &service,
        &project_id,
        &initial_revision,
        "add-clip-track",
        vec![CompositionCommand::AddTrack {
            track: Track {
                id: track_id.clone(),
                kind: TrackKind::Overlay,
                z_order: 0,
                muted: false,
                locked: false,
                items: Vec::new(),
            },
        }],
    )?;
    let request = AdoptClipCandidateRequest {
        project_id: project_id.clone(),
        base_revision_id: added.revision_id.clone(),
        idempotency_key: "adopt-fail".to_owned(),
        analysis_version: "analysis-adopt-1".to_owned(),
        candidate_id: "candidate-1".to_owned(),
        track_id: TrackId::new("missing-track")?,
        item_id: TrackItemId::new("clip-1")?,
        timeline_start_ms: 0,
        actor: "test".to_owned(),
    };
    match service.handle(HostRequest::AdoptClipCandidate(request.clone())) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::NotFound),
        other => panic!("missing track must reject adoption: {other:?}"),
    }
    let pending = match service.handle(HostRequest::GetAnalysisArtifact {
        analysis_version: "analysis-adopt-1".to_owned(),
        kind: AnalysisArtifactKind::ClipCandidateSet,
    }) {
        HostResponse::AnalysisArtifact(Some(record)) => record,
        other => panic!("candidate set missing after rejected adoption: {other:?}"),
    };
    let AnalysisArtifact::ClipCandidateSet(pending_set) = pending.artifact else {
        panic!("expected clip candidate set");
    };
    assert_eq!(
        pending_set.candidates[0].review_state,
        CandidateReviewState::Pending
    );
    let mut good = request;
    good.idempotency_key = "adopt-ok".to_owned();
    good.track_id = track_id;
    let result = match service.handle(HostRequest::AdoptClipCandidate(good.clone())) {
        HostResponse::CommandsApplied(result) => result,
        other => panic!("trusted adoption command failed: {other:?}"),
    };
    assert_eq!(result.parent_revision_id, added.revision_id);
    assert_ne!(result.revision_id, added.revision_id);
    let replay = match service.handle(HostRequest::AdoptClipCandidate(good.clone())) {
        HostResponse::CommandsApplied(result) => result,
        other => panic!("adoption replay failed: {other:?}"),
    };
    assert_eq!(replay.revision_id, result.revision_id);
    let mut other = good.clone();
    other.idempotency_key = "adopt-other".to_owned();
    match service.handle(HostRequest::AdoptClipCandidate(other)) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::AlreadyExists),
        other => panic!("already adopted candidate must reject: {other:?}"),
    }
    let adopted = match service.handle(HostRequest::GetAnalysisArtifact {
        analysis_version: "analysis-adopt-1".to_owned(),
        kind: AnalysisArtifactKind::ClipCandidateSet,
    }) {
        HostResponse::AnalysisArtifact(Some(record)) => record,
        other => panic!("adopted candidate set missing: {other:?}"),
    };
    let AnalysisArtifact::ClipCandidateSet(adopted_set) = adopted.artifact else {
        panic!("expected clip candidate set");
    };
    assert_eq!(
        adopted_set.candidates[0].review_state,
        CandidateReviewState::Adopted
    );
    match service.handle(HostRequest::RevisionGet {
        revision_id: result.revision_id,
    }) {
        HostResponse::Revision(Some(revision)) => {
            let item = revision.composition.tracks[0]
                .items
                .iter()
                .find(|item| item.id.as_str() == "clip-1")
                .expect("adopted source clip is in new revision");
            match &item.source {
                TrackItemSource::Asset { asset } => {
                    assert_eq!(asset.asset_id, source.asset_id);
                    assert_eq!(asset.content_hash, source.content_hash);
                }
                other => panic!("unexpected adopted clip source: {other:?}"),
            }
            assert!(item.source_range.is_some());
        }
        other => panic!("unexpected adopted revision response: {other:?}"),
    }
    Ok(())
}

#[test]
fn author_subtitle_registration_is_idempotent_and_conflicts_on_changed_content(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("author-subtitle-register")?;
    let service = service(&workspace);
    let source = AnalysisSourceRef {
        asset_id: AssetId::new("asset-subtitle")?,
        content_hash: ContentHash::from_bytes(b"source-subtitle-v1"),
    };
    let request = RegisterAuthorSubtitleRequest {
        analysis_version: "author-subtitle-1".to_owned(),
        source: source.clone(),
        language: "zh".to_owned(),
        format: SubtitleFormat::Srt,
        content: "1\n00:00:00,000 --> 00:00:01,000\n作者字幕\n".to_owned(),
    };
    let first = match service.handle(HostRequest::RegisterAuthorSubtitle(request.clone())) {
        HostResponse::AnalysisArtifact(Some(record)) => record,
        other => panic!("author subtitle registration failed: {other:?}"),
    };
    let AnalysisArtifact::Transcript(transcript) = &first.artifact else {
        panic!("expected transcript artifact");
    };
    assert_eq!(transcript.cues.len(), 1);
    assert_eq!(transcript.cues[0].text, "作者字幕");
    match service.handle(HostRequest::RegisterAuthorSubtitle(request.clone())) {
        HostResponse::AnalysisArtifact(Some(replay)) => assert_eq!(replay, first),
        other => panic!("idempotent subtitle registration failed: {other:?}"),
    }
    let mut changed = request;
    changed.content = "1\n00:00:00,000 --> 00:00:01,000\n不同字幕\n".to_owned();
    match service.handle(HostRequest::RegisterAuthorSubtitle(changed)) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::AlreadyExists),
        other => panic!("changed subtitle content must conflict: {other:?}"),
    }
    Ok(())
}

#[test]
fn subtitle_revision_marks_old_candidates_stale_and_flags_adopted_review(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("subtitle-revision-stale")?;
    let service = service(&workspace);
    let source = AnalysisSourceRef {
        asset_id: AssetId::new("asset-subtitle-stale")?,
        content_hash: ContentHash::from_bytes(b"source-subtitle-stale-v1"),
    };
    let candidate = |id: &str, state: CandidateReviewState| ClipCandidate {
        candidate_id: id.to_owned(),
        source: source.clone(),
        analysis_version: "subtitle-stale-1".to_owned(),
        range: AnalysisTimeRange {
            start_ms: 0,
            end_ms: 1_000,
        },
        cue_ids: vec!["srt-1".to_owned()],
        score: 0.8,
        reasons: vec!["boundary".to_owned()],
        review_state: state,
        requires_review: false,
    };
    let record = AnalysisArtifactRecord {
        analysis_version: "subtitle-stale-1".to_owned(),
        source: source.clone(),
        artifact: AnalysisArtifact::ClipCandidateSet(ClipCandidateSet {
            schema_version: ANALYSIS_SCHEMA_VERSION,
            analysis_version: "subtitle-stale-1".to_owned(),
            source: source.clone(),
            candidates: vec![
                candidate("pending", CandidateReviewState::Pending),
                candidate("adopted", CandidateReviewState::Adopted),
            ],
        }),
        created_at_ms: 1_000,
    };
    match service.handle_for_client(
        HostRequest::StoreAnalysisArtifact(record),
        Some(Path::new(&std::env::current_exe()?)),
    ) {
        HostResponse::AnalysisArtifact(Some(_)) => {}
        other => panic!("store old candidate set failed: {other:?}"),
    }
    match service.handle(HostRequest::RegisterAuthorSubtitle(
        RegisterAuthorSubtitleRequest {
            analysis_version: "subtitle-stale-2".to_owned(),
            source: source.clone(),
            language: "zh".to_owned(),
            format: SubtitleFormat::Srt,
            content: "1\n00:00:00,000 --> 00:00:01,000\n修订后的字幕\n".to_owned(),
        },
    )) {
        HostResponse::AnalysisArtifact(Some(_)) => {}
        other => panic!("revised subtitle registration failed: {other:?}"),
    }
    let old = match service.handle(HostRequest::GetAnalysisArtifact {
        analysis_version: "subtitle-stale-1".to_owned(),
        kind: AnalysisArtifactKind::ClipCandidateSet,
    }) {
        HostResponse::AnalysisArtifact(Some(record)) => record,
        other => panic!("old candidate set missing: {other:?}"),
    };
    let AnalysisArtifact::ClipCandidateSet(set) = old.artifact else {
        panic!("expected clip candidate set");
    };
    assert_eq!(set.candidates[0].review_state, CandidateReviewState::Stale);
    assert_eq!(
        set.candidates[1].review_state,
        CandidateReviewState::Adopted
    );
    assert!(set.candidates[1].requires_review);
    Ok(())
}

#[test]
fn seeded_candidate_generation_host_api_persists_and_reports_skipped(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("seeded-candidate-host")?;
    let service = service(&workspace);
    let source = AnalysisSourceRef {
        asset_id: AssetId::new("asset-seed-host")?,
        content_hash: ContentHash::from_bytes(b"source-seed-host"),
    };
    match service.handle(HostRequest::RegisterAuthorSubtitle(
        RegisterAuthorSubtitleRequest {
            analysis_version: "seed-host-1".to_owned(),
            source: source.clone(),
            language: "zh".to_owned(),
            format: SubtitleFormat::Srt,
            content: "1\n00:00:00,000 --> 00:00:01,000\n第一句\n\n2\n00:00:01,500 --> 00:00:02,500\n第二句\n".to_owned(),
        },
    )) {
        HostResponse::AnalysisArtifact(Some(_)) => {}
        other => panic!("author subtitle registration failed: {other:?}"),
    }
    let request = GenerateClipCandidatesRequest {
        analysis_version: "seed-host-1".to_owned(),
        seeds: vec![
            CandidateSeed {
                kind: CandidateSeedKind::UserMarker,
                range: AnalysisTimeRange {
                    start_ms: 0,
                    end_ms: 1_000,
                },
                label: Some("opening".to_owned()),
            },
            CandidateSeed {
                kind: CandidateSeedKind::TimeWindow,
                range: AnalysisTimeRange {
                    start_ms: 4_000,
                    end_ms: 5_000,
                },
                label: None,
            },
        ],
        candidate_prefix: "seed".to_owned(),
    };
    let first = match service.handle(HostRequest::GenerateClipCandidates(request.clone())) {
        HostResponse::ClipCandidateGeneration(outcome) => outcome,
        other => panic!("candidate generation failed: {other:?}"),
    };
    let AnalysisArtifact::ClipCandidateSet(set) = &first.record.artifact else {
        panic!("expected clip candidate set");
    };
    assert_eq!(set.candidates.len(), 1);
    assert_eq!(set.candidates[0].cue_ids, vec!["srt-1"]);
    assert_eq!(
        set.candidates[0].review_state,
        CandidateReviewState::Pending
    );
    assert_eq!(first.skipped_seeds.len(), 1);
    assert_eq!(first.record.source, source);
    let replay = match service.handle(HostRequest::GenerateClipCandidates(request.clone())) {
        HostResponse::ClipCandidateGeneration(outcome) => outcome,
        other => panic!("candidate generation replay failed: {other:?}"),
    };
    assert_eq!(replay, first);
    let mut changed = request;
    changed.candidate_prefix = "other".to_owned();
    match service.handle(HostRequest::GenerateClipCandidates(changed)) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::AlreadyExists),
        other => panic!("different candidate set must conflict: {other:?}"),
    }
    match service.handle(HostRequest::GetAnalysisArtifact {
        analysis_version: "seed-host-1".to_owned(),
        kind: AnalysisArtifactKind::ClipCandidateSet,
    }) {
        HostResponse::AnalysisArtifact(Some(record)) => assert_eq!(record, first.record),
        other => panic!("seeded candidate set not persisted: {other:?}"),
    }
    Ok(())
}

#[test]
fn chunk_plan_checkpoint_host_api_resumes_to_final_coverage(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("chunk-plan-host")?;
    let service = service(&workspace);
    let source = AnalysisSourceRef {
        asset_id: AssetId::new("asset-chunk-host")?,
        content_hash: ContentHash::from_bytes(b"source-chunk-host"),
    };
    let plan = match service.handle(HostRequest::PlanAnalysisChunks(PlanAnalysisChunksRequest {
        source: source.clone(),
        analysis_version: "chunk-host-1".to_owned(),
        total_range: AnalysisTimeRange {
            start_ms: 0,
            end_ms: 25_000,
        },
        chunk_ms: 10_000,
        overlap_ms: 1_000,
        candidate_prefix: "chunk".to_owned(),
    })) {
        HostResponse::AnalysisChunkPlan(Some(plan)) => plan,
        other => panic!("chunk plan creation failed: {other:?}"),
    };
    assert_eq!(plan.chunks.len(), 3);
    match service.handle(HostRequest::ResumeAnalysisPlan {
        analysis_version: "chunk-host-1".to_owned(),
    }) {
        HostResponse::AnalysisResume(Some(report)) => {
            assert_eq!(report.completed_chunks, Vec::<u32>::new());
            assert_eq!(report.pending_chunks, vec![0, 1, 2]);
            assert_eq!(report.coverage_basis_points, 0);
            assert_eq!(report.status, AnalysisCoverageStatus::Partial);
        }
        other => panic!("initial resume report failed: {other:?}"),
    }
    let checkpoint = |index: usize| ChunkCheckpoint {
        chunk_id: plan.chunks[index].chunk_id.clone(),
        chunk_index: plan.chunks[index].index,
        analysis_version: plan.analysis_version.clone(),
        source: source.clone(),
        processed_range: plan.chunks[index].core_range.clone(),
        candidate_ids: vec![format!("candidate-{index}")],
    };
    match service.handle(HostRequest::SaveAnalysisChunkCheckpoint(checkpoint(1))) {
        HostResponse::AnalysisResume(Some(report)) => {
            assert_eq!(report.completed_chunks, vec![1]);
            assert_eq!(report.pending_chunks, vec![0, 2]);
            assert_eq!(report.coverage_basis_points, 4_000);
            assert_eq!(report.status, AnalysisCoverageStatus::Partial);
        }
        other => panic!("chunk 1 checkpoint failed: {other:?}"),
    }
    // Simulate an interrupted worker whose process is restarted on the same workspace.
    let service = self::service(&workspace);
    match service.handle(HostRequest::ResumeAnalysisPlan {
        analysis_version: "chunk-host-1".to_owned(),
    }) {
        HostResponse::AnalysisResume(Some(report)) => {
            assert_eq!(report.completed_chunks, vec![1]);
            assert_eq!(report.pending_chunks, vec![0, 2]);
        }
        other => panic!("restart resume report failed: {other:?}"),
    }
    for index in [0, 2] {
        match service.handle(HostRequest::SaveAnalysisChunkCheckpoint(checkpoint(index))) {
            HostResponse::AnalysisResume(Some(report)) => {
                if index == 2 {
                    assert_eq!(report.status, AnalysisCoverageStatus::Final);
                    assert_eq!(report.coverage_basis_points, 10_000);
                    assert!(report.pending_chunks.is_empty());
                }
            }
            other => panic!("checkpoint {index} failed: {other:?}"),
        }
    }
    match service.handle(HostRequest::GetAnalysisChunkPlan {
        analysis_version: "chunk-host-1".to_owned(),
    }) {
        HostResponse::AnalysisChunkPlan(Some(found)) => assert_eq!(found, plan),
        other => panic!("chunk plan readback failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn build_reframe_plans_host_api_returns_two_aspects_preserving_key_content(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("reframe-api")?;
    let service = service(&workspace);
    let request = BuildReframePlansRequest {
        source: AnalysisSourceRef {
            asset_id: AssetId::new("asset-reframe-api")?,
            content_hash: ContentHash::from_bytes(b"source-reframe-api"),
        },
        analysis_version: "reframe-api-1".to_owned(),
        source_width: 1_920,
        source_height: 1_080,
        key_content_regions: vec![KeyContentRegion {
            kind: VisualContentKind::Person,
            rect: AnalysisNormalizedRect {
                x: 0.4,
                y: 0.1,
                width: 0.2,
                height: 0.8,
            },
            label: "presenter".to_owned(),
        }],
    };
    match service.handle(HostRequest::BuildReframePlans(request)) {
        HostResponse::ReframePlans(set) => {
            set.validate()?;
            assert_eq!(set.plans.len(), 2);
            assert_eq!(set.plans[0].aspect, ReframeAspect::Landscape16x9);
            assert_eq!(set.plans[1].aspect, ReframeAspect::Portrait9x16);
            assert_eq!(set.plans[0].analysis_version, "reframe-api-1");
            assert_eq!(set.plans[1].analysis_version, "reframe-api-1");
            assert!(set.plans[1].crop.width < set.plans[0].crop.width);
        }
        other => panic!("reframe plan set failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn evaluate_quality_checks_host_api_reports_blocking_q1_issues(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("quality-host")?;
    let service = service(&workspace);
    let request = EvaluateQualityChecksRequest {
        q0: Vec::new(),
        q1: vec![Q1LimitedCheckInput {
            target: CheckTarget::Project {
                project_id: ProjectId::new("quality-host-project")?,
            },
            evidence_refs: Vec::new(),
            missing_fonts: vec!["Noto".to_owned()],
            overflow_objects: Vec::new(),
            occlusion_risks: Vec::new(),
            missing_items: vec!["asset-missing".to_owned()],
            unresolved_parameters: Vec::new(),
        }],
    };
    match service.handle(HostRequest::EvaluateQualityChecks(request)) {
        HostResponse::QualityChecks(report) => {
            assert_eq!(report.issues.len(), 2);
            assert_eq!(report.counts.total, 2);
            assert_eq!(report.counts.error, 1);
            assert_eq!(report.counts.warning, 1);
            assert!(report.blocking);
            assert!(report
                .issues
                .iter()
                .any(|issue| issue.rule_id == "q1.missing_item"));
        }
        other => panic!("quality checks Host API failed: {other:?}"),
    }
    Ok(())
}

fn create_project(
    service: &HostService,
) -> Result<(ProjectId, RevisionId), Box<dyn std::error::Error>> {
    let response = service.handle(HostRequest::ProjectCreate(Box::new(CreateProjectRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: Some(ProjectId::new("project-component")?),
        name: "Component project".to_owned(),
        goal: VideoGoalSpec::new("Component project"),
        initial_composition: None,
        actor: "test".to_owned(),
    })));
    match response {
        HostResponse::ProjectCreated(created) => Ok((
            created.project.project_id,
            created.initial_revision.revision_id,
        )),
        HostResponse::Error(error) => Err(Box::new(error)),
        other => Err(format!("unexpected project create response: {other:?}").into()),
    }
}

fn apply_commands(
    service: &HostService,
    project_id: &ProjectId,
    base_revision_id: &RevisionId,
    key: &str,
    commands: Vec<CompositionCommand>,
) -> Result<CommandResult, CoreError> {
    let response = service.handle(HostRequest::ApplyCommands(ApplyCommandsRequest {
        project_id: project_id.clone(),
        base_revision_id: base_revision_id.clone(),
        idempotency_key: key.to_owned(),
        commands,
        actor: "test".to_owned(),
    }));
    match response {
        HostResponse::CommandsApplied(result) => Ok(result),
        HostResponse::Error(error) => Err(error),
        other => panic!("unexpected commands response: {other:?}"),
    }
}

fn add_scene(
    service: &HostService,
    project_id: &ProjectId,
    base_revision_id: &RevisionId,
    key: &str,
) -> Result<RevisionId, CoreError> {
    apply_commands(
        service,
        project_id,
        base_revision_id,
        key,
        vec![CompositionCommand::AddScene {
            scene_id: SceneId::new("scene-1").expect("scene"),
            duration: RationalTime::new(1, 1, 1).expect("time"),
        }],
    )
    .map(|result| result.revision_id)
}

fn get_component(
    service: &HostService,
    pack_id: &PackId,
    version: &str,
) -> RegisteredComponentPack {
    match service.handle(HostRequest::GetComponentPack {
        pack_id: pack_id.clone(),
        version: version.to_owned(),
    }) {
        HostResponse::ComponentPack(Some(pack)) => pack,
        other => panic!("unexpected component pack response: {other:?}"),
    }
}

#[test]
fn trusted_component_pack_registration_is_immutable_and_listed() {
    let workspace = TestDir::new("component-pack-register").expect("temp dir");
    let service = service(&workspace);
    let manifest = manifest();
    let manifest_path = write_manifest(&workspace, "component-pack.json", &manifest);
    let review_ref = "review:pack-card@1.0.0";
    let untrusted = register_pack(
        &service,
        &manifest_path,
        review_ref,
        Path::new("C:/untrusted/autov-approve.exe"),
    )
    .expect_err("untrusted registration must fail");
    assert_eq!(untrusted.code, ErrorCode::AuthorizationRequired);

    let registered = register_pack(
        &service,
        &manifest_path,
        review_ref,
        &std::env::current_exe().expect("current executable"),
    )
    .expect("trusted registration succeeds");
    assert_eq!(registered.manifest, manifest);
    assert_eq!(
        registered.content_hash,
        manifest.content_hash().expect("manifest hash")
    );
    assert_eq!(registered.review_ref, review_ref);
    assert_eq!(
        get_component(&service, &manifest.pack_id, &manifest.version),
        registered
    );

    let repeated = register_pack(
        &service,
        &manifest_path,
        review_ref,
        &std::env::current_exe().expect("current executable"),
    )
    .expect("identical re-registration is idempotent");
    assert_eq!(repeated.registered_at_ms, registered.registered_at_ms);

    let mut changed = manifest;
    changed.license.notice = Some("Changed without a version bump".to_owned());
    let changed_path = write_manifest(&workspace, "component-pack-changed.json", &changed);
    let conflict = register_pack(
        &service,
        &changed_path,
        "review:pack-card@1.0.0:changed",
        &std::env::current_exe().expect("current executable"),
    )
    .expect_err("same version with different content must fail");
    assert_eq!(conflict.code, ErrorCode::AlreadyExists);

    match service.handle(HostRequest::ListComponentPacks) {
        HostResponse::ComponentPacks(packs) => {
            assert_eq!(packs.len(), 1);
            assert_eq!(packs[0], registered);
        }
        other => panic!("unexpected component pack list response: {other:?}"),
    }
}

#[test]
fn instantiate_component_validates_registered_pack_slots_and_assets() {
    let workspace = TestDir::new("component-pack-instantiate").expect("temp dir");
    let service = service(&workspace);
    let manifest = manifest();
    let manifest_path = write_manifest(&workspace, "component-pack.json", &manifest);
    register_pack(
        &service,
        &manifest_path,
        "review:pack-card@1.0.0",
        &std::env::current_exe().expect("current executable"),
    )
    .expect("pack registered");
    let (project_id, initial_revision) = create_project(&service).expect("project created");
    let scene_revision =
        add_scene(&service, &project_id, &initial_revision, "scene").expect("scene");

    let mut invalid_instance = build_component_instance(
        &manifest,
        SceneId::new("scene-1").expect("scene"),
        ComponentInstanceId::new("component-invalid").expect("instance"),
        "card",
        valid_values(),
        None,
    )
    .expect("valid instance before removing required slot");
    invalid_instance.slot_values.remove("headline");
    let error = apply_commands(
        &service,
        &project_id,
        &scene_revision,
        "invalid-slot",
        vec![CompositionCommand::InstantiateComponent {
            instance: invalid_instance,
        }],
    )
    .expect_err("registered pack with invalid slots must be rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("missing_required_slot")
    );

    let mut unregistered_manifest = manifest.clone();
    unregistered_manifest.version = "2.0.0".to_owned();
    let unregistered_instance = build_component_instance(
        &unregistered_manifest,
        SceneId::new("scene-1").expect("scene"),
        ComponentInstanceId::new("component-unregistered").expect("instance"),
        "card",
        valid_values(),
        None,
    )
    .expect("instance for unregistered pack");
    let error = apply_commands(
        &service,
        &project_id,
        &scene_revision,
        "unregistered-pack",
        vec![CompositionCommand::InstantiateComponent {
            instance: unregistered_instance,
        }],
    )
    .expect_err("unregistered pack must be rejected");
    assert_eq!(error.code, ErrorCode::MissingInput);
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_pack_not_registered")
    );

    let dataset = Asset {
        asset_id: AssetId::new("dataset-1").expect("asset"),
        content_hash: ContentHash::from_bytes(b"dataset-snapshot"),
        media_type: "application/json".to_owned(),
        byte_len: 16,
        original_name: Some("snapshot.json".to_owned()),
        rights: RightsRecord::default(),
        created_at_ms: 1_000,
        kind: AssetKind::DatasetAsset,
    };
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database()).expect("sqlite");
        uow.transaction(&mut |repositories| repositories.content().insert_asset(&dataset))
            .expect("seed dataset asset");
    }
    let data_ref = AssetRef {
        asset_id: dataset.asset_id.clone(),
        content_hash: dataset.content_hash.clone(),
    };
    let mut slot_values = valid_values();
    slot_values.insert(
        "dataset".to_owned(),
        ComponentSlotValue::Asset {
            asset: data_ref.clone(),
        },
    );
    let instance = build_component_instance(
        &manifest,
        SceneId::new("scene-1").expect("scene"),
        ComponentInstanceId::new("component-1").expect("instance"),
        "card",
        slot_values,
        Some(data_ref),
    )
    .expect("valid component instance");
    let applied = apply_commands(
        &service,
        &project_id,
        &scene_revision,
        "valid-component",
        vec![CompositionCommand::InstantiateComponent {
            instance: instance.clone(),
        }],
    )
    .expect("registered pack instantiation succeeds");
    let revision = match service.handle(HostRequest::RevisionGet {
        revision_id: applied.revision_id.clone(),
    }) {
        HostResponse::Revision(Some(revision)) => revision,
        other => panic!("unexpected revision response: {other:?}"),
    };
    assert_eq!(revision.composition.components, vec![instance]);

    let detail = match service.handle(HostRequest::GetAsset {
        asset_id: dataset.asset_id,
    }) {
        HostResponse::Asset(Some(detail)) => detail,
        other => panic!("unexpected asset response: {other:?}"),
    };
    assert!(detail
        .usages
        .iter()
        .any(|usage| usage.purpose == "component_data"));
    assert!(detail
        .usages
        .iter()
        .any(|usage| usage.purpose == "component_slot"));

    let source = Asset {
        asset_id: AssetId::new("source-1").expect("asset"),
        content_hash: ContentHash::from_bytes(b"source-media"),
        media_type: "image/png".to_owned(),
        byte_len: 12,
        original_name: Some("source.png".to_owned()),
        rights: RightsRecord::default(),
        created_at_ms: 1_000,
        kind: AssetKind::SourceAsset,
    };
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database()).expect("sqlite");
        uow.transaction(&mut |repositories| repositories.content().insert_asset(&source))
            .expect("seed source asset");
    }
    let wrong_data_instance = build_component_instance(
        &manifest,
        SceneId::new("scene-1").expect("scene"),
        ComponentInstanceId::new("component-wrong-data").expect("instance"),
        "card",
        valid_values(),
        Some(AssetRef {
            asset_id: source.asset_id,
            content_hash: source.content_hash,
        }),
    )
    .expect("structurally valid instance with a non-dataset data_ref");
    let error = apply_commands(
        &service,
        &project_id,
        &applied.revision_id,
        "wrong-data-kind",
        vec![CompositionCommand::InstantiateComponent {
            instance: wrong_data_instance,
        }],
    )
    .expect_err("data_ref must reference a dataset snapshot");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(error.stage.as_deref(), Some("component.assets"));
    let project = match service.handle(HostRequest::ProjectGet {
        project_id: project_id.clone(),
    }) {
        HostResponse::Project(Some(project)) => project,
        other => panic!("unexpected project response: {other:?}"),
    };
    assert_eq!(project.head_revision_id, applied.revision_id);
}

#[test]
fn project_initial_composition_requires_registered_component_packs() {
    let workspace = TestDir::new("component-pack-initial").expect("temp dir");
    let service = service(&workspace);
    let manifest = manifest();
    let scene_id = SceneId::new("scene-1").expect("scene");
    let mut composition =
        Composition::empty(Canvas::new(640, 360, Color::opaque(0, 0, 0)).expect("canvas"))
            .expect("composition");
    composition.scenes.push(Scene {
        id: scene_id.clone(),
        duration: DurationSpec::fixed(RationalTime::new(1, 1, 1).expect("time")).expect("duration"),
        layers: Vec::new(),
        animations: Vec::new(),
    });
    composition.primary_scene_track.placement = PlacementMode::Sequential {
        ordered_refs: vec![scene_id.clone()],
        constraints: Vec::new(),
    };
    composition.components.push(
        build_component_instance(
            &manifest,
            scene_id,
            ComponentInstanceId::new("component-1").expect("instance"),
            "card",
            valid_values(),
            None,
        )
        .expect("component instance"),
    );
    let request = || {
        HostRequest::ProjectCreate(Box::new(CreateProjectRequest {
            workspace_id: WorkspaceId::default_workspace().expect("workspace"),
            project_id: Some(ProjectId::new("project-initial-component").expect("project")),
            name: "Initial component".to_owned(),
            goal: VideoGoalSpec::new("Initial component"),
            initial_composition: Some(composition.clone()),
            actor: "test".to_owned(),
        }))
    };
    let error = match service.handle(request()) {
        HostResponse::Error(error) => error,
        other => panic!("unexpected project create response: {other:?}"),
    };
    assert_eq!(error.code, ErrorCode::MissingInput);
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_pack_not_registered")
    );
    match service.handle(HostRequest::ProjectGet {
        project_id: ProjectId::new("project-initial-component").expect("project"),
    }) {
        HostResponse::Project(None) => {}
        other => panic!("failed project creation must not persist: {other:?}"),
    }

    let manifest_path = write_manifest(&workspace, "component-pack.json", &manifest);
    register_pack(
        &service,
        &manifest_path,
        "review:pack-card@1.0.0",
        &std::env::current_exe().expect("current executable"),
    )
    .expect("pack registered");
    match service.handle(request()) {
        HostResponse::ProjectCreated(created) => {
            assert_eq!(created.initial_revision.composition.components.len(), 1);
        }
        other => panic!("unexpected project create response after registration: {other:?}"),
    }
}

#[test]
fn production_plan_expands_registered_component_pack() {
    let workspace = TestDir::new("component-pack-plan").expect("temp dir");
    let service = service(&workspace);
    let manifest = manifest();
    let manifest_path = write_manifest(&workspace, "component-pack.json", &manifest);
    register_pack(
        &service,
        &manifest_path,
        "review:pack-card@1.0.0",
        &std::env::current_exe().expect("current executable"),
    )
    .expect("pack registered");
    let (project_id, initial_revision) = create_project(&service).expect("project created");
    let scene_id = SceneId::new("scene-1").expect("scene");
    let scene_revision = apply_commands(
        &service,
        &project_id,
        &initial_revision,
        "scene",
        vec![
            CompositionCommand::AddScene {
                scene_id: scene_id.clone(),
                duration: RationalTime::new(1, 1, 1).expect("time"),
            },
            CompositionCommand::SetPrimaryPlacement {
                placement: PlacementMode::Sequential {
                    ordered_refs: vec![scene_id.clone()],
                    constraints: Vec::new(),
                },
            },
        ],
    )
    .expect("scene placed")
    .revision_id;
    let instance = build_component_instance(
        &manifest,
        scene_id,
        ComponentInstanceId::new("component-plan").expect("instance"),
        "card",
        valid_values(),
        None,
    )
    .expect("component instance");
    let applied = apply_commands(
        &service,
        &project_id,
        &scene_revision,
        "plan-component",
        vec![CompositionCommand::InstantiateComponent { instance }],
    )
    .expect("component instantiated");
    let plan = match service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id,
            revision_id: Some(applied.revision_id),
            fps: Fps::new(30, 1).expect("fps"),
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,
        },
    )) {
        HostResponse::Plan(plan) => plan,
        other => panic!("unexpected production plan response: {other:?}"),
    };
    let render_spec = plan
        .contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::RenderScene2D { spec } => Some(spec.as_ref()),
            _ => None,
        })
        .expect("render node");
    assert!(render_spec.composition.components.is_empty());
    assert_eq!(render_spec.composition.scenes[0].layers.len(), 3);
    assert_eq!(
        plan.contract
            .input_asset_hashes
            .get("component-pack:pack-card@1.0.0"),
        Some(&manifest.content_hash().expect("pack hash"))
    );
}

fn project_head(service: &HostService, project_id: &ProjectId) -> RevisionId {
    match service.handle(HostRequest::ProjectGet {
        project_id: project_id.clone(),
    }) {
        HostResponse::Project(Some(project)) => project.head_revision_id,
        other => panic!("unexpected project response: {other:?}"),
    }
}

#[test]
fn component_slot_updates_validate_pack_and_respect_manual_locks() {
    let workspace = TestDir::new("component-slot-update").expect("temp dir");
    let service = service(&workspace);
    let manifest = manifest();
    let manifest_path = write_manifest(&workspace, "component-pack.json", &manifest);
    register_pack(
        &service,
        &manifest_path,
        "review:pack-card@1.0.0",
        &std::env::current_exe().expect("current executable"),
    )
    .expect("pack registered");
    let (project_id, initial_revision) = create_project(&service).expect("project created");
    let scene_id = SceneId::new("scene-1").expect("scene");
    let instance_id = ComponentInstanceId::new("component-1").expect("instance");
    let instance = build_component_instance(
        &manifest,
        scene_id.clone(),
        instance_id.clone(),
        "card",
        valid_values(),
        None,
    )
    .expect("component instance");
    let applied = apply_commands(
        &service,
        &project_id,
        &initial_revision,
        "instantiate-and-edit",
        vec![
            CompositionCommand::AddScene {
                scene_id: scene_id.clone(),
                duration: RationalTime::new(1, 1, 1).expect("time"),
            },
            CompositionCommand::SetPrimaryPlacement {
                placement: PlacementMode::Sequential {
                    ordered_refs: vec![scene_id.clone()],
                    constraints: Vec::new(),
                },
            },
            CompositionCommand::InstantiateComponent {
                instance: instance.clone(),
            },
            CompositionCommand::SetComponentSlot {
                instance_id: instance_id.clone(),
                slot_name: "title".to_owned(),
                value: ComponentSlotValue::Text {
                    text: "Edited title".to_owned(),
                },
            },
        ],
    )
    .expect("batch instantiates and edits a component");
    let revision = match service.handle(HostRequest::RevisionGet {
        revision_id: applied.revision_id.clone(),
    }) {
        HostResponse::Revision(Some(revision)) => revision,
        other => panic!("unexpected revision response: {other:?}"),
    };
    assert_eq!(
        revision.composition.components[0].slot_values.get("title"),
        Some(&ComponentSlotValue::Text {
            text: "Edited title".to_owned(),
        })
    );

    let plan = match service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id: project_id.clone(),
            revision_id: Some(applied.revision_id.clone()),
            fps: Fps::new(30, 1).expect("fps"),
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,
        },
    )) {
        HostResponse::Plan(plan) => plan,
        other => panic!("unexpected production plan response: {other:?}"),
    };
    let render_spec = plan
        .contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::RenderScene2D { spec } => Some(spec.as_ref()),
            _ => None,
        })
        .expect("render node");
    assert!(render_spec.composition.scenes[0]
        .layers
        .iter()
        .any(|layer| matches!(
            &layer.content,
            autov_contracts::composition::LayerContent::Text(text)
                if text.text == "Edited title"
        )));

    let unknown_slot = apply_commands(
        &service,
        &project_id,
        &applied.revision_id,
        "unknown-slot",
        vec![CompositionCommand::SetComponentSlot {
            instance_id: instance_id.clone(),
            slot_name: "missing".to_owned(),
            value: ComponentSlotValue::Text {
                text: "x".to_owned(),
            },
        }],
    )
    .expect_err("unknown component slot must fail");
    assert_eq!(unknown_slot.code, ErrorCode::ValidationFailed);
    assert_eq!(unknown_slot.stage.as_deref(), Some("component.pack"));
    assert_eq!(
        unknown_slot
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("unknown_slot")
    );
    assert_eq!(project_head(&service, &project_id), applied.revision_id);

    let wrong_type = apply_commands(
        &service,
        &project_id,
        &applied.revision_id,
        "wrong-slot-type",
        vec![CompositionCommand::SetComponentSlot {
            instance_id: instance_id.clone(),
            slot_name: "count".to_owned(),
            value: ComponentSlotValue::Text {
                text: "not a number".to_owned(),
            },
        }],
    )
    .expect_err("slot type mismatch must fail");
    assert_eq!(
        wrong_type
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("slot_type_mismatch")
    );

    let out_of_range = apply_commands(
        &service,
        &project_id,
        &applied.revision_id,
        "slot-range",
        vec![CompositionCommand::SetComponentSlot {
            instance_id: instance_id.clone(),
            slot_name: "count".to_owned(),
            value: ComponentSlotValue::Number { value: 99.0 },
        }],
    )
    .expect_err("slot range must be enforced");
    assert_eq!(
        out_of_range
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("slot_number_out_of_range")
    );
    assert_eq!(project_head(&service, &project_id), applied.revision_id);

    let unknown_lock_slot = ManualLock {
        scene_id: scene_id.clone(),
        layer_id: None,
        component_instance_id: Some(instance_id.clone()),
        slot_name: Some("missing".to_owned()),
        subobject_id: None,
        override_property: None,
        property: LockedProperty::ComponentSlot,
    };
    let lock_error = apply_commands(
        &service,
        &project_id,
        &applied.revision_id,
        "unknown-lock-slot",
        vec![CompositionCommand::AddManualLock {
            lock: unknown_lock_slot,
        }],
    )
    .expect_err("lock for unknown slot must fail");
    assert_eq!(
        lock_error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("unknown_slot")
    );
    assert_eq!(project_head(&service, &project_id), applied.revision_id);

    let title_lock = ManualLock {
        scene_id: scene_id.clone(),
        layer_id: None,
        component_instance_id: Some(instance_id.clone()),
        slot_name: Some("title".to_owned()),
        subobject_id: None,
        override_property: None,
        property: LockedProperty::ComponentSlot,
    };
    let locked = apply_commands(
        &service,
        &project_id,
        &applied.revision_id,
        "lock-title",
        vec![CompositionCommand::AddManualLock {
            lock: title_lock.clone(),
        }],
    )
    .expect("valid slot lock");
    let blocked = apply_commands(
        &service,
        &project_id,
        &locked.revision_id,
        "blocked-slot",
        vec![CompositionCommand::SetComponentSlot {
            instance_id: instance_id.clone(),
            slot_name: "title".to_owned(),
            value: ComponentSlotValue::Text {
                text: "Blocked".to_owned(),
            },
        }],
    )
    .expect_err("locked slot update must fail");
    assert_eq!(
        blocked
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_slot_locked")
    );
    assert_eq!(project_head(&service, &project_id), locked.revision_id);

    let unlocked = apply_commands(
        &service,
        &project_id,
        &locked.revision_id,
        "unlock-title",
        vec![CompositionCommand::RemoveManualLock { lock: title_lock }],
    )
    .expect("unlock title");
    let updated = apply_commands(
        &service,
        &project_id,
        &unlocked.revision_id,
        "update-unlocked-title",
        vec![CompositionCommand::SetComponentSlot {
            instance_id: instance_id.clone(),
            slot_name: "title".to_owned(),
            value: ComponentSlotValue::Text {
                text: "New title".to_owned(),
            },
        }],
    )
    .expect("unlocked slot update");

    let dataset = Asset {
        asset_id: AssetId::new("dataset-1").expect("asset"),
        content_hash: ContentHash::from_bytes(b"dataset-snapshot"),
        media_type: "application/json".to_owned(),
        byte_len: 16,
        original_name: Some("snapshot.json".to_owned()),
        rights: RightsRecord::default(),
        created_at_ms: 1_000,
        kind: AssetKind::DatasetAsset,
    };
    let source = Asset {
        asset_id: AssetId::new("source-1").expect("asset"),
        content_hash: ContentHash::from_bytes(b"source-media"),
        media_type: "image/png".to_owned(),
        byte_len: 12,
        original_name: Some("source.png".to_owned()),
        rights: RightsRecord::default(),
        created_at_ms: 1_000,
        kind: AssetKind::SourceAsset,
    };
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database()).expect("sqlite");
        uow.transaction(&mut |repositories| {
            repositories.content().insert_asset(&dataset)?;
            repositories.content().insert_asset(&source)
        })
        .expect("seed assets");
    }
    let data_lock = ManualLock {
        scene_id: scene_id.clone(),
        layer_id: None,
        component_instance_id: Some(instance_id.clone()),
        slot_name: None,
        subobject_id: None,
        override_property: None,
        property: LockedProperty::ComponentData,
    };
    let data_locked = apply_commands(
        &service,
        &project_id,
        &updated.revision_id,
        "lock-data",
        vec![CompositionCommand::AddManualLock {
            lock: data_lock.clone(),
        }],
    )
    .expect("data lock");
    let dataset_ref = AssetRef {
        asset_id: dataset.asset_id.clone(),
        content_hash: dataset.content_hash.clone(),
    };
    let blocked_data = apply_commands(
        &service,
        &project_id,
        &data_locked.revision_id,
        "blocked-data",
        vec![CompositionCommand::SetComponentDataRef {
            instance_id: instance_id.clone(),
            data_ref: Some(dataset_ref.clone()),
        }],
    )
    .expect_err("locked data ref update must fail");
    assert_eq!(
        blocked_data
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_data_locked")
    );

    let data_unlocked = apply_commands(
        &service,
        &project_id,
        &data_locked.revision_id,
        "unlock-data",
        vec![CompositionCommand::RemoveManualLock { lock: data_lock }],
    )
    .expect("unlock data");
    let data_set = apply_commands(
        &service,
        &project_id,
        &data_unlocked.revision_id,
        "set-data",
        vec![CompositionCommand::SetComponentDataRef {
            instance_id: instance_id.clone(),
            data_ref: Some(dataset_ref),
        }],
    )
    .expect("set dataset ref");
    let data_revision = match service.handle(HostRequest::RevisionGet {
        revision_id: data_set.revision_id.clone(),
    }) {
        HostResponse::Revision(Some(revision)) => revision,
        other => panic!("unexpected revision response: {other:?}"),
    };
    assert!(data_revision.composition.components[0].data_ref.is_some());

    let wrong_kind = apply_commands(
        &service,
        &project_id,
        &data_set.revision_id,
        "wrong-data-kind",
        vec![CompositionCommand::SetComponentDataRef {
            instance_id,
            data_ref: Some(AssetRef {
                asset_id: source.asset_id,
                content_hash: source.content_hash,
            }),
        }],
    )
    .expect_err("data_ref must reference a dataset asset");
    assert_eq!(wrong_kind.code, ErrorCode::ValidationFailed);
    assert_eq!(wrong_kind.stage.as_deref(), Some("component.assets"));
    assert_eq!(project_head(&service, &project_id), data_set.revision_id);
}

fn dataset_snapshot() -> DatasetSnapshot {
    DatasetSnapshot {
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
            serde_json::json!({ "product_id": "p1", "price": 10.0 }),
            serde_json::json!({ "product_id": "p2", "price": 20.0 }),
        ],
    }
}

fn style_intent_manifest() -> ComponentPackManifest {
    let mut manifest = manifest();
    let component = &mut manifest.components[0];
    if let Some(editability) = &mut component.editability {
        editability.operations.extend([
            ComponentEditOperation::SetStyleOverride,
            ComponentEditOperation::SetAnimationIntent,
        ]);
    }
    component.styles = vec![ComponentStyleDefinition {
        style_id: "dark".to_owned(),
        overrides: BTreeMap::from([
            (
                "background".to_owned(),
                ComponentStyleOverride {
                    color: Some(Color::opaque(1, 2, 3)),
                    opacity: None,
                },
            ),
            (
                "title".to_owned(),
                ComponentStyleOverride {
                    color: Some(Color::opaque(4, 5, 6)),
                    opacity: None,
                },
            ),
        ]),
    }];
    component.animation_intents = vec![ComponentAnimationIntentDefinition {
        intent_id: "slide".to_owned(),
        animations: vec![ComponentAnimationTemplate {
            target_subobject: "background".to_owned(),
            property: AnimationProperty::X,
            keyframes: vec![
                ComponentKeyframe {
                    time: RationalTime::new(0, 1, 1).expect("time"),
                    value: TemplateNumber::Literal { value: 0.0 },
                },
                ComponentKeyframe {
                    time: RationalTime::new(1, 1, 1).expect("time"),
                    value: TemplateNumber::Literal { value: 20.0 },
                },
            ],
        }],
    }];
    manifest
}

fn dataset_manifest() -> ComponentPackManifest {
    let mut manifest = manifest();
    manifest.components[0]
        .stable_subobjects
        .push("bar".to_owned());
    manifest.components[0].template.dataset = Some(ComponentDatasetTemplate::BarChart(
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
    manifest
}

fn insert_dataset_asset(
    workspace: &TestDir,
    hash: &ContentHash,
    byte_len: u64,
) -> Result<AssetRef, Box<dyn std::error::Error>> {
    let asset = Asset {
        asset_id: AssetId::new("dataset-1")?,
        content_hash: hash.clone(),
        media_type: "application/json".to_owned(),
        byte_len,
        original_name: Some("inventory.snapshot.json".to_owned()),
        rights: RightsRecord::default(),
        created_at_ms: 1_000,
        kind: AssetKind::DatasetAsset,
    };
    let representation = Representation {
        representation_id: "dataset-1-original".to_owned(),
        asset_id: asset.asset_id.clone(),
        artifact_id: None,
        content_hash: hash.clone(),
        purpose: "original".to_owned(),
        media_type: "application/json".to_owned(),
        created_at_ms: 1_001,
        representation_kind: RepresentationKind::Original,
    };
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    uow.transaction(&mut |repositories| {
        repositories.content().insert_asset(&asset)?;
        repositories
            .content()
            .insert_representation(&representation)
    })?;
    Ok(AssetRef {
        asset_id: asset.asset_id,
        content_hash: hash.clone(),
    })
}

fn setup_dataset_project(
    workspace: &TestDir,
    snapshot_bytes: &[u8],
    write_blob: bool,
) -> Result<(HostService, ProjectId, RevisionId, ContentHash), Box<dyn std::error::Error>> {
    let service = service(workspace);
    let manifest = dataset_manifest();
    let manifest_path = write_manifest(workspace, "component-pack-dataset.json", &manifest);
    register_pack(
        &service,
        &manifest_path,
        "review:pack-card@1.0.0",
        &std::env::current_exe()?,
    )
    .expect("dataset pack registered");
    let (project_id, initial_revision) = create_project(&service)?;
    let hash = ContentHash::from_bytes(snapshot_bytes);
    if write_blob {
        let source = workspace.path.join("dataset-snapshot.json");
        std::fs::write(&source, snapshot_bytes)?;
        let mut blobs = FileBlobStore::open(workspace.path.join(".autov"))?;
        blobs.put_file(&source)?;
    }
    let data_ref = insert_dataset_asset(
        workspace,
        &hash,
        u64::try_from(snapshot_bytes.len()).unwrap_or(u64::MAX),
    )?;
    let scene_id = SceneId::new("scene-1")?;
    let instance = build_component_instance(
        &manifest,
        scene_id.clone(),
        ComponentInstanceId::new("component-1")?,
        "card",
        valid_values(),
        Some(data_ref),
    )?;
    let applied = apply_commands(
        &service,
        &project_id,
        &initial_revision,
        "instantiate-dataset",
        vec![
            CompositionCommand::AddScene {
                scene_id: scene_id.clone(),
                duration: RationalTime::new(1, 1, 1).expect("time"),
            },
            CompositionCommand::SetPrimaryPlacement {
                placement: PlacementMode::Sequential {
                    ordered_refs: vec![scene_id],
                    constraints: Vec::new(),
                },
            },
            CompositionCommand::InstantiateComponent { instance },
        ],
    )?;
    Ok((service, project_id, applied.revision_id, hash))
}

fn setup_component_project(
    workspace: &TestDir,
    manifest: &ComponentPackManifest,
) -> Result<(HostService, ProjectId, RevisionId), Box<dyn std::error::Error>> {
    let service = service(workspace);
    let manifest_path = write_manifest(workspace, "component-pack.json", manifest);
    register_pack(
        &service,
        &manifest_path,
        "review:pack-card@1.0.0",
        &std::env::current_exe()?,
    )
    .expect("component pack registered");
    let (project_id, initial_revision) = create_project(&service)?;
    let scene_id = SceneId::new("scene-1")?;
    let instance = build_component_instance(
        manifest,
        scene_id.clone(),
        ComponentInstanceId::new("component-1")?,
        "card",
        valid_values(),
        None,
    )?;
    let applied = apply_commands(
        &service,
        &project_id,
        &initial_revision,
        "instantiate-component",
        vec![
            CompositionCommand::AddScene {
                scene_id: scene_id.clone(),
                duration: RationalTime::new(1, 1, 1).expect("time"),
            },
            CompositionCommand::SetPrimaryPlacement {
                placement: PlacementMode::Sequential {
                    ordered_refs: vec![scene_id],
                    constraints: Vec::new(),
                },
            },
            CompositionCommand::InstantiateComponent { instance },
        ],
    )?;
    Ok((service, project_id, applied.revision_id))
}

#[test]
fn production_plan_expands_dataset_rows_and_records_snapshot_dependency(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("component-dataset-plan")?;
    let snapshot = dataset_snapshot();
    let snapshot_bytes = serde_json::to_vec(&snapshot)?;
    let (service, project_id, revision_id, dataset_hash) =
        setup_dataset_project(&workspace, &snapshot_bytes, true)?;
    let plan = match service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id,
            revision_id: Some(revision_id),
            fps: Fps::new(30, 1)?,
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,
        },
    )) {
        HostResponse::Plan(plan) => plan,
        other => panic!("unexpected production plan response: {other:?}"),
    };
    let render_spec = plan
        .contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::RenderScene2D { spec } => Some(spec.as_ref()),
            _ => None,
        })
        .expect("render node");
    assert!(render_spec.composition.components.is_empty());
    let bar_color = Color::opaque(80, 160, 240);
    assert_eq!(
        render_spec.composition.scenes[0]
            .layers
            .iter()
            .filter(|layer| matches!(
                &layer.content,
                autov_contracts::composition::LayerContent::Rect(rect)
                    if rect.color == bar_color
            ))
            .count(),
        2
    );
    assert_eq!(
        plan.contract.input_asset_hashes.get(&format!(
            "component-dataset:dataset-1@{}",
            dataset_hash.as_str()
        )),
        Some(&dataset_hash)
    );
    assert!(plan
        .contract
        .input_asset_hashes
        .contains_key("component-pack:pack-card@1.0.0"));
    Ok(())
}

#[test]
fn production_plan_rejects_missing_dataset_snapshot_blob() -> Result<(), Box<dyn std::error::Error>>
{
    let workspace = TestDir::new("component-dataset-missing-blob")?;
    let snapshot = dataset_snapshot();
    let snapshot_bytes = serde_json::to_vec(&snapshot)?;
    let (service, project_id, revision_id, _) =
        setup_dataset_project(&workspace, &snapshot_bytes, false)?;
    let response = service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id,
            revision_id: Some(revision_id),
            fps: Fps::new(30, 1)?,
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,
        },
    ));
    match response {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::BlobMissing),
        other => panic!("missing dataset blob must fail, got {other:?}"),
    }
    Ok(())
}

#[test]
fn preview_and_detach_component_preserve_old_revision_and_remove_parameterization(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("component-detach")?;
    let snapshot = dataset_snapshot();
    let snapshot_bytes = serde_json::to_vec(&snapshot)?;
    let (service, project_id, revision_id, _) =
        setup_dataset_project(&workspace, &snapshot_bytes, true)?;
    let instance_id = ComponentInstanceId::new("component-1")?;
    let preview = match service.handle(HostRequest::PreviewComponentDetach(
        PreviewComponentDetachRequest {
            revision_id: revision_id.clone(),
            instance_id: instance_id.clone(),
        },
    )) {
        HostResponse::ComponentDetachPreview(preview) => preview,
        other => panic!("unexpected component detach preview response: {other:?}"),
    };
    assert_eq!(preview.layers.len(), 5);
    assert!(preview
        .losses
        .iter()
        .any(|loss| loss.kind == ComponentDetachLossKind::DatasetBinding));
    assert!(!preview.losses.is_empty());

    let detached = apply_commands(
        &service,
        &project_id,
        &revision_id,
        "detach-component",
        vec![CompositionCommand::DetachComponent {
            instance_id: instance_id.clone(),
            preview_hash: preview.preview_hash.clone(),
        }],
    )?;
    let revision = match service.handle(HostRequest::RevisionGet {
        revision_id: detached.revision_id.clone(),
    }) {
        HostResponse::Revision(Some(revision)) => revision,
        other => panic!("unexpected detached revision response: {other:?}"),
    };
    assert!(revision.composition.components.is_empty());
    assert_eq!(
        revision.composition.scenes[0]
            .layers
            .iter()
            .filter(|layer| layer.id.as_str().starts_with("component-row-"))
            .count(),
        2
    );
    assert!(revision.composition.manual_locks.is_empty());

    let old_revision = match service.handle(HostRequest::RevisionGet {
        revision_id: revision_id.clone(),
    }) {
        HostResponse::Revision(Some(revision)) => revision,
        other => panic!("unexpected old revision response: {other:?}"),
    };
    assert_eq!(old_revision.composition.components.len(), 1);
    assert!(old_revision.composition.components[0].data_ref.is_some());

    let adopt = service.handle(HostRequest::AdoptPreparedArtifacts(
        AdoptPreparedArtifactsRequest {
            project_id: project_id.clone(),
            base_revision_id: revision_id.clone(),
            idempotency_key: "detach-adopt".to_owned(),
            artifacts: Vec::new(),
            commands: vec![CompositionCommand::DetachComponent {
                instance_id: instance_id.clone(),
                preview_hash: preview.preview_hash.clone(),
            }],
            actor: "test".to_owned(),
        },
    ));
    match adopt {
        HostResponse::Error(error) => {
            assert_eq!(error.code, ErrorCode::ValidationFailed);
            assert_eq!(
                error
                    .details
                    .as_ref()
                    .and_then(|details| details.get("reason"))
                    .and_then(|reason| reason.as_str()),
                Some("detach_requires_apply_commands")
            );
        }
        other => panic!("detach through adoption must be rejected: {other:?}"),
    }

    let old_plan = service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id,
            revision_id: Some(revision_id),
            fps: Fps::new(30, 1)?,
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,
        },
    ));
    match old_plan {
        HostResponse::Plan(_) => {}
        other => panic!("old component revision must remain expandable: {other:?}"),
    }
    Ok(())
}

#[test]
fn component_overrides_compile_and_conflict_with_slot_updates_and_locks(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("component-overrides")?;
    let manifest = manifest();
    let (service, project_id, revision_id) = setup_component_project(&workspace, &manifest)?;
    let instance_id = ComponentInstanceId::new("component-1")?;
    let overridden = apply_commands(
        &service,
        &project_id,
        &revision_id,
        "override-title",
        vec![
            CompositionCommand::SetComponentOverride {
                instance_id: instance_id.clone(),
                subobject_id: "title".to_owned(),
                property: ComponentOverrideProperty::Text,
                value: ComponentOverrideValue::Text {
                    text: "Manual title".to_owned(),
                },
            },
            CompositionCommand::SetComponentOverride {
                instance_id: instance_id.clone(),
                subobject_id: "title".to_owned(),
                property: ComponentOverrideProperty::Opacity,
                value: ComponentOverrideValue::Opacity { opacity: 0.7 },
            },
        ],
    )?;
    let plan = match service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id: project_id.clone(),
            revision_id: Some(overridden.revision_id.clone()),
            fps: Fps::new(30, 1)?,
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,
        },
    )) {
        HostResponse::Plan(plan) => plan,
        other => panic!("unexpected production plan response: {other:?}"),
    };
    let render_spec = plan
        .contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::RenderScene2D { spec } => Some(spec.as_ref()),
            _ => None,
        })
        .expect("render node");
    let title = render_spec.composition.scenes[0]
        .layers
        .iter()
        .find(|layer| {
            matches!(
                &layer.content,
                autov_contracts::composition::LayerContent::Text(text)
                    if text.text == "Manual title"
            )
        })
        .expect("overridden title layer");
    assert_eq!(title.opacity, 0.7);

    let slot_conflict = apply_commands(
        &service,
        &project_id,
        &overridden.revision_id,
        "slot-conflict",
        vec![CompositionCommand::SetComponentSlot {
            instance_id: instance_id.clone(),
            slot_name: "title".to_owned(),
            value: ComponentSlotValue::Text {
                text: "Slot title".to_owned(),
            },
        }],
    )
    .expect_err("slot update must not mask a manual override");
    assert_eq!(slot_conflict.code, ErrorCode::ValidationFailed);
    assert_eq!(slot_conflict.stage.as_deref(), Some("component.edit"));
    assert_eq!(
        slot_conflict
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_slot_overridden")
    );
    assert_eq!(project_head(&service, &project_id), overridden.revision_id);

    let lock = ManualLock {
        scene_id: SceneId::new("scene-1")?,
        layer_id: None,
        component_instance_id: Some(instance_id.clone()),
        slot_name: Some("title".to_owned()),
        subobject_id: None,
        override_property: None,
        property: LockedProperty::ComponentSlot,
    };
    let lock_conflict = apply_commands(
        &service,
        &project_id,
        &overridden.revision_id,
        "lock-overridden-slot",
        vec![CompositionCommand::AddManualLock { lock: lock.clone() }],
    )
    .expect_err("locking a slot that drives an override must fail");
    assert_eq!(lock_conflict.code, ErrorCode::ValidationFailed);
    assert_eq!(
        lock_conflict
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_override_locked_slot")
    );
    assert_eq!(project_head(&service, &project_id), overridden.revision_id);

    let cleared = apply_commands(
        &service,
        &project_id,
        &overridden.revision_id,
        "clear-title-override",
        vec![CompositionCommand::ClearComponentOverride {
            instance_id: instance_id.clone(),
            subobject_id: "title".to_owned(),
            property: ComponentOverrideProperty::Text,
        }],
    )?;
    let updated = apply_commands(
        &service,
        &project_id,
        &cleared.revision_id,
        "slot-after-clear",
        vec![CompositionCommand::SetComponentSlot {
            instance_id,
            slot_name: "title".to_owned(),
            value: ComponentSlotValue::Text {
                text: "Slot title".to_owned(),
            },
        }],
    )?;
    let updated_revision = match service.handle(HostRequest::RevisionGet {
        revision_id: updated.revision_id.clone(),
    }) {
        HostResponse::Revision(Some(revision)) => revision,
        other => panic!("unexpected updated revision response: {other:?}"),
    };
    assert_eq!(
        updated_revision.composition.components[0]
            .slot_values
            .get("title"),
        Some(&ComponentSlotValue::Text {
            text: "Slot title".to_owned(),
        })
    );
    let locked = apply_commands(
        &service,
        &project_id,
        &updated.revision_id,
        "lock-title-slot",
        vec![CompositionCommand::AddManualLock { lock }],
    )?;
    let override_after_lock = apply_commands(
        &service,
        &project_id,
        &locked.revision_id,
        "override-locked-slot",
        vec![CompositionCommand::SetComponentOverride {
            instance_id: ComponentInstanceId::new("component-1")?,
            subobject_id: "title".to_owned(),
            property: ComponentOverrideProperty::Text,
            value: ComponentOverrideValue::Text {
                text: "Locked manual title".to_owned(),
            },
        }],
    )
    .expect_err("override must not bypass a locked slot");
    assert_eq!(
        override_after_lock
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_override_locked_slot")
    );
    assert_eq!(project_head(&service, &project_id), locked.revision_id);
    Ok(())
}

#[test]
fn component_editability_declaration_restricts_slot_edits() -> Result<(), Box<dyn std::error::Error>>
{
    let workspace = TestDir::new("component-editability")?;
    let mut manifest = manifest();
    manifest.components[0].editability = Some(ComponentEditability {
        levels: BTreeSet::from([EditabilityLevel::E2]),
        operations: BTreeSet::new(),
    });
    let (service, project_id, revision_id) = setup_component_project(&workspace, &manifest)?;
    let error = apply_commands(
        &service,
        &project_id,
        &revision_id,
        "undeclared-slot-edit",
        vec![CompositionCommand::SetComponentSlot {
            instance_id: ComponentInstanceId::new("component-1")?,
            slot_name: "title".to_owned(),
            value: ComponentSlotValue::Text {
                text: "Blocked".to_owned(),
            },
        }],
    )
    .expect_err("undeclared edit operation must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(error.stage.as_deref(), Some("component.edit"));
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_edit_operation_not_declared")
    );
    assert_eq!(project_head(&service, &project_id), revision_id);
    Ok(())
}

#[test]
fn component_style_and_animation_intent_compile_and_require_operations(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("component-style-intent")?;
    let manifest = style_intent_manifest();
    let (service, project_id, revision_id) = setup_component_project(&workspace, &manifest)?;
    let applied = apply_commands(
        &service,
        &project_id,
        &revision_id,
        "style-and-intent",
        vec![
            CompositionCommand::SetComponentStyleOverride {
                instance_id: ComponentInstanceId::new("component-1")?,
                style_id: "dark".to_owned(),
            },
            CompositionCommand::SetComponentAnimationIntent {
                instance_id: ComponentInstanceId::new("component-1")?,
                intent_id: "slide".to_owned(),
            },
        ],
    )?;
    let plan = match service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id: project_id.clone(),
            revision_id: Some(applied.revision_id.clone()),
            fps: Fps::new(30, 1)?,
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,
        },
    )) {
        HostResponse::Plan(plan) => plan,
        other => panic!("unexpected production plan response: {other:?}"),
    };
    let render_spec = plan
        .contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::RenderScene2D { spec } => Some(spec.as_ref()),
            _ => None,
        })
        .expect("render node");
    assert!(render_spec.composition.scenes[0]
        .layers
        .iter()
        .any(|layer| {
            matches!(
                &layer.content,
                autov_contracts::composition::LayerContent::Rect(rect)
                    if rect.color == Color::opaque(1, 2, 3)
            )
        }));
    assert!(render_spec.composition.scenes[0]
        .layers
        .iter()
        .any(|layer| {
            matches!(
                &layer.content,
                autov_contracts::composition::LayerContent::Text(text)
                    if text.color == Color::opaque(4, 5, 6)
            )
        }));
    assert_eq!(render_spec.composition.scenes[0].animations.len(), 1);
    assert_eq!(
        render_spec.composition.scenes[0].animations[0].property,
        AnimationProperty::X
    );

    let restricted_workspace = TestDir::new("component-style-intent-restricted")?;
    let mut restricted = style_intent_manifest();
    if let Some(editability) = &mut restricted.components[0].editability {
        editability
            .operations
            .remove(&ComponentEditOperation::SetStyleOverride);
        editability
            .operations
            .remove(&ComponentEditOperation::SetAnimationIntent);
    }
    let (service, project_id, revision_id) =
        setup_component_project(&restricted_workspace, &restricted)?;
    let style_error = apply_commands(
        &service,
        &project_id,
        &revision_id,
        "undeclared-style",
        vec![CompositionCommand::SetComponentStyleOverride {
            instance_id: ComponentInstanceId::new("component-1")?,
            style_id: "dark".to_owned(),
        }],
    )
    .expect_err("style override requires declared edit operation");
    assert_eq!(
        style_error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_edit_operation_not_declared")
    );
    assert_eq!(
        style_error
            .details
            .as_ref()
            .and_then(|details| details.get("operation"))
            .and_then(|operation| operation.as_str()),
        Some("set_style_override")
    );
    let intent_error = apply_commands(
        &service,
        &project_id,
        &revision_id,
        "undeclared-intent",
        vec![CompositionCommand::SetComponentAnimationIntent {
            instance_id: ComponentInstanceId::new("component-1")?,
            intent_id: "slide".to_owned(),
        }],
    )
    .expect_err("animation intent requires declared edit operation");
    assert_eq!(
        intent_error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_edit_operation_not_declared")
    );
    assert_eq!(
        intent_error
            .details
            .as_ref()
            .and_then(|details| details.get("operation"))
            .and_then(|operation| operation.as_str()),
        Some("set_animation_intent")
    );
    assert_eq!(project_head(&service, &project_id), revision_id);
    Ok(())
}

#[test]
fn component_style_opacity_conflicts_with_slot_updates_and_locks(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut manifest = style_intent_manifest();
    let component = &mut manifest.components[0];
    component.slots.push(ComponentSlotDefinition {
        name: "level".to_owned(),
        kind: ComponentSlotKind::Number,
        required: false,
        max_text_bytes: None,
        minimum: None,
        maximum: None,
        unit: None,
        default: Some(ComponentSlotValue::Number { value: 1.0 }),
    });
    let title_layer = component
        .template
        .layers
        .iter_mut()
        .find(|layer| layer.subobject_id == "title")
        .expect("title layer");
    title_layer.opacity = TemplateNumber::Slot {
        name: "level".to_owned(),
    };
    component.styles[0]
        .overrides
        .get_mut("title")
        .expect("title style")
        .opacity = Some(0.5);
    manifest.validate().expect("slot-bound style manifest");

    let workspace = TestDir::new("component-style-slot")?;
    let (service, project_id, revision_id) = setup_component_project(&workspace, &manifest)?;
    let styled = apply_commands(
        &service,
        &project_id,
        &revision_id,
        "style-over-slot",
        vec![CompositionCommand::SetComponentStyleOverride {
            instance_id: ComponentInstanceId::new("component-1")?,
            style_id: "dark".to_owned(),
        }],
    )?;
    let slot_error = apply_commands(
        &service,
        &project_id,
        &styled.revision_id,
        "slot-under-style",
        vec![CompositionCommand::SetComponentSlot {
            instance_id: ComponentInstanceId::new("component-1")?,
            slot_name: "level".to_owned(),
            value: ComponentSlotValue::Number { value: 0.7 },
        }],
    )
    .expect_err("slot update must not be masked by a style override");
    assert_eq!(
        slot_error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_slot_overridden")
    );
    assert_eq!(
        slot_error
            .details
            .as_ref()
            .and_then(|details| details.get("source"))
            .and_then(|source| source.as_str()),
        Some("style_override")
    );
    assert_eq!(project_head(&service, &project_id), styled.revision_id);

    let lock_workspace = TestDir::new("component-style-lock")?;
    let (service, project_id, revision_id) = setup_component_project(&lock_workspace, &manifest)?;
    let lock = ManualLock {
        scene_id: SceneId::new("scene-1")?,
        layer_id: None,
        component_instance_id: Some(ComponentInstanceId::new("component-1")?),
        slot_name: Some("level".to_owned()),
        subobject_id: None,
        override_property: None,
        property: LockedProperty::ComponentSlot,
    };
    let locked = apply_commands(
        &service,
        &project_id,
        &revision_id,
        "lock-level",
        vec![CompositionCommand::AddManualLock { lock }],
    )?;
    let style_error = apply_commands(
        &service,
        &project_id,
        &locked.revision_id,
        "style-locked-slot",
        vec![CompositionCommand::SetComponentStyleOverride {
            instance_id: ComponentInstanceId::new("component-1")?,
            style_id: "dark".to_owned(),
        }],
    )
    .expect_err("style must not mask a locked slot");
    assert_eq!(
        style_error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_override_locked_slot")
    );
    assert_eq!(
        style_error
            .details
            .as_ref()
            .and_then(|details| details.get("source"))
            .and_then(|source| source.as_str()),
        Some("style_override")
    );
    assert_eq!(project_head(&service, &project_id), locked.revision_id);
    Ok(())
}

#[test]
fn component_override_locks_protect_manual_overrides() -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("component-override-lock")?;
    let manifest = manifest();
    let (service, project_id, revision_id) = setup_component_project(&workspace, &manifest)?;
    let instance_id = ComponentInstanceId::new("component-1")?;
    let overridden = apply_commands(
        &service,
        &project_id,
        &revision_id,
        "manual-title",
        vec![CompositionCommand::SetComponentOverride {
            instance_id: instance_id.clone(),
            subobject_id: "title".to_owned(),
            property: ComponentOverrideProperty::Text,
            value: ComponentOverrideValue::Text {
                text: "Manual".to_owned(),
            },
        }],
    )?;
    let lock = ManualLock {
        scene_id: SceneId::new("scene-1")?,
        layer_id: None,
        component_instance_id: Some(instance_id.clone()),
        slot_name: None,
        subobject_id: Some("title".to_owned()),
        override_property: Some(ComponentOverrideProperty::Text),
        property: LockedProperty::ComponentOverride,
    };
    let locked = apply_commands(
        &service,
        &project_id,
        &overridden.revision_id,
        "lock-manual-title",
        vec![CompositionCommand::AddManualLock { lock: lock.clone() }],
    )?;
    let set_error = apply_commands(
        &service,
        &project_id,
        &locked.revision_id,
        "change-locked-title",
        vec![CompositionCommand::SetComponentOverride {
            instance_id: instance_id.clone(),
            subobject_id: "title".to_owned(),
            property: ComponentOverrideProperty::Text,
            value: ComponentOverrideValue::Text {
                text: "Blocked".to_owned(),
            },
        }],
    )
    .expect_err("locked override property cannot be changed");
    assert_eq!(set_error.code, ErrorCode::ValidationFailed);
    assert_eq!(
        set_error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_override_locked")
    );
    let clear_error = apply_commands(
        &service,
        &project_id,
        &locked.revision_id,
        "clear-locked-title",
        vec![CompositionCommand::ClearComponentOverride {
            instance_id,
            subobject_id: "title".to_owned(),
            property: ComponentOverrideProperty::Text,
        }],
    )
    .expect_err("locked override property cannot be cleared");
    assert_eq!(
        clear_error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_override_locked")
    );
    assert_eq!(project_head(&service, &project_id), locked.revision_id);

    let unlocked = apply_commands(
        &service,
        &project_id,
        &locked.revision_id,
        "unlock-manual-title",
        vec![CompositionCommand::RemoveManualLock { lock }],
    )?;
    let cleared = apply_commands(
        &service,
        &project_id,
        &unlocked.revision_id,
        "clear-unlocked-title",
        vec![CompositionCommand::ClearComponentOverride {
            instance_id: ComponentInstanceId::new("component-1")?,
            subobject_id: "title".to_owned(),
            property: ComponentOverrideProperty::Text,
        }],
    )?;
    assert_eq!(project_head(&service, &project_id), cleared.revision_id);
    Ok(())
}

#[test]
fn component_override_lock_targets_require_pack_permission_and_static_layers(
) -> Result<(), Box<dyn std::error::Error>> {
    let manifest = manifest();
    let workspace = TestDir::new("component-override-lock-property")?;
    let (service, project_id, revision_id) = setup_component_project(&workspace, &manifest)?;
    let unsupported = ManualLock {
        scene_id: SceneId::new("scene-1")?,
        layer_id: None,
        component_instance_id: Some(ComponentInstanceId::new("component-1")?),
        slot_name: None,
        subobject_id: Some("background".to_owned()),
        override_property: Some(ComponentOverrideProperty::Text),
        property: LockedProperty::ComponentOverride,
    };
    let error = apply_commands(
        &service,
        &project_id,
        &revision_id,
        "unsupported-override-lock",
        vec![CompositionCommand::AddManualLock { lock: unsupported }],
    )
    .expect_err("lock property must match layer support");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_override_property_unsupported")
    );

    let dataset_workspace = TestDir::new("component-override-lock-dataset")?;
    let (service, project_id, revision_id) =
        setup_component_project(&dataset_workspace, &dataset_manifest())?;
    let non_static = ManualLock {
        scene_id: SceneId::new("scene-1")?,
        layer_id: None,
        component_instance_id: Some(ComponentInstanceId::new("component-1")?),
        slot_name: None,
        subobject_id: Some("bar".to_owned()),
        override_property: Some(ComponentOverrideProperty::Color),
        property: LockedProperty::ComponentOverride,
    };
    let error = apply_commands(
        &service,
        &project_id,
        &revision_id,
        "dataset-override-lock",
        vec![CompositionCommand::AddManualLock { lock: non_static }],
    )
    .expect_err("dataset rows are not override lock targets");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_override_target_not_static_layer")
    );

    let mut animated = manifest.clone();
    animated.components[0].template.animations = vec![ComponentAnimationTemplate {
        target_subobject: "title".to_owned(),
        property: AnimationProperty::Opacity,
        keyframes: vec![
            ComponentKeyframe {
                time: RationalTime::new(0, 1, 1)?,
                value: TemplateNumber::Literal { value: 0.0 },
            },
            ComponentKeyframe {
                time: RationalTime::new(1, 1, 1)?,
                value: TemplateNumber::Literal { value: 1.0 },
            },
        ],
    }];
    let animated_workspace = TestDir::new("component-override-lock-animated")?;
    let (service, project_id, revision_id) =
        setup_component_project(&animated_workspace, &animated)?;
    let animated_lock = ManualLock {
        scene_id: SceneId::new("scene-1")?,
        layer_id: None,
        component_instance_id: Some(ComponentInstanceId::new("component-1")?),
        slot_name: None,
        subobject_id: Some("title".to_owned()),
        override_property: Some(ComponentOverrideProperty::Opacity),
        property: LockedProperty::ComponentOverride,
    };
    let error = apply_commands(
        &service,
        &project_id,
        &revision_id,
        "animated-override-lock",
        vec![CompositionCommand::AddManualLock {
            lock: animated_lock,
        }],
    )
    .expect_err("lock cannot target an animated override property");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_override_animated_property")
    );

    let mut restricted = manifest;
    if let Some(editability) = &mut restricted.components[0].editability {
        editability
            .operations
            .remove(&ComponentEditOperation::OverrideText);
    }
    let restricted_workspace = TestDir::new("component-override-lock-operation")?;
    let (service, project_id, revision_id) =
        setup_component_project(&restricted_workspace, &restricted)?;
    let undeclared = ManualLock {
        scene_id: SceneId::new("scene-1")?,
        layer_id: None,
        component_instance_id: Some(ComponentInstanceId::new("component-1")?),
        slot_name: None,
        subobject_id: Some("title".to_owned()),
        override_property: Some(ComponentOverrideProperty::Text),
        property: LockedProperty::ComponentOverride,
    };
    let error = apply_commands(
        &service,
        &project_id,
        &revision_id,
        "undeclared-override-lock",
        vec![CompositionCommand::AddManualLock { lock: undeclared }],
    )
    .expect_err("lock requires declared override operation");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(|reason| reason.as_str()),
        Some("component_override_not_declared")
    );
    Ok(())
}

#[test]
fn production_plan_expands_isometric_stack_plates() -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("component-iso-stack")?;
    let mut manifest = manifest();
    manifest.allowed_features.insert(FEATURE_2_5D.to_owned());
    let component = &mut manifest.components[0];
    component.illustration = Some(IllustrationKind::Isometric2p5d);
    component.required_features.insert(FEATURE_2_5D.to_owned());
    component.template.layers[0].content =
        ComponentLayerContent::IsoStack(ComponentIsoStackTemplate {
            plate_count: TemplateNumber::Literal { value: 4.0 },
            plate_width: TemplateNumber::Literal { value: 180.0 },
            plate_height: TemplateNumber::Literal { value: 64.0 },
            plate_gap: TemplateNumber::Literal { value: 8.0 },
            color: Color::opaque(24, 48, 72),
        });
    if let Some(editability) = &mut component.editability {
        editability
            .operations
            .remove(&ComponentEditOperation::OverrideCornerRadius);
    }
    let (service, project_id, revision_id) = setup_component_project(&workspace, &manifest)?;
    let plan = match service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id: project_id.clone(),
            revision_id: Some(revision_id),
            fps: Fps::new(30, 1)?,
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,
        },
    )) {
        HostResponse::Plan(plan) => plan,
        other => panic!("unexpected production plan response: {other:?}"),
    };
    let render_spec = plan
        .contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::RenderScene2D { spec } => Some(spec.as_ref()),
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
    assert_eq!(plates.len(), 4);
    assert!(plates.iter().all(|layer| matches!(
        &layer.content,
        autov_contracts::composition::LayerContent::Rect(rect)
            if rect.width == 180.0
                && rect.height == 64.0
                && rect.color == Color::opaque(24, 48, 72)
    )));
    Ok(())
}

#[test]
fn delivery_profile_and_revision_host_api_persists_and_updates_state(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("delivery-host")?;
    let service = service(&workspace);
    let profile = DeliveryProfile {
        profile_id: "delivery-host-profile".to_owned(),
        version: "1.0.0".to_owned(),
        width: 1_920,
        height: 1_080,
        fps_num: 30,
        fps_den: 1,
        container: "mp4".to_owned(),
        video_codec: "h264".to_owned(),
        audio_codec: Some("aac".to_owned()),
        subtitle_policy: SubtitlePolicy::Required,
        subtitle_format: Some("srt".to_owned()),
        cover_required: true,
        cover_width: Some(1_280),
        cover_height: Some(720),
    };
    match service.handle(HostRequest::SaveDeliveryProfile(profile.clone())) {
        HostResponse::DeliveryProfile(Some(saved)) => assert_eq!(saved, profile),
        other => panic!("save delivery profile failed: {other:?}"),
    }
    match service.handle(HostRequest::GetDeliveryProfile {
        profile_id: "delivery-host-profile".to_owned(),
        version: "1.0.0".to_owned(),
    }) {
        HostResponse::DeliveryProfile(Some(found)) => assert_eq!(found, profile),
        other => panic!("get delivery profile failed: {other:?}"),
    }
    let project_id = ProjectId::new("project-delivery-host")?;
    let revision_id = RevisionId::new("revision-delivery-host")?;
    let mut revision = match service.handle(HostRequest::CreateDeliveryRevision(
        CreateDeliveryRevisionRequest {
            delivery_revision_id: "delivery-host-revision".to_owned(),
            project_id: project_id.clone(),
            revision_id: revision_id.clone(),
            profile_id: profile.profile_id.clone(),
            profile_version: profile.version.clone(),
            variant: DeliveryVariantOverride {
                variant_id: "portrait".to_owned(),
                aspect: ReframeAspect::Portrait9x16,
                width: Some(1_080),
                height: Some(1_920),
                subtitle_policy: None,
                cover_required: None,
            },
        },
    )) {
        HostResponse::DeliveryRevision(Some(revision)) => revision,
        other => panic!("create delivery revision failed: {other:?}"),
    };
    assert_eq!(revision.status, DeliveryRevisionStatus::Pending);
    assert_eq!(revision.revision_id, revision_id);
    assert_eq!(revision.width, 1_080);
    revision.mark_failed("encoder unavailable")?;
    let revision = match service.handle(HostRequest::UpdateDeliveryRevision(revision)) {
        HostResponse::DeliveryRevision(Some(updated)) => updated,
        other => panic!("update delivery revision failed: {other:?}"),
    };
    assert_eq!(revision.status, DeliveryRevisionStatus::Failed);
    assert_eq!(revision.attempts, 1);
    match service.handle(HostRequest::GetDeliveryRevision {
        delivery_revision_id: "delivery-host-revision".to_owned(),
    }) {
        HostResponse::DeliveryRevision(Some(found)) => assert_eq!(found, revision),
        other => panic!("get delivery revision failed: {other:?}"),
    }
    match service.handle(HostRequest::ListDeliveryRevisions {
        project_id,
        revision_id,
    }) {
        HostResponse::DeliveryRevisions(revisions) => assert_eq!(revisions, vec![revision]),
        other => panic!("list delivery revisions failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn project_context_bundle_injects_current_goal_and_revision_hard_constraints(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("context-current-project")?;
    let service = service(&workspace);
    let (project_id, initial_revision) = create_project(&service)?;
    let content = "optional project note".to_owned();
    let request = |revision_id: RevisionId, token_budget: u32| BuildContextBundleRequest {
        project_id: project_id.clone(),
        revision_id,
        token_budget,
        query: None,
        tool_schema_candidates: Vec::new(),
        actor_id: Some("alice".to_owned()),
        candidates: vec![ContextCandidate {
            item_id: "optional-note".to_owned(),
            source: ContextSourceRef {
                source_kind: ContextAuthority::Knowledge,
                trust_tier: None,
                source_id: "knowledge-1".to_owned(),
                version: "1.0.0".to_owned(),
                reason: "explicit project note".to_owned(),
                content_hash: ContentHash::from_bytes(content.as_bytes()),
                project_id: Some(project_id.clone()),
            },
            content: content.clone(),
            token_count: 5,
            hard_constraint: false,
            authorized: true,
            priority: 10,
        }],
    };
    let other_project_id = ProjectId::new("context-other-project")?;
    match service.handle(HostRequest::ProjectCreate(Box::new(CreateProjectRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: Some(other_project_id.clone()),
        name: "Other context project".to_owned(),
        goal: VideoGoalSpec::new("Other context project"),
        initial_composition: None,
        actor: "test".to_owned(),
    }))) {
        HostResponse::ProjectCreated(_) => {}
        other => panic!("create other context project failed: {other:?}"),
    }
    let bundle = {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        let supply_chain = CapabilityPackSupplyChain {
            license_identifier: "Apache-2.0".to_owned(),
            license_notice: None,
            sbom_hash: ContentHash::from_bytes(b"context-skill-sbom"),
        };
        let enabled_skill = HostSkillInstallRecord::install(
            "context-skill".to_owned(),
            "1.0.0".to_owned(),
            ContentHash::from_bytes(b"context-skill-content"),
            supply_chain.clone(),
            1_000,
        )?;
        autov_core::host_skills::install_host_skill(&mut uow, enabled_skill)?;
        let disabled_skill = HostSkillInstallRecord::install(
            "context-skill-disabled".to_owned(),
            "1.0.0".to_owned(),
            ContentHash::from_bytes(b"context-skill-disabled-content"),
            supply_chain,
            1_000,
        )?;
        autov_core::host_skills::install_host_skill(&mut uow, disabled_skill)?;
        autov_core::host_skills::transition_host_skill_lifecycle(
            &mut uow,
            "context-skill-disabled",
            "1.0.0",
            CapabilityPackLifecycleState::Disabled,
            1_100,
        )?;
        let scenario_kit = autov_contracts::scenario_kit::ScenarioKitManifest {
            schema_version: autov_contracts::scenario_kit::SCENARIO_KIT_SCHEMA_VERSION,
            pack_id: PackId::new("context-kit")?,
            version: "1.0.0".to_owned(),
            license: ComponentPackLicense {
                identifier: "Apache-2.0".to_owned(),
                notice: None,
            },
            allowed_features: BTreeSet::from(["2d".to_owned()]),
            templates: vec![autov_contracts::template_pack::TemplatePackPin {
                pack_id: PackId::new("context-template")?,
                version: "1.0.0".to_owned(),
                template_id: "title-card".to_owned(),
            }],
            components: vec![autov_contracts::scenario_kit::ComponentPackPin {
                pack_id: PackId::new("context-component")?,
                version: "1.0.0".to_owned(),
                component_id: "card".to_owned(),
            }],
            knowledge_refs: Vec::new(),
            skills: Vec::new(),
            recipes: Vec::new(),
            review_rule_refs: Vec::new(),
            examples: Vec::new(),
        };
        autov_core::pack_documents::register_scenario_kit(
            &mut uow,
            &scenario_kit,
            "review:context-kit@1",
            1_000,
        )?;
        let capability_snapshot = autov_contracts::capability::CapabilityRegistrySnapshot {
            schema_version: autov_contracts::capability::CAPABILITY_REGISTRY_SCHEMA_VERSION,
            captured_at_ms: 1_000,
            device_class: "context-test-device".to_owned(),
            declared_snapshot_hash: ContentHash::from_bytes(b"context-declared"),
            entries: vec![autov_contracts::capability::CapabilityRegistryEntry {
                capability_id: autov_contracts::capability::CapabilityId::MediaProbe,
                provider_id: "context-test-provider".to_owned(),
                provider_version: "1.0.0".to_owned(),
                build_hash: ContentHash::from_bytes(b"context-provider-build"),
                health: autov_contracts::capability::CapabilityHealth::Available,
                features: BTreeSet::new(),
                video_encoders: None,
                device_class: "context-test-device".to_owned(),
                probe_at_ms: 1_000,
                valid_until_ms: Some(2_000),
            }],
        };
        autov_core::capability_registry::persist_registry_snapshot(&mut uow, &capability_snapshot)?;
        let entries = [
            (
                "context-workspace",
                autov_contracts::content::KnowledgeScope::Workspace,
                None,
                autov_contracts::content::KnowledgeStatus::Reviewed,
            ),
            (
                "context-current",
                autov_contracts::content::KnowledgeScope::Project,
                Some(project_id.clone()),
                autov_contracts::content::KnowledgeStatus::Reviewed,
            ),
            (
                "context-other",
                autov_contracts::content::KnowledgeScope::Project,
                Some(other_project_id.clone()),
                autov_contracts::content::KnowledgeStatus::Reviewed,
            ),
            (
                "context-candidate",
                autov_contracts::content::KnowledgeScope::Project,
                Some(project_id.clone()),
                autov_contracts::content::KnowledgeStatus::Candidate,
            ),
        ];
        for (id, scope, entry_project, status) in entries {
            let entry = autov_contracts::content::KnowledgeEntry {
                knowledge_id: autov_contracts::ids::KnowledgeEntryId::new(id)?,
                kind: autov_contracts::content::KnowledgeKind::DomainFact,
                scope,
                project_id: entry_project,
                source_ref: format!("source-{id}"),
                source_hash: ContentHash::from_bytes(id.as_bytes()),
                locator: "section-1".to_owned(),
                version: 1,
                status,
                trust_tier: if status == autov_contracts::content::KnowledgeStatus::Reviewed {
                    autov_contracts::content::KnowledgeTrustTier::T2
                } else {
                    autov_contracts::content::KnowledgeTrustTier::T1
                },
                applicability: autov_contracts::content::KnowledgeApplicability::default(),
                rights_ref: "internal-reviewed".to_owned(),
                review_ref: Some("review-1".to_owned()),
                title: format!("title-{id}"),
                body: format!("body-{id}"),
                tags: Vec::new(),
                keywords: Vec::new(),
                created_at_ms: 1_000,
                updated_at_ms: 1_000,
            };
            uow.transaction(&mut |repositories| {
                repositories.content().insert_knowledge_entry(&entry)
            })?;
        }
        autov_core::settings::save_user_preference(
            &mut uow,
            &autov_contracts::settings::SaveUserPreferenceRequest {
                preference_id: "preference-enabled".to_owned(),
                actor_id: "alice".to_owned(),
                key: "caption_tone".to_owned(),
                value: "concise Chinese".to_owned(),
                enabled: true,
            },
            1_000,
        )?;
        autov_core::settings::save_user_preference(
            &mut uow,
            &autov_contracts::settings::SaveUserPreferenceRequest {
                preference_id: "preference-disabled".to_owned(),
                actor_id: "alice".to_owned(),
                key: "caption_color".to_owned(),
                value: "disabled preference".to_owned(),
                enabled: false,
            },
            1_000,
        )?;
        autov_core::settings::save_user_preference(
            &mut uow,
            &autov_contracts::settings::SaveUserPreferenceRequest {
                preference_id: "preference-bob".to_owned(),
                actor_id: "bob".to_owned(),
                key: "caption_tone".to_owned(),
                value: "bob preference".to_owned(),
                enabled: true,
            },
            1_000,
        )?;
        autov_core::context_builder::build_context_bundle_from_revision(
            &mut uow,
            &request(initial_revision.clone(), 1_000_000),
        )?
    };
    bundle.validate()?;
    assert_eq!(bundle.items[0].item_id, "current-goal");
    assert_eq!(bundle.items[1].item_id, "current-revision");
    assert!(bundle.items[0].hard_constraint);
    assert!(bundle.items[1].hard_constraint);
    assert!(bundle
        .items
        .iter()
        .any(|item| item.item_id == "optional-note"));
    for expected in [
        "repo-knowledge-context-workspace",
        "repo-knowledge-context-current",
    ] {
        assert!(bundle.items.iter().any(|item| item.item_id == expected));
    }
    for excluded in [
        "repo-knowledge-context-other",
        "repo-knowledge-context-candidate",
    ] {
        assert!(bundle.items.iter().all(|item| item.item_id != excluded));
    }
    let workspace_knowledge = bundle
        .items
        .iter()
        .find(|item| item.item_id == "repo-knowledge-context-workspace")
        .expect("workspace knowledge");
    assert_eq!(
        workspace_knowledge.source.source_kind,
        ContextAuthority::Knowledge
    );
    assert_eq!(workspace_knowledge.source.version, "v1");
    assert_eq!(
        workspace_knowledge.source.trust_tier,
        Some(autov_contracts::content::KnowledgeTrustTier::T2)
    );
    let enabled_skill = bundle
        .items
        .iter()
        .find(|item| item.item_id == "repo-skill-context-skill@1.0.0")
        .expect("enabled host skill context item");
    assert_eq!(
        enabled_skill.source.source_kind,
        ContextAuthority::PlaybookSkill
    );
    assert_eq!(enabled_skill.source.version, "1.0.0");
    assert!(bundle
        .items
        .iter()
        .all(|item| item.item_id != "repo-skill-context-skill-disabled@1.0.0"));
    let scenario_kit = bundle
        .items
        .iter()
        .find(|item| item.item_id == "repo-scenario-kit-context-kit@1.0.0")
        .expect("scenario kit context item");
    assert_eq!(
        scenario_kit.source.source_kind,
        ContextAuthority::ScenarioKit
    );
    assert_eq!(scenario_kit.source.version, "1.0.0");
    assert!(scenario_kit.content.contains("context-kit"));
    let capability_summary = bundle
        .items
        .iter()
        .find(|item| item.item_id == "repo-capability-summary")
        .expect("capability summary context item");
    assert_eq!(
        capability_summary.source.source_kind,
        ContextAuthority::CapabilitySummary
    );
    assert!(capability_summary.content.contains("context-test-device"));
    assert!(bundle
        .items
        .iter()
        .all(|item| item.source.source_kind != ContextAuthority::ToolSchema));
    let policy_summary = bundle
        .items
        .iter()
        .find(|item| item.item_id == "repo-policy-summary")
        .expect("policy summary context item");
    assert_eq!(policy_summary.source.source_kind, ContextAuthority::Policy);
    assert_eq!(policy_summary.source.version, "epoch-1");
    assert!(policy_summary.hard_constraint);
    assert!(policy_summary.content.contains("\"requires_grant\":true"));
    let preference_item = bundle
        .items
        .iter()
        .find(|item| item.item_id == "repo-preference-preference-enabled")
        .expect("enabled explicit preference item");
    assert_eq!(
        preference_item.source.source_kind,
        ContextAuthority::ExplicitPreference
    );
    assert_eq!(preference_item.source.source_id, "preference-enabled");
    assert!(!preference_item.hard_constraint);
    assert!(preference_item.content.contains("caption_tone"));
    assert!(bundle
        .items
        .iter()
        .all(|item| item.item_id != "repo-preference-preference-disabled"));
    assert!(bundle
        .items
        .iter()
        .all(|item| item.item_id != "repo-preference-preference-bob"));
    assert_eq!(bundle.items[0].source.source_kind, ContextAuthority::Goal);
    assert_eq!(
        bundle.items[1].source.source_kind,
        ContextAuthority::Revision
    );
    assert_eq!(bundle.items[0].source.project_id, Some(project_id.clone()));
    let next = apply_commands(
        &service,
        &project_id,
        &initial_revision,
        "context-new-head",
        vec![CompositionCommand::AddTrack {
            track: Track {
                id: TrackId::new("context-extra-track")?,
                kind: TrackKind::Overlay,
                z_order: 0,
                muted: false,
                locked: false,
                items: Vec::new(),
            },
        }],
    )?;
    assert_ne!(next.revision_id, initial_revision);
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let stale = autov_core::context_builder::build_context_bundle_from_revision(
        &mut uow,
        &request(initial_revision.clone(), 1_000_000),
    )
    .expect_err("old revision must not be used as current context");
    assert_eq!(stale.code, ErrorCode::ValidationFailed);
    let current = autov_core::context_builder::build_context_bundle_from_revision(
        &mut uow,
        &request(next.revision_id.clone(), 1_000_000),
    )?;
    current.validate()?;
    assert_eq!(current.revision_id, next.revision_id);
    let mut filtered_request = request(next.revision_id.clone(), 1_000_000);
    filtered_request.query = Some("body-context-current".to_owned());
    let filtered = autov_core::context_builder::build_context_bundle_from_revision(
        &mut uow,
        &filtered_request,
    )?;
    assert!(filtered
        .items
        .iter()
        .any(|item| item.item_id == "repo-knowledge-context-current"));
    assert!(filtered
        .items
        .iter()
        .all(|item| item.item_id != "repo-knowledge-context-workspace"));
    let mut schema_request = request(next.revision_id.clone(), 1_000_000);
    schema_request.tool_schema_candidates =
        vec![autov_contracts::capability::CapabilityId::MediaProbe];
    let schema_bundle =
        autov_core::context_builder::build_context_bundle_from_revision(&mut uow, &schema_request)?;
    let tool_schema_item = schema_bundle
        .items
        .iter()
        .find(|item| {
            item.item_id
                == format!(
                    "repo-tool-schema-{}",
                    autov_contracts::capability::CapabilityId::MediaProbe.as_str()
                )
        })
        .expect("candidate tool schema item");
    assert_eq!(
        tool_schema_item.source.source_kind,
        ContextAuthority::ToolSchema
    );
    assert_eq!(tool_schema_item.source.source_id, "media.probe");
    assert!(tool_schema_item
        .source
        .version
        .starts_with("context-test-provider@1.0.0#"));
    drop(uow);
    match service.handle(HostRequest::BuildProjectContextBundle(request(
        next.revision_id.clone(),
        1_000_000,
    ))) {
        HostResponse::ContextBundle(bundle) => {
            bundle.validate()?;
            assert_eq!(bundle.revision_id, next.revision_id);
            assert_eq!(bundle.items[0].item_id, "current-goal");
            assert_eq!(bundle.items[1].item_id, "current-revision");
        }
        other => panic!("project context bundle Host API failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn resolve_semantic_target_host_api_returns_unique_declared_scene_layer(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("semantic-host")?;
    let service = service(&workspace);
    let scene_id = SceneId::new("semantic-host-scene")?;
    let layer_id = autov_contracts::ids::LayerId::new("semantic-host-layer")?;
    let mut composition = Composition::empty(Canvas::new(640, 360, Color::opaque(0, 0, 0))?)?;
    composition.scenes.push(Scene {
        id: scene_id.clone(),
        duration: DurationSpec::fixed(RationalTime::new(1, 1, 1)?)?,
        layers: vec![autov_contracts::composition::Layer {
            id: layer_id.clone(),
            parent: None,
            transform: Default::default(),
            opacity: 1.0,
            content: autov_contracts::composition::LayerContent::Rect(
                autov_contracts::composition::RectLayer {
                    width: 10.0,
                    height: 10.0,
                    color: Color::opaque(255, 255, 255),
                    corner_radius: 0.0,
                },
            ),
            clip_rect: None,
            overlay_role: None,
            overlay_target: None,
        }],
        animations: Vec::new(),
    });
    composition.validate()?;
    let project_id = ProjectId::new("semantic-host-project")?;
    let revision_id =
        match service.handle(HostRequest::ProjectCreate(Box::new(CreateProjectRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: Some(project_id),
            name: "Semantic host project".to_owned(),
            goal: VideoGoalSpec::new("Semantic host project"),
            initial_composition: Some(composition),
            actor: "test".to_owned(),
        }))) {
            HostResponse::ProjectCreated(created) => created.initial_revision.revision_id,
            other => panic!("create semantic host project failed: {other:?}"),
        };
    let declaration = autov_contracts::semantic::SemanticTargetDeclaration {
        revision_id: revision_id.clone(),
        scope: autov_contracts::semantic::SemanticTargetScope::Scene {
            scene_id: scene_id.clone(),
        },
        key: autov_contracts::semantic::SemanticTargetKey::Slot {
            name: "title".to_owned(),
        },
        target: autov_contracts::semantic::StableTargetRef::Layer {
            layer_id: layer_id.clone(),
        },
        contract_version: autov_contracts::semantic::SemanticContractVersion::Revision,
        source: "pack:card@1#slot:title".to_owned(),
        locked: false,
    };
    let query = autov_contracts::semantic::SemanticTargetQuery {
        revision_id,
        scope: autov_contracts::semantic::SemanticTargetScope::Scene { scene_id },
        key: autov_contracts::semantic::SemanticTargetKey::Slot {
            name: "title".to_owned(),
        },
        contract_version: autov_contracts::semantic::SemanticContractVersion::Revision,
        selection: autov_contracts::semantic::SemanticTargetSelection::Single,
    };
    match service.handle(HostRequest::ResolveSemanticTarget(
        autov_contracts::semantic::ResolveSemanticTargetRequest {
            query,
            declarations: vec![declaration],
        },
    )) {
        HostResponse::SemanticTarget(
            autov_contracts::semantic::SemanticTargetResolution::Unique(matched),
        ) => assert_eq!(
            matched.target,
            autov_contracts::semantic::StableTargetRef::Layer { layer_id }
        ),
        other => panic!("resolve semantic target Host API failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn get_job_observation_host_api_returns_compact_failed_job(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("job-observation-host")?;
    let service = service(&workspace);
    let (project_id, initial_revision) = create_project(&service)?;
    let scene_id = SceneId::new("job-observation-scene")?;
    let applied = apply_commands(
        &service,
        &project_id,
        &initial_revision,
        "job-observation-add-scene",
        vec![
            CompositionCommand::AddScene {
                scene_id: scene_id.clone(),
                duration: RationalTime::new(1, 1, 1)?,
            },
            CompositionCommand::SetPrimaryPlacement {
                placement: PlacementMode::Sequential {
                    ordered_refs: vec![scene_id.clone()],
                    constraints: Vec::new(),
                },
            },
        ],
    )?;
    let plan = match service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id: project_id.clone(),
            revision_id: Some(applied.revision_id),
            fps: Fps::new(30, 1)?,
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "unused.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,
        },
    )) {
        HostResponse::Plan(plan) => plan,
        other => panic!("production plan for observation failed: {other:?}"),
    };
    let job_id = JobId::new("job-observation-host-failed")?;
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        uow.transaction(&mut |repositories| {
            repositories.jobs().insert_job(&autov_contracts::job::Job {
                job_id: job_id.clone(),
                plan_id: plan.plan_id.clone(),
                plan_hash: plan.canonical_plan_hash.clone(),
                kind: autov_contracts::job::JobKind::Production,
                state: autov_contracts::job::JobState::Failed,
                progress: autov_contracts::job::JobProgress::default(),
                cancel_requested: false,
                aggregate_version: 1,
                created_at_ms: 1_000,
                updated_at_ms: 1_100,
                terminal_reason: Some("encoder exhausted".to_owned()),
            })
        })?;
    }
    let scope = autov_contracts::observation::ObservationScope {
        actor: "observation-host".to_owned(),
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: Some(project_id.clone()),
    };
    match service.handle(HostRequest::GetJobObservation(
        autov_contracts::observation::JobObservationRequest {
            scope,
            job_id: job_id.clone(),
            max_evidence_refs: None,
        },
    )) {
        HostResponse::JobObservation(observation) => {
            observation.validate()?;
            assert_eq!(observation.subject_id, "job-observation-host-failed");
            assert_eq!(observation.domain_status, "failed");
            assert_eq!(observation.blocking_issues[0].code, "job_failed");
            assert_eq!(observation.blocking_issues[0].message, "encoder exhausted");
            assert!(observation.unchecked_gaps.is_empty());
            assert_eq!(
                observation.subject_kind,
                autov_contracts::observation::ObservationSubjectKind::Job
            );
        }
        other => panic!("get job observation Host API failed: {other:?}"),
    }
    let report = autov_contracts::delivery::AcceptanceReport {
        acceptance_id: autov_contracts::ids::AcceptanceId::new("acceptance-observation-host")?,
        job_id: job_id.clone(),
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        project_id: Some(project_id.clone()),
        revision_id: None,
        goal: None,
        required_outputs: vec![autov_contracts::delivery::RequiredOutput {
            node_id: autov_contracts::ids::NodeId::new("acceptance-observation-output")?,
            media_type: "video/mp4".to_owned(),
            artifact_kind: autov_contracts::content::ArtifactKind::RenderedVideo,
            satisfied: false,
            artifacts: Vec::new(),
        }],
        technical_status: autov_contracts::delivery::TechnicalStatus::Failed,
        policy_status: autov_contracts::delivery::PolicyStatus::Missing,
        review_status: autov_contracts::delivery::ReviewStatus::Pending,
        delivery_status: autov_contracts::delivery::DeliveryStatus::Blocked,
        losses: Vec::new(),
        warnings: Vec::new(),
        evidence_refs: vec![ContentHash::from_bytes(b"acceptance-observation-evidence")],
        review: None,
        created_at_ms: 1_000,
        updated_at_ms: 1_100,
    };
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        uow.transaction(&mut |repositories| {
            repositories.delivery().insert_acceptance_report(&report)
        })?;
    }
    let observation_scope = autov_contracts::observation::ObservationScope {
        actor: "observation-host".to_owned(),
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: Some(project_id.clone()),
    };
    match service.handle(HostRequest::GetAcceptanceObservation(
        autov_contracts::observation::AcceptanceObservationRequest {
            scope: observation_scope.clone(),
            job_id: job_id.clone(),
            max_evidence_refs: None,
        },
    )) {
        HostResponse::AcceptanceObservation(observation) => {
            observation.validate()?;
            assert_eq!(observation.subject_id, "acceptance-observation-host");
            assert_eq!(observation.domain_status, "blocked");
            assert_eq!(observation.review_state.as_deref(), Some("pending"));
            assert!(observation
                .blocking_issues
                .iter()
                .any(|issue| issue.code == "technical_failed"));
            assert!(observation
                .blocking_issues
                .iter()
                .any(|issue| issue.code == "policy_missing"));
            assert_eq!(
                observation.subject_kind,
                autov_contracts::observation::ObservationSubjectKind::AcceptanceReport
            );
        }
        other => panic!("get acceptance observation Host API failed: {other:?}"),
    }
    match service.handle(HostRequest::GetAcceptanceObservation(
        autov_contracts::observation::AcceptanceObservationRequest {
            scope: observation_scope,
            job_id: job_id.clone(),
            max_evidence_refs: Some(0),
        },
    )) {
        HostResponse::AcceptanceObservation(observation) => {
            observation.validate()?;
            assert!(observation.truncated);
            assert_eq!(observation.omitted_count, 1);
            assert!(observation.evidence_refs.is_empty());
            assert_eq!(
                observation.full_report_ref.as_deref(),
                Some("autov://acceptance-reports/acceptance-observation-host")
            );
            assert_eq!(observation.domain_status, "blocked");
            assert_eq!(observation.review_state.as_deref(), Some("pending"));
            assert!(observation
                .blocking_issues
                .iter()
                .any(|issue| issue.code == "technical_failed"));
            assert!(observation
                .blocking_issues
                .iter()
                .any(|issue| issue.code == "policy_missing"));
            assert!(observation
                .authorization_gaps
                .contains(&"policy_missing".to_owned()));
            assert!(observation
                .unchecked_gaps
                .contains(&"required_output_unsatisfied:video/mp4".to_owned()));
        }
        other => panic!("get truncated acceptance observation failed: {other:?}"),
    }
    let import_report = autov_contracts::content::ImportReport {
        import_id: autov_contracts::ids::ImportSessionId::new("import-observation-host")?,
        job_id: job_id.clone(),
        plan_id: plan.plan_id.clone(),
        purpose: autov_contracts::capability::SourceFetchPurpose::ImportForEditing,
        requested_url: "https://example.invalid/source".to_owned(),
        final_url: "https://example.invalid/source".to_owned(),
        redirect_count: 0,
        asset_id: AssetId::new("import-observation-host-asset")?,
        content_hash: ContentHash::from_bytes(b"import-observation-host-content"),
        media_type: "video/mp4".to_owned(),
        byte_len: 4_096,
        rights: RightsRecord {
            status: autov_contracts::content::RightsStatus::Declared,
            use_right: autov_contracts::content::RightsStatus::Unknown,
            ..RightsRecord::default()
        },
        warnings: vec!["warn-import".to_owned()],
        created_at_ms: 1_000,
        source_kind: autov_contracts::content::ImportSourceKind::DirectUrl,
        source_name: String::new(),
        format_report: None,
        dataset_report: None,
    };
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        uow.transaction(&mut |repositories| {
            repositories.content().insert_import_report(&import_report)
        })?;
    }
    let import_scope = autov_contracts::observation::ObservationScope {
        actor: "observation-host".to_owned(),
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: Some(project_id.clone()),
    };
    match service.handle(HostRequest::GetImportObservation(
        autov_contracts::observation::ImportObservationRequest {
            scope: import_scope,
            job_id: job_id.clone(),
            max_evidence_refs: None,
        },
    )) {
        HostResponse::ImportObservation(observation) => {
            observation.validate()?;
            assert_eq!(observation.subject_id, "import-observation-host");
            assert_eq!(observation.domain_status, "imported");
            assert_eq!(
                observation.subject_kind,
                autov_contracts::observation::ObservationSubjectKind::ImportReport
            );
            assert!(observation
                .authorization_gaps
                .contains(&"import_rights_not_granted".to_owned()));
            assert!(observation
                .evidence_refs
                .contains(&import_report.content_hash.as_str().to_owned()));
            assert_eq!(
                observation.full_report_ref.as_deref(),
                Some("autov://import-reports/job-observation-host-failed")
            );
            assert!(observation.summary.contains("bytes=4096"));
        }
        other => panic!("get import observation Host API failed: {other:?}"),
    }
    let execution_one = autov_contracts::job::ExecutionRecord {
        job_id: job_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        node_id: autov_contracts::ids::NodeId::new("host-execution-node-1")?,
        attempt_no: 1,
        lease_epoch: 1,
        actual_provider: "provider-host-1".to_owned(),
        actual_route: "local".to_owned(),
        actual_cache_hit: false,
        input_output_hashes: vec![ContentHash::from_bytes(b"host-execution-input")],
        actual_duration_ms: Some(50),
        resource_use: None,
        billed_or_unknown_cost: 0,
        cost_unknown: false,
        diagnostic_refs: vec![ContentHash::from_bytes(b"host-execution-diag")],
        observed_dependencies: Vec::new(),
        cache_undeclared: false,
    };
    let execution_two = autov_contracts::job::ExecutionRecord {
        job_id: job_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        node_id: autov_contracts::ids::NodeId::new("host-execution-node-2")?,
        attempt_no: 1,
        lease_epoch: 1,
        actual_provider: "provider-host-2".to_owned(),
        actual_route: "remote".to_owned(),
        actual_cache_hit: true,
        input_output_hashes: vec![ContentHash::from_bytes(b"host-execution-output")],
        actual_duration_ms: Some(75),
        resource_use: None,
        billed_or_unknown_cost: -1,
        cost_unknown: true,
        diagnostic_refs: Vec::new(),
        observed_dependencies: Vec::new(),
        cache_undeclared: true,
    };
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        uow.transaction(&mut |repositories| {
            repositories
                .execution_records()
                .insert_execution_record(&execution_one, 1_000)?;
            repositories
                .execution_records()
                .insert_execution_record(&execution_two, 1_001)
        })?;
    }
    let execution_scope = autov_contracts::observation::ObservationScope {
        actor: "observation-host".to_owned(),
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: Some(project_id.clone()),
    };
    match service.handle(HostRequest::GetExecutionObservation(
        autov_contracts::observation::ExecutionObservationRequest {
            scope: execution_scope,
            job_id: job_id.clone(),
            max_evidence_refs: None,
        },
    )) {
        HostResponse::ExecutionObservation(observation) => {
            observation.validate()?;
            assert_eq!(observation.subject_id, "job-observation-host-failed");
            assert_eq!(observation.domain_status, "executed");
            assert_eq!(
                observation.subject_kind,
                autov_contracts::observation::ObservationSubjectKind::ExecutionRecord
            );
            assert!(observation.summary.contains("records=2"));
            assert!(observation.summary.contains("providers=2"));
            assert!(observation
                .unchecked_gaps
                .contains(&"execution_cost_unknown".to_owned()));
            assert!(observation
                .unchecked_gaps
                .contains(&"execution_cache_undeclared".to_owned()));
            assert!(observation
                .object_refs
                .contains(&"host-execution-node-1".to_owned()));
            assert!(observation.evidence_refs.contains(
                &ContentHash::from_bytes(b"host-execution-diag")
                    .as_str()
                    .to_owned()
            ));
            assert_eq!(
                observation.full_report_ref.as_deref(),
                Some("autov://jobs/job-observation-host-failed/execution-records")
            );
        }
        other => panic!("get execution observation Host API failed: {other:?}"),
    }
    let project = {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        let mut project = None;
        uow.transaction(&mut |repositories| {
            project = repositories.projects().get_project(&project_id)?;
            Ok(())
        })?;
        project
    };
    let head_revision_id = project
        .ok_or("project missing for preview observation")?
        .head_revision_id;
    let preview_scene = autov_contracts::ids::SceneId::new("observation-preview-host-scene")?;
    let preview_proposal = autov_contracts::proposal::ProposalRecord {
        proposal_id: autov_contracts::ids::ProposalId::new("observation-preview-host")?,
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        actor_id: "observation-host".to_owned(),
        base_revision_id: head_revision_id,
        targets: vec![autov_contracts::draft::DraftTarget::ProjectRoot],
        input_drafts: Vec::new(),
        commands: vec![CompositionCommand::AddScene {
            scene_id: preview_scene.clone(),
            duration: RationalTime::new(1, 1, 1)?,
        }],
        command_digest: ContentHash::from_bytes(b"observation-preview-host-command"),
        changed_objects: vec![autov_contracts::project::ChangedObject {
            kind: "scene".to_owned(),
            id: preview_scene.as_str().to_owned(),
        }],
        affected_scene_ids: vec![preview_scene],
        warnings: vec!["preview-host-warning".to_owned()],
        missing_requirements: vec!["preview-host-requirement".to_owned()],
        disposition: autov_contracts::proposal::ProposalDisposition::Pending,
        adopted_revision_id: None,
        adopted_unchanged: false,
        consumed_drafts: Vec::new(),
        adopted_changed_objects: Vec::new(),
        created_at_ms: 1_500,
        updated_at_ms: 1_501,
        recipe: None,
    };
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        uow.transaction(&mut |repositories| {
            repositories.projects().insert_proposal(&preview_proposal)
        })?;
    }
    let preview_scope = autov_contracts::observation::ObservationScope {
        actor: "observation-host".to_owned(),
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: Some(project_id.clone()),
    };
    match service.handle(HostRequest::GetPreviewObservation(
        autov_contracts::observation::PreviewObservationRequest {
            scope: preview_scope,
            proposal_id: preview_proposal.proposal_id.clone(),
            max_evidence_refs: None,
        },
    )) {
        HostResponse::PreviewObservation(observation) => {
            observation.validate()?;
            assert_eq!(observation.subject_id, "observation-preview-host");
            assert_eq!(observation.domain_status, "pending");
            assert_eq!(observation.review_state.as_deref(), Some("pending"));
            assert_eq!(
                observation.subject_kind,
                autov_contracts::observation::ObservationSubjectKind::ChangeImpactPreview
            );
            assert_eq!(observation.blocking_issues.len(), 1);
            assert_eq!(observation.blocking_issues[0].code, "missing_requirement");
            assert_eq!(
                observation.blocking_issues[0].message,
                "preview-host-requirement"
            );
            assert!(observation
                .unchecked_gaps
                .contains(&"preview_not_adopted".to_owned()));
            assert!(observation
                .evidence_refs
                .contains(&preview_proposal.command_digest.as_str().to_owned()));
            assert_eq!(
                observation.full_report_ref.as_deref(),
                Some("autov://proposals/observation-preview-host")
            );
            assert!(observation.summary.contains("warnings=1"));
            assert!(observation.summary.contains("missing_requirements=1"));
        }
        other => panic!("get preview observation Host API failed: {other:?}"),
    }
    let issue_scope = autov_contracts::observation::ObservationScope {
        actor: "observation-host".to_owned(),
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: Some(project_id.clone()),
    };
    match service.handle(HostRequest::GetIssueObservation(
        autov_contracts::observation::IssueObservationRequest {
            scope: issue_scope,
            revision_id: None,
            scopes: Vec::new(),
            max_evidence_refs: None,
        },
    )) {
        HostResponse::IssueObservation(observation) => {
            observation.validate()?;
            assert_eq!(
                observation.subject_kind,
                autov_contracts::observation::ObservationSubjectKind::IssueRecord
            );
            assert!(observation.summary.starts_with("checks issues="));
            assert!(observation.summary.contains("blocking="));
            assert!(observation.summary.contains("complete="));
            assert!(observation
                .full_report_ref
                .as_deref()
                .is_some_and(|reference| reference.starts_with("autov://check-snapshots/")));
            assert!(observation
                .object_refs
                .contains(&project_id.as_str().to_owned()));
        }
        other => panic!("get issue observation Host API failed: {other:?}"),
    }
    let host_artifact_id = autov_contracts::ids::ArtifactId::new("host-artifact-observation")?;
    let host_artifact_hash = ContentHash::from_bytes(b"host-artifact-observation-content");
    let host_artifact = autov_contracts::content::Artifact {
        artifact_id: host_artifact_id.clone(),
        content_hash: host_artifact_hash.clone(),
        media_type: "video/mp4".to_owned(),
        byte_len: 33,
        kind: autov_contracts::content::ArtifactKind::RenderedVideo,
        created_at_ms: 1_000,
    };
    let host_attempt = autov_contracts::job::JobNodeAttempt {
        job_id: job_id.clone(),
        plan_node_id: plan.contract.graph.nodes[0].node_id.clone(),
        attempt_no: 1,
        state: autov_contracts::job::AttemptState::Succeeded,
        lease_epoch: 1,
        lease_ref: None,
        checkpoint_ref: None,
        result_refs: vec![autov_contracts::content::ArtifactRef::new(
            host_artifact_id.clone(),
            host_artifact_hash.clone(),
        )],
        error: None,
        started_at_ms: Some(1_000),
        ended_at_ms: Some(1_001),
    };
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        uow.transaction(&mut |repositories| {
            repositories.content().insert_artifact(&host_artifact)?;
            repositories.jobs().insert_attempt(&host_attempt)
        })?;
    }
    let artifact_scope = autov_contracts::observation::ObservationScope {
        actor: "observation-host".to_owned(),
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: Some(project_id.clone()),
    };
    match service.handle(HostRequest::GetArtifactObservation(
        autov_contracts::observation::ArtifactObservationRequest {
            scope: artifact_scope,
            job_id: job_id.clone(),
            max_evidence_refs: None,
        },
    )) {
        HostResponse::ArtifactObservation(observation) => {
            observation.validate()?;
            assert_eq!(observation.subject_id, "job-observation-host-failed");
            assert_eq!(observation.domain_status, "failed");
            assert_eq!(
                observation.subject_kind,
                autov_contracts::observation::ObservationSubjectKind::ArtifactManifest
            );
            assert!(observation.summary.contains("references=1"));
            assert!(observation.summary.contains("resolved=1"));
            assert!(observation.summary.contains("missing=0"));
            assert!(observation
                .object_refs
                .contains(&host_artifact_id.as_str().to_owned()));
            assert!(observation
                .evidence_refs
                .contains(&host_artifact_hash.as_str().to_owned()));
            assert_eq!(
                observation.full_report_ref.as_deref(),
                Some("autov://jobs/job-observation-host-failed/artifact-manifest")
            );
        }
        other => panic!("get artifact observation Host API failed: {other:?}"),
    }
    let detail_scope = autov_contracts::observation::ObservationScope {
        actor: "observation-host".to_owned(),
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: Some(project_id),
    };
    let call_detail = |kind: autov_contracts::observation::ObservationSubjectKind,
                       subject_id: &str| {
        service.handle(HostRequest::GetObservationDetail(
            autov_contracts::observation::ObservationDetailRequest {
                scope: detail_scope.clone(),
                subject_kind: kind,
                subject_id: subject_id.to_owned(),
                revision_id: None,
                scopes: Vec::new(),
            },
        ))
    };
    match call_detail(
        autov_contracts::observation::ObservationSubjectKind::Job,
        "job-observation-host-failed",
    ) {
        HostResponse::ObservationDetail(detail) => match &detail.detail {
            autov_contracts::observation::ObservationDetailBody::Job { job } => {
                assert_eq!(job.job_id, job_id);
            }
            other => panic!("unexpected job detail: {other:?}"),
        },
        other => panic!("get job observation detail failed: {other:?}"),
    }
    match call_detail(
        autov_contracts::observation::ObservationSubjectKind::AcceptanceReport,
        "acceptance-observation-host",
    ) {
        HostResponse::ObservationDetail(detail) => match &detail.detail {
            autov_contracts::observation::ObservationDetailBody::AcceptanceReport { report } => {
                assert_eq!(report.acceptance_id.as_str(), "acceptance-observation-host");
            }
            other => panic!("unexpected acceptance detail: {other:?}"),
        },
        other => panic!("get acceptance observation detail failed: {other:?}"),
    }
    match call_detail(
        autov_contracts::observation::ObservationSubjectKind::ImportReport,
        "import-observation-host",
    ) {
        HostResponse::ObservationDetail(detail) => match &detail.detail {
            autov_contracts::observation::ObservationDetailBody::ImportReport { report } => {
                assert_eq!(report.import_id.as_str(), "import-observation-host");
            }
            other => panic!("unexpected import detail: {other:?}"),
        },
        other => panic!("get import observation detail failed: {other:?}"),
    }
    match call_detail(
        autov_contracts::observation::ObservationSubjectKind::ExecutionRecord,
        "job-observation-host-failed",
    ) {
        HostResponse::ObservationDetail(detail) => match &detail.detail {
            autov_contracts::observation::ObservationDetailBody::ExecutionRecords { records } => {
                assert_eq!(records.len(), 2);
            }
            other => panic!("unexpected execution detail: {other:?}"),
        },
        other => panic!("get execution observation detail failed: {other:?}"),
    }
    match call_detail(
        autov_contracts::observation::ObservationSubjectKind::ChangeImpactPreview,
        "observation-preview-host",
    ) {
        HostResponse::ObservationDetail(detail) => match &detail.detail {
            autov_contracts::observation::ObservationDetailBody::ChangeImpactPreview {
                proposal,
            } => {
                assert_eq!(proposal.proposal_id.as_str(), "observation-preview-host");
            }
            other => panic!("unexpected preview detail: {other:?}"),
        },
        other => panic!("get preview observation detail failed: {other:?}"),
    }
    match call_detail(
        autov_contracts::observation::ObservationSubjectKind::ArtifactManifest,
        "job-observation-host-failed",
    ) {
        HostResponse::ObservationDetail(detail) => match &detail.detail {
            autov_contracts::observation::ObservationDetailBody::ArtifactManifest {
                references,
                artifacts,
                ..
            } => {
                assert_eq!(references.len(), 1);
                assert_eq!(artifacts.len(), 1);
            }
            other => panic!("unexpected artifact detail: {other:?}"),
        },
        other => panic!("get artifact observation detail failed: {other:?}"),
    }
    let issue_subject_id = match service.handle(HostRequest::GetIssueObservation(
        autov_contracts::observation::IssueObservationRequest {
            scope: detail_scope.clone(),
            revision_id: None,
            scopes: Vec::new(),
            max_evidence_refs: None,
        },
    )) {
        HostResponse::IssueObservation(observation) => observation.subject_id,
        other => panic!("get issue observation for detail failed: {other:?}"),
    };
    match call_detail(
        autov_contracts::observation::ObservationSubjectKind::IssueRecord,
        &issue_subject_id,
    ) {
        HostResponse::ObservationDetail(detail) => match &detail.detail {
            autov_contracts::observation::ObservationDetailBody::CheckSnapshot { snapshot } => {
                assert_eq!(snapshot.input_digest.as_str(), issue_subject_id);
            }
            other => panic!("unexpected issue detail: {other:?}"),
        },
        other => panic!("get issue observation detail failed: {other:?}"),
    }
    let wrong_detail_scope = autov_contracts::observation::ObservationScope {
        project_id: Some(ProjectId::new("other-project")?),
        ..detail_scope.clone()
    };
    match service.handle(HostRequest::GetObservationDetail(
        autov_contracts::observation::ObservationDetailRequest {
            scope: wrong_detail_scope,
            subject_kind: autov_contracts::observation::ObservationSubjectKind::Job,
            subject_id: "job-observation-host-failed".to_owned(),
            revision_id: None,
            scopes: Vec::new(),
        },
    )) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::AuthorizationRequired),
        other => panic!("wrong-scope detail must be rejected: {other:?}"),
    }
    Ok(())
}

#[test]
fn agent_tool_loop_stops_after_repeated_failures_through_gateway(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("agent-tool-loop-failures")?;
    let service = service(&workspace);
    let (project_id, initial_revision) = create_project(&service)?;
    let run = autov_contracts::agent_run::AgentRunRecord::new(
        "run-loop-failures".to_owned(),
        project_id,
        initial_revision,
        autov_contracts::agent_run::AgentRunMode::Assisted,
        autov_contracts::agent_run::AgentRunLimits {
            max_steps: 10,
            max_elapsed_ms: 10_000,
            max_cost_units: 100,
            max_consecutive_failures: 2,
        },
        Vec::new(),
        1_000,
    )?;
    match service.handle(HostRequest::CreateAgentRun(Box::new(run.clone()))) {
        HostResponse::AgentRun(Some(saved)) => assert_eq!(saved, run),
        other => panic!("create AgentRun for loop test failed: {other:?}"),
    }
    let failing_call = || autov_contracts::mcp::McpToolCall {
        name: "cancel_job".to_owned(),
        arguments: serde_json::json!({ "job_id": "job-loop-missing" }),
    };
    for attempt in 0..2 {
        match service.handle(HostRequest::InvokeAgentTool {
            run_id: "run-loop-failures".to_owned(),
            call: failing_call(),
        }) {
            HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::NotFound),
            other => panic!("loop failure attempt {attempt} must return error: {other:?}"),
        }
    }
    match service.handle(HostRequest::GetAgentRun {
        run_id: "run-loop-failures".to_owned(),
    }) {
        HostResponse::AgentRun(Some(loaded)) => {
            assert_eq!(
                loaded.status,
                autov_contracts::agent_run::AgentRunStatus::Stopped
            );
            assert_eq!(
                loaded.stop_reason,
                Some(autov_contracts::agent_run::AgentRunStopReason::ConsecutiveFailures)
            );
            assert_eq!(loaded.usage.steps, 2);
            assert_eq!(loaded.usage.consecutive_failures, 2);
            assert_eq!(loaded.tool_calls.len(), 2);
            assert!(loaded
                .tool_calls
                .iter()
                .all(|audit| audit.tool_name == "cancel_job"
                    && !audit.succeeded
                    && audit.error_code.as_deref() == Some("not_found")));
        }
        other => panic!("get stopped AgentRun failed: {other:?}"),
    }
    match service.handle(HostRequest::InvokeAgentTool {
        run_id: "run-loop-failures".to_owned(),
        call: failing_call(),
    }) {
        HostResponse::Error(error) => {
            assert_eq!(error.code, ErrorCode::ValidationFailed);
            assert_eq!(error.stage.as_deref(), Some("tool_gateway"));
            assert!(error.message.contains("agent run is not running"));
        }
        other => panic!("stopped AgentRun must reject further tool calls: {other:?}"),
    }
    match service.handle(HostRequest::GetAgentRun {
        run_id: "run-loop-failures".to_owned(),
    }) {
        HostResponse::AgentRun(Some(loaded)) => {
            assert_eq!(loaded.usage.steps, 2);
            assert_eq!(loaded.tool_calls.len(), 2);
        }
        other => panic!("get AgentRun after stopped rejection failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn agent_tool_audit_links_preview_proposal_and_adopted_revision(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("agent-tool-audit-refs")?;
    let service = service(&workspace);
    let (project_id, initial_revision) = create_project(&service)?;
    let run = autov_contracts::agent_run::AgentRunRecord::new(
        "run-tool-audit-refs".to_owned(),
        project_id.clone(),
        initial_revision.clone(),
        autov_contracts::agent_run::AgentRunMode::Assisted,
        autov_contracts::agent_run::AgentRunLimits {
            max_steps: 5,
            max_elapsed_ms: 10_000,
            max_cost_units: 100,
            max_consecutive_failures: 3,
        },
        Vec::new(),
        1_000,
    )?;
    match service.handle(HostRequest::CreateAgentRun(Box::new(run.clone()))) {
        HostResponse::AgentRun(Some(saved)) => assert_eq!(saved, run),
        other => panic!("create AgentRun for audit refs failed: {other:?}"),
    }
    let preview_request = autov_contracts::proposal::PreviewChangeRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        actor_id: "agent-audit".to_owned(),
        base_revision_id: initial_revision.clone(),
        targets: vec![autov_contracts::draft::DraftTarget::ProjectRoot],
        input_drafts: Vec::new(),
        commands: vec![CompositionCommand::AddTrack {
            track: Track {
                id: TrackId::new("gateway-audit-track")?,
                kind: TrackKind::Overlay,
                z_order: 0,
                muted: false,
                locked: false,
                items: Vec::new(),
            },
        }],
    };
    let proposal_id = match service.handle(HostRequest::InvokeAgentTool {
        run_id: "run-tool-audit-refs".to_owned(),
        call: autov_contracts::mcp::McpToolCall {
            name: "preview_change".to_owned(),
            arguments: serde_json::to_value(&preview_request)?,
        },
    }) {
        HostResponse::AgentToolCall(outcome) => {
            let proposal_id = match &*outcome.response {
                HostResponse::ProposalPreview(result) => result.proposal_id.clone(),
                other => panic!("preview_change tool must return ProposalPreview: {other:?}"),
            };
            assert_eq!(outcome.run.usage.steps, 1);
            assert_eq!(outcome.run.tool_calls.len(), 1);
            assert_eq!(outcome.run.tool_calls[0].tool_name, "preview_change");
            assert!(outcome.run.tool_calls[0].succeeded);
            assert_eq!(
                outcome.run.tool_calls[0].proposal_id,
                Some(proposal_id.clone())
            );
            assert_eq!(outcome.run.tool_calls[0].revision_id, None);
            proposal_id
        }
        other => panic!("preview_change via agent tool failed: {other:?}"),
    };
    let adopt_request = autov_contracts::proposal::AdoptProposalRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        actor_id: "agent-audit".to_owned(),
        proposal_id: proposal_id.clone(),
        expected_base_revision_id: initial_revision.clone(),
        expected_input_drafts: Vec::new(),
        idempotency_key: "gateway-audit-adopt-1".to_owned(),
    };
    match service.handle(HostRequest::InvokeAgentTool {
        run_id: "run-tool-audit-refs".to_owned(),
        call: autov_contracts::mcp::McpToolCall {
            name: "adopt_proposal".to_owned(),
            arguments: serde_json::to_value(&adopt_request)?,
        },
    }) {
        HostResponse::AgentToolCall(outcome) => {
            let adopted_revision_id = match &*outcome.response {
                HostResponse::ProposalAdopted(result) => {
                    assert_eq!(result.proposal.proposal_id, proposal_id);
                    assert!(result.revision.is_some());
                    result
                        .revision
                        .as_ref()
                        .map(|revision| revision.revision_id.clone())
                        .expect("adopted revision")
                }
                other => panic!("adopt_proposal tool must return ProposalAdopted: {other:?}"),
            };
            assert_ne!(adopted_revision_id, initial_revision);
            assert_eq!(outcome.run.usage.steps, 2);
            assert_eq!(outcome.run.tool_calls.len(), 2);
            let audit = &outcome.run.tool_calls[1];
            assert_eq!(audit.tool_name, "adopt_proposal");
            assert!(audit.succeeded);
            assert_eq!(audit.proposal_id, Some(proposal_id.clone()));
            assert_eq!(audit.revision_id, Some(adopted_revision_id.clone()));
            assert_eq!(audit.error_code, None);
            assert_eq!(project_head(&service, &project_id), adopted_revision_id);
        }
        other => panic!("adopt_proposal via agent tool failed: {other:?}"),
    }
    match service.handle(HostRequest::GetAgentRun {
        run_id: "run-tool-audit-refs".to_owned(),
    }) {
        HostResponse::AgentRun(Some(loaded)) => {
            assert_eq!(loaded.tool_calls.len(), 2);
            assert_eq!(loaded.tool_calls[0].proposal_id, Some(proposal_id));
            assert!(loaded.tool_calls[1].revision_id.is_some());
        }
        other => panic!("get AgentRun audit refs failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn recipe_pack_document_registers_lists_and_persists() -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("recipe-pack-document")?;
    let service = service(&workspace);
    let manifest = autov_contracts::recipe::RecipeManifest {
        schema_version: autov_contracts::recipe::RECIPE_SCHEMA_VERSION,
        recipe_id: "recipe.training.host".to_owned(),
        version: "1.0.0".to_owned(),
        title: "Host recipe".to_owned(),
        summary: "Reviewed recipe registered through Host".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: vec!["script".to_owned()],
        allowed_features: std::collections::BTreeSet::from(["2d".to_owned()]),
        components: vec![autov_contracts::recipe::RecipeComponentPin {
            pack_id: PackId::new("recipe.component.host")?,
            version: "1.0.0".to_owned(),
            component_id: "title-card".to_owned(),
        }],
        scenes: Vec::new(),
        optional_branches: vec![autov_contracts::recipe::RecipeOptionalBranch {
            branch_id: "existing-narration".to_owned(),
            description: "Reuse adopted narration".to_owned(),
            kind: autov_contracts::recipe::RecipeBranchKind::Note,
        }],
        prerequisites: Vec::new(),
    };
    let manifest_path = workspace.path.join("recipe-host.json");
    std::fs::write(&manifest_path, serde_json::to_vec(&manifest)?)?;
    let request =
        HostRequest::RegisterPackDocument(autov_contracts::api::RegisterPackDocumentRequest {
            kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
            source_path: manifest_path.to_string_lossy().into_owned(),
            review_ref: "review:recipe-host@1".to_owned(),
        });
    match service.handle(request.clone()) {
        HostResponse::Error(error) => {
            assert_eq!(error.code, ErrorCode::AuthorizationRequired);
            assert_eq!(error.stage.as_deref(), Some("host.approval"));
        }
        other => panic!("untrusted recipe registration must be rejected: {other:?}"),
    }
    let registered = match service.handle_for_client(
        request.clone(),
        Some(std::path::Path::new(&std::env::current_exe()?)),
    ) {
        HostResponse::PackDocument(Some(registered)) => registered,
        other => panic!("register recipe pack document failed: {other:?}"),
    };
    assert_eq!(
        registered.kind,
        autov_contracts::pack_document::PackDocumentKind::Recipe
    );
    assert_eq!(registered.pack_id.as_str(), "recipe.training.host");
    assert_eq!(registered.version, "1.0.0");
    assert_eq!(registered.content_hash, manifest.canonical_hash()?);
    assert_eq!(registered.recipe_manifest()?, manifest);
    match service.handle_for_client(
        request,
        Some(std::path::Path::new(&std::env::current_exe()?)),
    ) {
        HostResponse::PackDocument(Some(repeated)) => assert_eq!(repeated, registered),
        other => panic!("idempotent recipe registration failed: {other:?}"),
    }
    let mut changed = manifest.clone();
    changed.title = "Changed recipe title".to_owned();
    let changed_path = workspace.path.join("recipe-host-changed.json");
    std::fs::write(&changed_path, serde_json::to_vec(&changed)?)?;
    match service.handle_for_client(
        HostRequest::RegisterPackDocument(autov_contracts::api::RegisterPackDocumentRequest {
            kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
            source_path: changed_path.to_string_lossy().into_owned(),
            review_ref: "review:recipe-host@1-changed".to_owned(),
        }),
        Some(std::path::Path::new(&std::env::current_exe()?)),
    ) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::AlreadyExists),
        other => panic!("changed same-version recipe must be rejected: {other:?}"),
    }
    let list_request =
        HostRequest::ListPackDocuments(autov_contracts::api::ListPackDocumentsRequest {
            kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
        });
    match service.handle(list_request.clone()) {
        HostResponse::PackDocuments(documents) => {
            assert_eq!(documents, vec![registered.clone()]);
        }
        other => panic!("list recipe pack documents failed: {other:?}"),
    }
    match service.handle(HostRequest::GetPackDocument(
        autov_contracts::api::GetPackDocumentRequest {
            kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
            pack_id: PackId::new(&manifest.recipe_id)?,
            version: manifest.version.clone(),
        },
    )) {
        HostResponse::PackDocument(Some(document)) => {
            assert_eq!(document, registered);
            assert_eq!(document.recipe_manifest()?, manifest);
        }
        other => panic!("get recipe pack document failed: {other:?}"),
    }
    drop(service);
    let reopened = self::service(&workspace);
    match reopened.handle(list_request) {
        HostResponse::PackDocuments(documents) => assert_eq!(documents, vec![registered]),
        other => panic!("reopened recipe pack document list failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn recipe_candidate_retrieval_reports_structured_gaps_and_orders_ready_first(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("recipe-candidates")?;
    let service = service(&workspace);
    let pack_path = write_manifest(&workspace, "recipe-candidate-pack.json", &manifest());
    register_pack(
        &service,
        &pack_path,
        "review:pack-card@1",
        &std::env::current_exe()?,
    )?;
    let mut model_pack = manifest();
    model_pack.pack_id = PackId::new("pack-model-3d")?;
    model_pack.allowed_features = BTreeSet::from(["3d".to_owned()]);
    model_pack.components[0].component_id = "model".to_owned();
    model_pack.components[0].required_features = BTreeSet::from(["3d".to_owned()]);
    let model_path = write_manifest(&workspace, "recipe-candidate-model-pack.json", &model_pack);
    register_pack(
        &service,
        &model_path,
        "review:pack-model-3d@1",
        &std::env::current_exe()?,
    )?;
    let card_pin = autov_contracts::recipe::RecipeComponentPin {
        pack_id: PackId::new("pack-card")?,
        version: "1.0.0".to_owned(),
        component_id: "card".to_owned(),
    };
    let model_pin = autov_contracts::recipe::RecipeComponentPin {
        pack_id: PackId::new("pack-model-3d")?,
        version: "1.0.0".to_owned(),
        component_id: "model".to_owned(),
    };
    let missing_pin = autov_contracts::recipe::RecipeComponentPin {
        pack_id: PackId::new("pack-missing")?,
        version: "1.0.0".to_owned(),
        component_id: "missing".to_owned(),
    };
    let make_recipe = |id: &str,
                       tags: &[&str],
                       inputs: &[&str],
                       features: &[&str],
                       components: Vec<autov_contracts::recipe::RecipeComponentPin>|
     -> autov_contracts::recipe::RecipeManifest {
        autov_contracts::recipe::RecipeManifest {
            schema_version: autov_contracts::recipe::RECIPE_SCHEMA_VERSION,
            recipe_id: id.to_owned(),
            version: "1.0.0".to_owned(),
            title: format!("{id} title"),
            summary: format!("{id} summary"),
            scenario_tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
            required_inputs: inputs.iter().map(|input| (*input).to_owned()).collect(),
            allowed_features: features
                .iter()
                .map(|feature| (*feature).to_owned())
                .collect(),
            components,
            scenes: Vec::new(),
            optional_branches: Vec::new(),
            prerequisites: Vec::new(),
        }
    };
    let register_recipe = |name: &str,
                           recipe: &autov_contracts::recipe::RecipeManifest|
     -> Result<
        autov_contracts::pack_document::RegisteredPackDocument,
        Box<dyn std::error::Error>,
    > {
        let path = workspace.path.join(name);
        std::fs::write(&path, serde_json::to_vec(recipe)?)?;
        match service.handle_for_client(
            HostRequest::RegisterPackDocument(autov_contracts::api::RegisterPackDocumentRequest {
                kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
                source_path: path.to_string_lossy().into_owned(),
                review_ref: format!("review:{name}@1"),
            }),
            Some(std::path::Path::new(&std::env::current_exe()?)),
        ) {
            HostResponse::PackDocument(Some(document)) => Ok(document),
            HostResponse::Error(error) => Err(Box::new(error)),
            other => Err(format!("register recipe {name} failed: {other:?}").into()),
        }
    };
    let training_ready = register_recipe(
        "recipe-training-ready.json",
        &make_recipe(
            "recipe.training.ready",
            &["training"],
            &["script"],
            &["2d"],
            vec![card_pin.clone()],
        ),
    )?;
    let training_gaps = register_recipe(
        "recipe-training-gaps.json",
        &make_recipe(
            "recipe.training.gaps",
            &["training"],
            &["script", "broll"],
            &["2d", "3d"],
            vec![card_pin.clone(), model_pin, missing_pin.clone()],
        ),
    )?;
    register_recipe(
        "recipe-marketing-ready.json",
        &make_recipe(
            "recipe.marketing.ready",
            &["marketing"],
            &["product-sheet"],
            &["2d"],
            vec![card_pin],
        ),
    )?;
    let query = autov_contracts::recipe::RecipeCandidateQuery {
        scenario_tags: vec!["training".to_owned()],
        available_inputs: vec!["script".to_owned()],
        available_features: BTreeSet::from(["2d".to_owned()]),
    };
    let candidates = match service.handle(HostRequest::FindRecipeCandidates(query.clone())) {
        HostResponse::RecipeCandidates(candidates) => candidates,
        other => panic!("find recipe candidates failed: {other:?}"),
    };
    assert_eq!(candidates.len(), 2);
    let ready = &candidates[0];
    assert_eq!(ready.manifest.recipe_id, "recipe.training.ready");
    assert_eq!(ready.content_hash, training_ready.content_hash);
    assert!(ready.ready);
    assert_eq!(ready.matched_scenario_tags, vec!["training"]);
    assert!(ready.missing_inputs.is_empty());
    assert!(ready.unavailable_features.is_empty());
    assert!(ready.missing_components.is_empty());
    let gaps = &candidates[1];
    assert_eq!(gaps.manifest.recipe_id, "recipe.training.gaps");
    assert_eq!(gaps.content_hash, training_gaps.content_hash);
    assert!(!gaps.ready);
    assert_eq!(gaps.missing_inputs, vec!["broll"]);
    assert_eq!(gaps.unavailable_features, vec!["3d"]);
    assert_eq!(gaps.missing_components, vec![missing_pin.clone()]);
    let both = match service.handle(HostRequest::FindRecipeCandidates(
        autov_contracts::recipe::RecipeCandidateQuery {
            scenario_tags: vec!["training".to_owned(), "marketing".to_owned()],
            available_inputs: vec!["script".to_owned(), "product-sheet".to_owned()],
            available_features: BTreeSet::from(["2d".to_owned()]),
        },
    )) {
        HostResponse::RecipeCandidates(candidates) => candidates,
        other => panic!("find mixed recipe candidates failed: {other:?}"),
    };
    assert_eq!(
        both.iter()
            .map(|candidate| candidate.manifest.recipe_id.as_str())
            .collect::<Vec<_>>(),
        vec![
            "recipe.marketing.ready",
            "recipe.training.ready",
            "recipe.training.gaps"
        ]
    );
    let unknown = match service.handle(HostRequest::FindRecipeCandidates(
        autov_contracts::recipe::RecipeCandidateQuery {
            scenario_tags: vec!["unknown".to_owned()],
            available_inputs: Vec::new(),
            available_features: BTreeSet::from(["2d".to_owned()]),
        },
    )) {
        HostResponse::RecipeCandidates(candidates) => candidates,
        other => panic!("find unknown recipe candidates failed: {other:?}"),
    };
    assert!(unknown.is_empty());
    let select = |actor: &str| match service.handle(HostRequest::SelectRecipe(
        autov_contracts::recipe::RecipeSelectionRequest {
            actor_id: actor.to_owned(),
            scenario_tags: vec!["training".to_owned(), "marketing".to_owned()],
            available_inputs: vec!["script".to_owned(), "product-sheet".to_owned()],
            available_features: BTreeSet::from(["2d".to_owned()]),
        },
    )) {
        HostResponse::RecipeSelection(selection) => selection,
        other => panic!("select recipe failed: {other:?}"),
    };
    let selection = select("planner");
    assert_eq!(
        selection
            .selected
            .as_ref()
            .map(|candidate| candidate.manifest.recipe_id.as_str()),
        Some("recipe.marketing.ready")
    );
    assert_eq!(selection.preferred_recipe_id, None);
    assert!(!selection.preference_applied);
    assert_eq!(selection.candidates.len(), 3);
    for (value, enabled) in [
        ("recipe.training.ready", true),
        ("recipe.training.gaps", true),
        ("recipe.training.ready", false),
    ] {
        match service.handle(HostRequest::SaveUserPreference(
            autov_contracts::settings::SaveUserPreferenceRequest {
                preference_id: "pref-recipe-planner".to_owned(),
                actor_id: "planner".to_owned(),
                key: autov_contracts::recipe::PREFERRED_RECIPE_PREFERENCE_KEY.to_owned(),
                value: value.to_owned(),
                enabled,
            },
        )) {
            HostResponse::UserPreference(_) => {}
            other => panic!("save recipe preference failed: {other:?}"),
        }
        let selection = select("planner");
        match value {
            "recipe.training.ready" if enabled => {
                assert_eq!(
                    selection
                        .selected
                        .as_ref()
                        .map(|candidate| candidate.manifest.recipe_id.as_str()),
                    Some("recipe.training.ready")
                );
                assert_eq!(
                    selection.preferred_recipe_id.as_deref(),
                    Some("recipe.training.ready")
                );
                assert!(selection.preference_applied);
                assert_eq!(
                    selection
                        .candidates
                        .iter()
                        .map(|candidate| candidate.manifest.recipe_id.as_str())
                        .collect::<Vec<_>>(),
                    vec![
                        "recipe.marketing.ready",
                        "recipe.training.ready",
                        "recipe.training.gaps"
                    ]
                );
            }
            "recipe.training.gaps" => {
                assert_eq!(
                    selection
                        .selected
                        .as_ref()
                        .map(|candidate| candidate.manifest.recipe_id.as_str()),
                    Some("recipe.marketing.ready")
                );
                assert_eq!(
                    selection.preferred_recipe_id.as_deref(),
                    Some("recipe.training.gaps")
                );
                assert!(!selection.preference_applied);
            }
            _ => {
                assert_eq!(
                    selection
                        .selected
                        .as_ref()
                        .map(|candidate| candidate.manifest.recipe_id.as_str()),
                    Some("recipe.marketing.ready")
                );
                assert_eq!(selection.preferred_recipe_id, None);
                assert!(!selection.preference_applied);
            }
        }
    }
    let other_actor = select("other-planner");
    assert_eq!(
        other_actor
            .selected
            .as_ref()
            .map(|candidate| candidate.manifest.recipe_id.as_str()),
        Some("recipe.marketing.ready")
    );
    assert_eq!(other_actor.preferred_recipe_id, None);
    assert!(!other_actor.preference_applied);
    let mut empty_tags = query;
    empty_tags.scenario_tags.clear();
    match service.handle(HostRequest::FindRecipeCandidates(empty_tags)) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::ValidationFailed),
        other => panic!("empty recipe candidate query must be rejected: {other:?}"),
    }
    Ok(())
}

#[test]
fn recipe_slot_resolution_fills_defaults_and_reports_host_gaps(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("recipe-slot-resolution")?;
    let service = service(&workspace);
    let pack_path = write_manifest(&workspace, "recipe-slot-pack.json", &manifest());
    register_pack(
        &service,
        &pack_path,
        "review:pack-card@1",
        &std::env::current_exe()?,
    )?;
    let recipe = autov_contracts::recipe::RecipeManifest {
        schema_version: autov_contracts::recipe::RECIPE_SCHEMA_VERSION,
        recipe_id: "recipe.slots.host".to_owned(),
        version: "1.0.0".to_owned(),
        title: "Slot recipe".to_owned(),
        summary: "Recipe used to resolve component slots".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: vec!["script".to_owned()],
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![autov_contracts::recipe::RecipeComponentPin {
            pack_id: PackId::new("pack-card")?,
            version: "1.0.0".to_owned(),
            component_id: "card".to_owned(),
        }],
        scenes: Vec::new(),
        optional_branches: Vec::new(),
        prerequisites: Vec::new(),
    };
    let recipe_path = workspace.path.join("recipe-slots-host.json");
    std::fs::write(&recipe_path, serde_json::to_vec(&recipe)?)?;
    let registered = match service.handle_for_client(
        HostRequest::RegisterPackDocument(autov_contracts::api::RegisterPackDocumentRequest {
            kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
            source_path: recipe_path.to_string_lossy().into_owned(),
            review_ref: "review:recipe-slots@1".to_owned(),
        }),
        Some(std::path::Path::new(&std::env::current_exe()?)),
    ) {
        HostResponse::PackDocument(Some(document)) => document,
        other => panic!("register slot recipe failed: {other:?}"),
    };
    let assignment = |slot_name: &str, value: ComponentSlotValue| {
        autov_contracts::recipe::RecipeSlotAssignment {
            pack_id: PackId::new("pack-card").expect("pack id"),
            version: "1.0.0".to_owned(),
            component_id: "card".to_owned(),
            slot_name: slot_name.to_owned(),
            value,
        }
    };
    let resolved = match service.handle(HostRequest::ResolveRecipeSlots(
        autov_contracts::recipe::RecipeSlotResolutionRequest {
            recipe_id: recipe.recipe_id.clone(),
            version: recipe.version.clone(),
            assignments: vec![
                assignment(
                    "headline",
                    ComponentSlotValue::Text {
                        text: "Course introduction".to_owned(),
                    },
                ),
                assignment("count", ComponentSlotValue::Number { value: 3.0 }),
            ],
        },
    )) {
        HostResponse::RecipeSlotResolution(resolution) => resolution,
        other => panic!("resolve recipe slots failed: {other:?}"),
    };
    assert_eq!(resolved.recipe_id, recipe.recipe_id);
    assert_eq!(resolved.version, recipe.version);
    assert_eq!(resolved.recipe_hash, registered.content_hash);
    assert!(resolved.ready);
    assert_eq!(resolved.components.len(), 1);
    let binding = &resolved.components[0];
    assert_eq!(binding.component.pack_id, PackId::new("pack-card")?);
    assert_eq!(binding.component.version, "1.0.0");
    assert_eq!(binding.component.component_id, "card");
    assert_eq!(binding.defaulted_slots, vec!["title"]);
    assert!(binding.missing_required_slots.is_empty());
    assert_eq!(
        binding.slot_values.get("title"),
        Some(&ComponentSlotValue::Text {
            text: "Untitled".to_owned(),
        })
    );
    assert_eq!(
        binding.slot_values.get("headline"),
        Some(&ComponentSlotValue::Text {
            text: "Course introduction".to_owned(),
        })
    );
    assert_eq!(
        binding.slot_values.get("count"),
        Some(&ComponentSlotValue::Number { value: 3.0 })
    );
    assert!(!binding.slot_values.contains_key("dataset"));
    let missing = match service.handle(HostRequest::ResolveRecipeSlots(
        autov_contracts::recipe::RecipeSlotResolutionRequest {
            recipe_id: recipe.recipe_id.clone(),
            version: recipe.version.clone(),
            assignments: vec![assignment(
                "title",
                ComponentSlotValue::Text {
                    text: "Custom title".to_owned(),
                },
            )],
        },
    )) {
        HostResponse::RecipeSlotResolution(resolution) => resolution,
        other => panic!("resolve recipe slots with gap failed: {other:?}"),
    };
    assert!(!missing.ready);
    let missing_binding = &missing.components[0];
    assert!(missing_binding.defaulted_slots.is_empty());
    assert_eq!(missing_binding.missing_required_slots, vec!["headline"]);
    assert_eq!(
        missing_binding.slot_values.get("title"),
        Some(&ComponentSlotValue::Text {
            text: "Custom title".to_owned(),
        })
    );
    for (assignments, expected_code) in [
        (
            vec![assignment(
                "count",
                ComponentSlotValue::Number { value: 11.0 },
            )],
            ErrorCode::ValidationFailed,
        ),
        (
            vec![assignment(
                "unknown-slot",
                ComponentSlotValue::Text {
                    text: "not declared".to_owned(),
                },
            )],
            ErrorCode::ValidationFailed,
        ),
    ] {
        match service.handle(HostRequest::ResolveRecipeSlots(
            autov_contracts::recipe::RecipeSlotResolutionRequest {
                recipe_id: recipe.recipe_id.clone(),
                version: recipe.version.clone(),
                assignments,
            },
        )) {
            HostResponse::Error(error) => assert_eq!(error.code, expected_code),
            other => panic!("invalid recipe slots must be rejected: {other:?}"),
        }
    }
    match service.handle(HostRequest::ResolveRecipeSlots(
        autov_contracts::recipe::RecipeSlotResolutionRequest {
            recipe_id: "recipe.slots.missing".to_owned(),
            version: "1.0.0".to_owned(),
            assignments: Vec::new(),
        },
    )) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::NotFound),
        other => panic!("unknown slot recipe must be rejected: {other:?}"),
    }
    Ok(())
}

#[test]
fn recipe_proposal_previews_fixed_commands_and_adopts_a_revision(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("recipe-proposal-adopt")?;
    let service = service(&workspace);
    let pack_path = write_manifest(&workspace, "recipe-proposal-pack.json", &manifest());
    let component_pack = register_pack(
        &service,
        &pack_path,
        "review:pack-card@1",
        &std::env::current_exe()?,
    )?;
    let (project_id, initial_revision) = create_project(&service)?;
    let card_pin = autov_contracts::recipe::RecipeComponentPin {
        pack_id: PackId::new("pack-card")?,
        version: "1.0.0".to_owned(),
        component_id: "card".to_owned(),
    };
    let recipe = autov_contracts::recipe::RecipeManifest {
        schema_version: autov_contracts::recipe::RECIPE_SCHEMA_VERSION,
        recipe_id: "recipe.proposal.host".to_owned(),
        version: "1.0.0".to_owned(),
        title: "Proposal recipe".to_owned(),
        summary: "Fixed one-scene recipe used to preview and adopt a proposal".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: vec!["script".to_owned()],
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![card_pin.clone()],
        scenes: vec![autov_contracts::recipe::RecipeScene {
            scene_key: "intro".to_owned(),
            duration: RationalTime::from_seconds(3),
            components: vec![card_pin.clone()],
        }],
        optional_branches: Vec::new(),
        prerequisites: Vec::new(),
    };
    let recipe_path = workspace.path.join("recipe-proposal-host.json");
    std::fs::write(&recipe_path, serde_json::to_vec(&recipe)?)?;
    let registered = match service.handle_for_client(
        HostRequest::RegisterPackDocument(autov_contracts::api::RegisterPackDocumentRequest {
            kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
            source_path: recipe_path.to_string_lossy().into_owned(),
            review_ref: "review:recipe-proposal@1".to_owned(),
        }),
        Some(std::path::Path::new(&std::env::current_exe()?)),
    ) {
        HostResponse::PackDocument(Some(document)) => document,
        other => panic!("register proposal recipe failed: {other:?}"),
    };
    let request = autov_contracts::recipe::RecipeProposalRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        actor_id: "recipe-planner".to_owned(),
        base_revision_id: initial_revision.clone(),
        recipe_id: recipe.recipe_id.clone(),
        recipe_version: recipe.version.clone(),
        slot_assignments: vec![autov_contracts::recipe::RecipeSlotAssignment {
            pack_id: card_pin.pack_id.clone(),
            version: card_pin.version.clone(),
            component_id: card_pin.component_id.clone(),
            slot_name: "headline".to_owned(),
            value: ComponentSlotValue::Text {
                text: "Course introduction".to_owned(),
            },
        }],
        branch_selections: Vec::new(),
    };
    let preview = match service.handle(HostRequest::PreviewRecipeProposal(request.clone())) {
        HostResponse::RecipeProposalPreview(preview) => preview,
        other => panic!("preview recipe proposal failed: {other:?}"),
    };
    assert_eq!(preview.recipe_id, recipe.recipe_id);
    assert_eq!(preview.recipe_version, recipe.version);
    assert_eq!(preview.recipe_hash, registered.content_hash);
    let expected_provenance = autov_contracts::proposal::RecipeProposalProvenance {
        recipe_id: recipe.recipe_id.clone(),
        recipe_version: recipe.version.clone(),
        recipe_hash: registered.content_hash.clone(),
    };
    assert_eq!(preview.proposal.recipe.as_ref(), Some(&expected_provenance));
    assert_eq!(preview.scene_ids.len(), 1);
    assert_eq!(preview.component_instance_ids.len(), 1);
    assert_eq!(
        preview.proposal.disposition,
        autov_contracts::proposal::ProposalDisposition::Pending
    );
    assert_eq!(preview.proposal.base_revision_id, initial_revision);
    assert_eq!(
        preview.proposal.targets,
        vec![autov_contracts::draft::DraftTarget::ProjectRoot]
    );
    assert_eq!(preview.proposal.affected_scene_ids, preview.scene_ids);
    assert_eq!(preview.commands.len(), 3);
    match &preview.commands[0] {
        CompositionCommand::AddScene { scene_id, duration } => {
            assert_eq!(scene_id, &preview.scene_ids[0]);
            assert_eq!(*duration, RationalTime::from_seconds(3));
        }
        other => panic!("first recipe command must add the fixed scene: {other:?}"),
    }
    match &preview.commands[1] {
        CompositionCommand::SetPrimaryPlacement {
            placement:
                PlacementMode::Sequential {
                    ordered_refs,
                    constraints,
                },
        } => {
            assert_eq!(ordered_refs, &preview.scene_ids);
            assert!(constraints.is_empty());
        }
        other => panic!("second recipe command must place the fixed scenes: {other:?}"),
    }
    match &preview.commands[2] {
        CompositionCommand::InstantiateComponent { instance } => {
            assert_eq!(instance.instance_id, preview.component_instance_ids[0]);
            assert_eq!(instance.scene_id, preview.scene_ids[0]);
            assert_eq!(instance.component_id, "card");
            assert_eq!(instance.pack_id, card_pin.pack_id);
            assert_eq!(instance.pack_version, "1.0.0");
            assert_eq!(instance.pack_hash, component_pack.content_hash);
            assert_eq!(
                instance.slot_values.get("title"),
                Some(&ComponentSlotValue::Text {
                    text: "Untitled".to_owned(),
                })
            );
            assert_eq!(
                instance.slot_values.get("headline"),
                Some(&ComponentSlotValue::Text {
                    text: "Course introduction".to_owned(),
                })
            );
        }
        other => panic!("third recipe command must instantiate the declared component: {other:?}"),
    }
    let adopted = match service.handle(HostRequest::AdoptProposal(
        autov_contracts::proposal::AdoptProposalRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: project_id.clone(),
            actor_id: "recipe-planner".to_owned(),
            proposal_id: preview.proposal.proposal_id.clone(),
            expected_base_revision_id: initial_revision.clone(),
            expected_input_drafts: Vec::new(),
            idempotency_key: "recipe-proposal-adopt".to_owned(),
        },
    )) {
        HostResponse::ProposalAdopted(adopted) => adopted,
        other => panic!("adopt recipe proposal failed: {other:?}"),
    };
    assert_eq!(
        adopted.proposal.disposition,
        autov_contracts::proposal::ProposalDisposition::Adopted
    );
    assert_eq!(adopted.proposal.recipe, Some(expected_provenance));
    let revision = adopted
        .revision
        .ok_or("adopted recipe proposal must create a revision")?;
    assert_ne!(revision.revision_id, initial_revision);
    assert_eq!(revision.pack_document_pins.len(), 1);
    let recipe_pin = &revision.pack_document_pins[0];
    assert_eq!(
        recipe_pin.kind,
        autov_contracts::pack_document::PackDocumentKind::Recipe
    );
    assert_eq!(recipe_pin.pack_id.as_str(), recipe.recipe_id);
    assert_eq!(recipe_pin.version, recipe.version);
    assert_eq!(recipe_pin.content_hash, registered.content_hash);
    assert_eq!(revision.composition.scenes.len(), 1);
    assert_eq!(revision.composition.scenes[0].id, preview.scene_ids[0]);
    assert_eq!(
        revision.composition.scenes[0].duration,
        DurationSpec::Fixed {
            duration: RationalTime::from_seconds(3)
        }
    );
    assert_eq!(revision.composition.components.len(), 1);
    assert_eq!(
        revision.composition.components[0].instance_id,
        preview.component_instance_ids[0]
    );
    assert_eq!(
        revision.composition.components[0]
            .slot_values
            .get("headline"),
        Some(&ComponentSlotValue::Text {
            text: "Course introduction".to_owned(),
        })
    );
    assert_eq!(
        revision.composition.primary_scene_track.placement,
        PlacementMode::Sequential {
            ordered_refs: preview.scene_ids.clone(),
            constraints: Vec::new(),
        }
    );
    let plan = match service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id: project_id.clone(),
            revision_id: Some(revision.revision_id.clone()),
            fps: Fps::new(30, 1)?,
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,
        },
    )) {
        HostResponse::Plan(plan) => plan,
        other => panic!("recipe production plan failed: {other:?}"),
    };
    let render_spec = plan
        .contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::RenderScene2D { spec } => Some(spec.as_ref()),
            _ => None,
        })
        .expect("recipe render node");
    assert!(render_spec.composition.components.is_empty());
    assert_eq!(render_spec.composition.scenes.len(), 1);
    assert_eq!(render_spec.composition.scenes[0].layers.len(), 3);
    assert_eq!(
        plan.contract
            .input_asset_hashes
            .get("component-pack:pack-card@1.0.0"),
        Some(&component_pack.content_hash)
    );
    let mut missing = request;
    missing.slot_assignments.clear();
    match service.handle(HostRequest::PreviewRecipeProposal(missing)) {
        HostResponse::Error(error) => {
            assert_eq!(error.code, ErrorCode::ValidationFailed);
            assert_eq!(error.stage.as_deref(), Some("recipe.proposal"));
        }
        other => panic!("missing required recipe slots must be rejected: {other:?}"),
    }
    Ok(())
}

#[test]
fn recipe_plan_selects_resolves_slots_and_previews_only_when_ready(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("recipe-plan-chain")?;
    let service = service(&workspace);
    let card_path = write_manifest(&workspace, "recipe-plan-card-pack.json", &manifest());
    let card_pack = register_pack(
        &service,
        &card_path,
        "review:pack-card@1",
        &std::env::current_exe()?,
    )?;
    let mut model_manifest = manifest();
    model_manifest.pack_id = PackId::new("pack-plan-model")?;
    model_manifest.allowed_features = BTreeSet::from(["3d".to_owned()]);
    model_manifest.components[0].component_id = "model".to_owned();
    model_manifest.components[0].required_features = BTreeSet::from(["3d".to_owned()]);
    let model_path = write_manifest(&workspace, "recipe-plan-model-pack.json", &model_manifest);
    let model_pack = register_pack(
        &service,
        &model_path,
        "review:pack-plan-model@1",
        &std::env::current_exe()?,
    )?;
    let (project_id, initial_revision) = create_project(&service)?;
    let card_pin = autov_contracts::recipe::RecipeComponentPin {
        pack_id: PackId::new("pack-card")?,
        version: "1.0.0".to_owned(),
        component_id: "card".to_owned(),
    };
    let model_pin = autov_contracts::recipe::RecipeComponentPin {
        pack_id: PackId::new("pack-plan-model")?,
        version: "1.0.0".to_owned(),
        component_id: "model".to_owned(),
    };
    let make_recipe = |recipe_id: &str,
                       pin: &autov_contracts::recipe::RecipeComponentPin,
                       allowed_features: BTreeSet<String>|
     -> autov_contracts::recipe::RecipeManifest {
        autov_contracts::recipe::RecipeManifest {
            schema_version: autov_contracts::recipe::RECIPE_SCHEMA_VERSION,
            recipe_id: recipe_id.to_owned(),
            version: "1.0.0".to_owned(),
            title: format!("{recipe_id} title"),
            summary: format!("{recipe_id} summary"),
            scenario_tags: vec!["training".to_owned()],
            required_inputs: vec!["script".to_owned()],
            allowed_features,
            components: vec![pin.clone()],
            scenes: vec![autov_contracts::recipe::RecipeScene {
                scene_key: "intro".to_owned(),
                duration: RationalTime::from_seconds(3),
                components: vec![pin.clone()],
            }],
            optional_branches: Vec::new(),
            prerequisites: Vec::new(),
        }
    };
    let card_recipe = make_recipe(
        "recipe.plan.alpha",
        &card_pin,
        BTreeSet::from(["2d".to_owned()]),
    );
    let model_recipe = make_recipe(
        "recipe.plan.beta",
        &model_pin,
        BTreeSet::from(["3d".to_owned()]),
    );
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let card_recipe_document = autov_core::pack_documents::register_recipe(
        &mut uow,
        &card_recipe,
        "review:recipe-plan-alpha@1",
        1_000,
    )?;
    let model_recipe_document = autov_core::pack_documents::register_recipe(
        &mut uow,
        &model_recipe,
        "review:recipe-plan-beta@1",
        2_000,
    )?;
    drop(uow);
    let card_assignment = autov_contracts::recipe::RecipeSlotAssignment {
        pack_id: card_pin.pack_id.clone(),
        version: card_pin.version.clone(),
        component_id: card_pin.component_id.clone(),
        slot_name: "headline".to_owned(),
        value: ComponentSlotValue::Text {
            text: "Card plan".to_owned(),
        },
    };
    let model_assignment = autov_contracts::recipe::RecipeSlotAssignment {
        pack_id: model_pin.pack_id.clone(),
        version: model_pin.version.clone(),
        component_id: model_pin.component_id.clone(),
        slot_name: "headline".to_owned(),
        value: ComponentSlotValue::Text {
            text: "Model plan".to_owned(),
        },
    };
    let make_request = |actor: &str| autov_contracts::recipe::RecipePlanRequest {
        workspace_id: WorkspaceId::default_workspace().expect("workspace"),
        project_id: project_id.clone(),
        actor_id: actor.to_owned(),
        base_revision_id: initial_revision.clone(),
        scenario_tags: vec!["training".to_owned()],
        available_inputs: vec!["script".to_owned()],
        available_features: BTreeSet::from(["2d".to_owned(), "3d".to_owned()]),
        slot_assignments: vec![card_assignment.clone(), model_assignment.clone()],
        branch_selections: Vec::new(),
    };
    let plan_recipe = |request: autov_contracts::recipe::RecipePlanRequest| match service
        .handle(HostRequest::PlanRecipe(request))
    {
        HostResponse::RecipePlan(outcome) => outcome,
        other => panic!("plan recipe failed: {other:?}"),
    };
    let alpha = plan_recipe(make_request("planner"));
    assert_eq!(
        alpha
            .selection
            .selected
            .as_ref()
            .map(|candidate| candidate.manifest.recipe_id.as_str()),
        Some("recipe.plan.alpha")
    );
    assert_eq!(alpha.selection.preferred_recipe_id, None);
    assert!(!alpha.selection.preference_applied);
    assert_eq!(alpha.selection.candidates.len(), 2);
    assert!(alpha.preparation.is_none());
    let alpha_slots = alpha
        .slot_resolution
        .as_ref()
        .ok_or("selected alpha recipe must resolve slots")?;
    assert!(alpha_slots.ready);
    assert_eq!(alpha_slots.components.len(), 1);
    assert_eq!(
        alpha_slots.components[0].component.pack_id,
        card_pin.pack_id
    );
    assert_eq!(
        alpha_slots.components[0].slot_values.get("headline"),
        Some(&ComponentSlotValue::Text {
            text: "Card plan".to_owned(),
        })
    );
    let alpha_proposal = alpha
        .proposal
        .as_ref()
        .ok_or("ready alpha recipe must preview a proposal")?;
    assert_eq!(alpha_proposal.recipe_id, "recipe.plan.alpha");
    assert_eq!(
        alpha_proposal.recipe_hash,
        card_recipe_document.content_hash
    );
    assert_eq!(alpha_proposal.commands.len(), 3);
    match &alpha_proposal.commands[2] {
        CompositionCommand::InstantiateComponent { instance } => {
            assert_eq!(instance.pack_id, card_pin.pack_id);
            assert_eq!(instance.pack_hash, card_pack.content_hash);
            assert_eq!(
                instance.slot_values.get("headline"),
                Some(&ComponentSlotValue::Text {
                    text: "Card plan".to_owned(),
                })
            );
        }
        other => panic!("alpha plan must instantiate the card component: {other:?}"),
    }
    match service.handle(HostRequest::SaveUserPreference(
        autov_contracts::settings::SaveUserPreferenceRequest {
            preference_id: "pref-recipe-plan".to_owned(),
            actor_id: "planner".to_owned(),
            key: autov_contracts::recipe::PREFERRED_RECIPE_PREFERENCE_KEY.to_owned(),
            value: "recipe.plan.beta".to_owned(),
            enabled: true,
        },
    )) {
        HostResponse::UserPreference(_) => {}
        other => panic!("save plan preference failed: {other:?}"),
    }
    let beta = plan_recipe(make_request("planner"));
    assert_eq!(
        beta.selection
            .selected
            .as_ref()
            .map(|candidate| candidate.manifest.recipe_id.as_str()),
        Some("recipe.plan.beta")
    );
    assert_eq!(
        beta.selection.preferred_recipe_id.as_deref(),
        Some("recipe.plan.beta")
    );
    assert!(beta.selection.preference_applied);
    assert!(beta.preparation.is_none());
    let beta_slots = beta
        .slot_resolution
        .as_ref()
        .ok_or("selected beta recipe must resolve slots")?;
    assert!(beta_slots.ready);
    assert_eq!(beta_slots.components.len(), 1);
    assert_eq!(
        beta_slots.components[0].component.pack_id,
        model_pin.pack_id
    );
    assert_eq!(
        beta_slots.components[0].slot_values.get("headline"),
        Some(&ComponentSlotValue::Text {
            text: "Model plan".to_owned(),
        })
    );
    let beta_proposal = beta
        .proposal
        .as_ref()
        .ok_or("ready beta recipe must preview a proposal")?;
    assert_eq!(beta_proposal.recipe_id, "recipe.plan.beta");
    assert_eq!(
        beta_proposal.recipe_hash,
        model_recipe_document.content_hash
    );
    assert_eq!(beta_proposal.commands.len(), 3);
    match &beta_proposal.commands[2] {
        CompositionCommand::InstantiateComponent { instance } => {
            assert_eq!(instance.pack_id, model_pin.pack_id);
            assert_eq!(instance.pack_hash, model_pack.content_hash);
            assert_eq!(
                instance.slot_values.get("headline"),
                Some(&ComponentSlotValue::Text {
                    text: "Model plan".to_owned(),
                })
            );
        }
        other => panic!("beta plan must instantiate the model component: {other:?}"),
    }
    let mut missing_slots = make_request("planner");
    missing_slots.slot_assignments.clear();
    let missing = plan_recipe(missing_slots);
    assert_eq!(
        missing
            .selection
            .selected
            .as_ref()
            .map(|candidate| candidate.manifest.recipe_id.as_str()),
        Some("recipe.plan.beta")
    );
    let missing_resolution = missing
        .slot_resolution
        .as_ref()
        .ok_or("selected beta recipe must report missing slots")?;
    assert!(!missing_resolution.ready);
    assert_eq!(
        missing_resolution.components[0].missing_required_slots,
        vec!["headline"]
    );
    assert!(missing.proposal.is_none());
    let missing_preparation = missing
        .preparation
        .as_ref()
        .ok_or("selected beta recipe with slot gaps must report preparation")?;
    assert_eq!(missing_preparation.recipe_id, "recipe.plan.beta");
    assert!(!missing_preparation.ready);
    assert_eq!(
        missing_preparation.requirements,
        vec![
            autov_contracts::recipe::RecipePreparationRequirement::Slot {
                pack_id: model_pin.pack_id.clone(),
                version: model_pin.version.clone(),
                component_id: model_pin.component_id.clone(),
                slot_name: "headline".to_owned(),
            }
        ]
    );
    let mut missing_inputs = make_request("planner");
    missing_inputs.available_inputs.clear();
    let no_ready = plan_recipe(missing_inputs);
    assert!(no_ready.selection.selected.is_none());
    assert!(no_ready.slot_resolution.is_none());
    assert!(no_ready.proposal.is_none());
    let no_ready_preparation = no_ready
        .preparation
        .as_ref()
        .ok_or("no ready candidate must report the best candidate preparation")?;
    assert_eq!(no_ready_preparation.recipe_id, "recipe.plan.alpha");
    assert!(!no_ready_preparation.ready);
    assert_eq!(
        no_ready_preparation.requirements,
        vec![
            autov_contracts::recipe::RecipePreparationRequirement::Input {
                name: "script".to_owned(),
            }
        ]
    );
    assert_eq!(no_ready.selection.candidates.len(), 2);
    assert!(no_ready
        .selection
        .candidates
        .iter()
        .all(|candidate| candidate.missing_inputs == vec!["script"]));
    let mut unknown = make_request("planner");
    unknown.scenario_tags = vec!["unknown".to_owned()];
    let unknown_outcome = plan_recipe(unknown);
    assert!(unknown_outcome.selection.selected.is_none());
    assert!(unknown_outcome.selection.candidates.is_empty());
    assert!(unknown_outcome.slot_resolution.is_none());
    assert!(unknown_outcome.proposal.is_none());
    assert!(unknown_outcome.preparation.is_none());
    Ok(())
}

#[test]
fn recipe_plan_reuses_existing_narration_asset_without_tts(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("recipe-existing-narration")?;
    let service = service(&workspace);
    let pack_path = write_manifest(&workspace, "recipe-narration-pack.json", &manifest());
    register_pack(
        &service,
        &pack_path,
        "review:pack-card@1",
        &std::env::current_exe()?,
    )?;
    let (project_id, initial_revision) = create_project(&service)?;
    let audio_bytes = b"existing narration bytes";
    let audio_ref = AssetRef {
        asset_id: AssetId::new("asset-existing-narration")?,
        content_hash: ContentHash::from_bytes(audio_bytes),
    };
    let asset = Asset {
        asset_id: audio_ref.asset_id.clone(),
        content_hash: audio_ref.content_hash.clone(),
        media_type: "audio/wav".to_owned(),
        byte_len: audio_bytes.len() as u64,
        original_name: Some("narration.wav".to_owned()),
        rights: RightsRecord::default(),
        created_at_ms: 1_000,
        kind: AssetKind::SourceAsset,
    };
    let card_pin = autov_contracts::recipe::RecipeComponentPin {
        pack_id: PackId::new("pack-card")?,
        version: "1.0.0".to_owned(),
        component_id: "card".to_owned(),
    };
    let recipe = autov_contracts::recipe::RecipeManifest {
        schema_version: autov_contracts::recipe::RECIPE_SCHEMA_VERSION,
        recipe_id: "recipe.narration.host".to_owned(),
        version: "1.0.0".to_owned(),
        title: "Existing narration recipe".to_owned(),
        summary: "Recipe with a reusable existing-narration branch".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: vec!["script".to_owned()],
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![card_pin.clone()],
        scenes: vec![autov_contracts::recipe::RecipeScene {
            scene_key: "intro".to_owned(),
            duration: RationalTime::from_seconds(3),
            components: vec![card_pin.clone()],
        }],
        optional_branches: vec![
            autov_contracts::recipe::RecipeOptionalBranch {
                branch_id: "existing-narration".to_owned(),
                description: "Reuse adopted narration audio without synthesis".to_owned(),
                kind: autov_contracts::recipe::RecipeBranchKind::ExistingNarration,
            },
            autov_contracts::recipe::RecipeOptionalBranch {
                branch_id: "note-branch".to_owned(),
                description: "Metadata-only note branch".to_owned(),
                kind: autov_contracts::recipe::RecipeBranchKind::Note,
            },
        ],
        prerequisites: Vec::new(),
    };
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    uow.transaction(&mut |repositories| repositories.content().insert_asset(&asset))?;
    let recipe_document = autov_core::pack_documents::register_recipe(
        &mut uow,
        &recipe,
        "review:recipe-narration@1",
        3_000,
    )?;
    drop(uow);
    let headline = autov_contracts::recipe::RecipeSlotAssignment {
        pack_id: card_pin.pack_id.clone(),
        version: card_pin.version.clone(),
        component_id: card_pin.component_id.clone(),
        slot_name: "headline".to_owned(),
        value: ComponentSlotValue::Text {
            text: "Course introduction".to_owned(),
        },
    };
    let narration_branch = autov_contracts::recipe::RecipeBranchSelection {
        branch_id: "existing-narration".to_owned(),
        asset: audio_ref.clone(),
    };
    let make_request = |branch_selections| autov_contracts::recipe::RecipePlanRequest {
        workspace_id: WorkspaceId::default_workspace().expect("workspace"),
        project_id: project_id.clone(),
        actor_id: "planner".to_owned(),
        base_revision_id: initial_revision.clone(),
        scenario_tags: vec!["training".to_owned()],
        available_inputs: vec!["script".to_owned()],
        available_features: BTreeSet::from(["2d".to_owned()]),
        slot_assignments: vec![headline.clone()],
        branch_selections,
    };
    let plan_recipe = |request: autov_contracts::recipe::RecipePlanRequest| match service
        .handle(HostRequest::PlanRecipe(request))
    {
        HostResponse::RecipePlan(outcome) => outcome,
        other => panic!("plan narration recipe failed: {other:?}"),
    };
    let outcome = plan_recipe(make_request(vec![narration_branch.clone()]));
    assert_eq!(
        outcome
            .selection
            .selected
            .as_ref()
            .map(|candidate| candidate.manifest.recipe_id.as_str()),
        Some("recipe.narration.host")
    );
    assert!(outcome
        .slot_resolution
        .as_ref()
        .is_some_and(|resolution| resolution.ready));
    let preview = outcome
        .proposal
        .as_ref()
        .ok_or("narration recipe must preview a proposal")?;
    assert_eq!(preview.recipe_hash, recipe_document.content_hash);
    assert_eq!(preview.audio_track_ids.len(), 1);
    assert_eq!(preview.audio_item_ids.len(), 1);
    assert_eq!(preview.commands.len(), 5);
    match &preview.commands[3] {
        CompositionCommand::AddTrack { track } => {
            assert_eq!(track.id, preview.audio_track_ids[0]);
            assert_eq!(track.kind, TrackKind::Audio);
            assert!(track.items.is_empty());
        }
        other => panic!("fourth narration command must add an audio track: {other:?}"),
    }
    match &preview.commands[4] {
        CompositionCommand::AddTrackItem { track_id, item } => {
            assert_eq!(track_id, &preview.audio_track_ids[0]);
            assert_eq!(item.id, preview.audio_item_ids[0]);
            assert_eq!(
                item.source,
                TrackItemSource::Asset {
                    asset: audio_ref.clone()
                }
            );
            assert_eq!(item.start, RationalTime::zero());
            assert_eq!(item.duration, RationalTime::from_seconds(3));
        }
        other => panic!("fifth narration command must reuse the audio asset: {other:?}"),
    }
    let mut note_branch = narration_branch.clone();
    note_branch.branch_id = "note-branch".to_owned();
    match service.handle(HostRequest::PlanRecipe(make_request(vec![note_branch]))) {
        HostResponse::Error(error) => {
            assert_eq!(error.code, ErrorCode::ValidationFailed);
            assert_eq!(error.stage.as_deref(), Some("recipe.proposal"));
        }
        other => panic!("note branch cannot reuse narration audio: {other:?}"),
    }
    let mut unknown_branch = narration_branch.clone();
    unknown_branch.branch_id = "not-declared".to_owned();
    let filtered = plan_recipe(make_request(vec![unknown_branch]));
    let filtered_preview = filtered
        .proposal
        .as_ref()
        .ok_or("unknown branch must be filtered from the plan-level candidate pool")?;
    assert!(filtered_preview.audio_track_ids.is_empty());
    assert_eq!(filtered_preview.commands.len(), 3);
    let adopted = match service.handle(HostRequest::AdoptProposal(
        autov_contracts::proposal::AdoptProposalRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: project_id.clone(),
            actor_id: "planner".to_owned(),
            proposal_id: preview.proposal.proposal_id.clone(),
            expected_base_revision_id: initial_revision.clone(),
            expected_input_drafts: Vec::new(),
            idempotency_key: "recipe-narration-adopt".to_owned(),
        },
    )) {
        HostResponse::ProposalAdopted(adopted) => adopted,
        other => panic!("adopt narration recipe failed: {other:?}"),
    };
    let revision = adopted
        .revision
        .ok_or("adopted narration recipe must create a revision")?;
    assert_eq!(revision.composition.tracks.len(), 1);
    assert_eq!(revision.composition.tracks[0].kind, TrackKind::Audio);
    assert_eq!(revision.composition.tracks[0].items.len(), 1);
    assert_eq!(
        revision.composition.tracks[0].items[0].source,
        TrackItemSource::Asset { asset: audio_ref }
    );
    Ok(())
}

#[test]
fn recipe_preparation_lists_only_real_gaps_for_one_recipe() -> Result<(), Box<dyn std::error::Error>>
{
    let workspace = TestDir::new("recipe-preparation-gaps")?;
    let service = service(&workspace);
    let card_path = write_manifest(&workspace, "recipe-prep-card-pack.json", &manifest());
    register_pack(
        &service,
        &card_path,
        "review:pack-card@1",
        &std::env::current_exe()?,
    )?;
    let mut model_manifest = manifest();
    model_manifest.pack_id = PackId::new("pack-prep-model")?;
    model_manifest.allowed_features = BTreeSet::from(["3d".to_owned()]);
    model_manifest.components[0].component_id = "model".to_owned();
    model_manifest.components[0].required_features = BTreeSet::from(["3d".to_owned()]);
    let model_path = write_manifest(&workspace, "recipe-prep-model-pack.json", &model_manifest);
    register_pack(
        &service,
        &model_path,
        "review:pack-prep-model@1",
        &std::env::current_exe()?,
    )?;
    let card_pin = autov_contracts::recipe::RecipeComponentPin {
        pack_id: PackId::new("pack-card")?,
        version: "1.0.0".to_owned(),
        component_id: "card".to_owned(),
    };
    let model_pin = autov_contracts::recipe::RecipeComponentPin {
        pack_id: PackId::new("pack-prep-model")?,
        version: "1.0.0".to_owned(),
        component_id: "model".to_owned(),
    };
    let missing_pin = autov_contracts::recipe::RecipeComponentPin {
        pack_id: PackId::new("pack-prep-missing")?,
        version: "1.0.0".to_owned(),
        component_id: "missing".to_owned(),
    };
    let make_recipe = |recipe_id: &str,
                       inputs: Vec<String>,
                       components: Vec<autov_contracts::recipe::RecipeComponentPin>|
     -> autov_contracts::recipe::RecipeManifest {
        autov_contracts::recipe::RecipeManifest {
            schema_version: autov_contracts::recipe::RECIPE_SCHEMA_VERSION,
            recipe_id: recipe_id.to_owned(),
            version: "1.0.0".to_owned(),
            title: format!("{recipe_id} title"),
            summary: format!("{recipe_id} summary"),
            scenario_tags: vec!["training".to_owned()],
            required_inputs: inputs,
            allowed_features: BTreeSet::from(["2d".to_owned(), "3d".to_owned()]),
            components,
            scenes: Vec::new(),
            optional_branches: Vec::new(),
            prerequisites: Vec::new(),
        }
    };
    let gaps_recipe = make_recipe(
        "recipe.prep.gaps",
        vec!["script".to_owned(), "broll".to_owned()],
        vec![card_pin.clone(), model_pin.clone(), missing_pin.clone()],
    );
    let ready_recipe = make_recipe(
        "recipe.prep.ready",
        vec!["script".to_owned()],
        vec![card_pin.clone(), model_pin.clone()],
    );
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    autov_core::pack_documents::register_recipe(
        &mut uow,
        &gaps_recipe,
        "review:recipe-prep-gaps@1",
        4_000,
    )?;
    let ready_document = autov_core::pack_documents::register_recipe(
        &mut uow,
        &ready_recipe,
        "review:recipe-prep-ready@1",
        5_000,
    )?;
    drop(uow);
    let assignment = |pin: &autov_contracts::recipe::RecipeComponentPin, text: &str| {
        autov_contracts::recipe::RecipeSlotAssignment {
            pack_id: pin.pack_id.clone(),
            version: pin.version.clone(),
            component_id: pin.component_id.clone(),
            slot_name: "headline".to_owned(),
            value: ComponentSlotValue::Text {
                text: text.to_owned(),
            },
        }
    };
    let card_assignment = assignment(&card_pin, "Card headline");
    let model_assignment = assignment(&model_pin, "Model headline");
    let make_request =
        |recipe_id: &str,
         available_inputs: Vec<&str>,
         available_features: &[&str],
         slot_assignments: Vec<autov_contracts::recipe::RecipeSlotAssignment>| {
            autov_contracts::recipe::RecipePreparationRequest {
                recipe_id: recipe_id.to_owned(),
                version: "1.0.0".to_owned(),
                available_inputs: available_inputs.into_iter().map(str::to_owned).collect(),
                available_features: available_features
                    .iter()
                    .map(|feature| (*feature).to_owned())
                    .collect(),
                slot_assignments,
            }
        };
    let gaps = match service.handle(HostRequest::RecipePreparation(make_request(
        "recipe.prep.gaps",
        vec!["script"],
        &["2d"],
        vec![card_assignment.clone()],
    ))) {
        HostResponse::RecipePreparationRequirements(requirements) => requirements,
        other => panic!("recipe preparation requirements failed: {other:?}"),
    };
    assert_eq!(gaps.recipe_id, "recipe.prep.gaps");
    assert_eq!(gaps.version, "1.0.0");
    assert!(!gaps.ready);
    assert_eq!(
        gaps.requirements,
        vec![
            autov_contracts::recipe::RecipePreparationRequirement::Input {
                name: "broll".to_owned()
            },
            autov_contracts::recipe::RecipePreparationRequirement::Feature {
                feature: "3d".to_owned()
            },
            autov_contracts::recipe::RecipePreparationRequirement::Component {
                pack_id: missing_pin.pack_id.clone(),
                version: missing_pin.version.clone(),
                component_id: missing_pin.component_id.clone(),
            },
            autov_contracts::recipe::RecipePreparationRequirement::Slot {
                pack_id: model_pin.pack_id.clone(),
                version: model_pin.version.clone(),
                component_id: model_pin.component_id.clone(),
                slot_name: "headline".to_owned(),
            },
        ]
    );
    let ready = match service.handle(HostRequest::RecipePreparation(make_request(
        "recipe.prep.ready",
        vec!["script"],
        &["2d", "3d"],
        vec![card_assignment.clone(), model_assignment.clone()],
    ))) {
        HostResponse::RecipePreparationRequirements(requirements) => requirements,
        other => panic!("ready recipe preparation requirements failed: {other:?}"),
    };
    assert!(ready.ready);
    assert!(ready.requirements.is_empty());
    assert_eq!(ready.recipe_hash, ready_document.content_hash);
    let component_only = match service.handle(HostRequest::RecipePreparation(make_request(
        "recipe.prep.gaps",
        vec!["script", "broll"],
        &["2d", "3d"],
        vec![card_assignment, model_assignment],
    ))) {
        HostResponse::RecipePreparationRequirements(requirements) => requirements,
        other => panic!("component-only preparation requirements failed: {other:?}"),
    };
    assert!(!component_only.ready);
    assert_eq!(
        component_only.requirements,
        vec![
            autov_contracts::recipe::RecipePreparationRequirement::Component {
                pack_id: missing_pin.pack_id,
                version: missing_pin.version,
                component_id: missing_pin.component_id,
            }
        ]
    );
    match service.handle(HostRequest::RecipePreparation(make_request(
        "recipe.prep.unknown",
        Vec::new(),
        &["2d"],
        Vec::new(),
    ))) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::NotFound),
        other => panic!("unknown preparation recipe must be rejected: {other:?}"),
    }
    Ok(())
}

#[test]
fn agent_recipe_tools_audit_their_proposals_and_keep_recipe_provenance(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("agent-recipe-audit")?;
    let service = service(&workspace);
    let pack_path = write_manifest(&workspace, "agent-recipe-pack.json", &manifest());
    register_pack(
        &service,
        &pack_path,
        "review:pack-card@1",
        &std::env::current_exe()?,
    )?;
    let (project_id, initial_revision) = create_project(&service)?;
    let card_pin = autov_contracts::recipe::RecipeComponentPin {
        pack_id: PackId::new("pack-card")?,
        version: "1.0.0".to_owned(),
        component_id: "card".to_owned(),
    };
    let recipe = autov_contracts::recipe::RecipeManifest {
        schema_version: autov_contracts::recipe::RECIPE_SCHEMA_VERSION,
        recipe_id: "recipe.agent.audit".to_owned(),
        version: "1.0.0".to_owned(),
        title: "Agent audit recipe".to_owned(),
        summary: "Recipe used to audit AgentRun tool proposals".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: vec!["script".to_owned()],
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![card_pin.clone()],
        scenes: vec![autov_contracts::recipe::RecipeScene {
            scene_key: "intro".to_owned(),
            duration: RationalTime::from_seconds(3),
            components: vec![card_pin.clone()],
        }],
        optional_branches: Vec::new(),
        prerequisites: Vec::new(),
    };
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let recipe_document = autov_core::pack_documents::register_recipe(
        &mut uow,
        &recipe,
        "review:recipe-agent-audit@1",
        6_000,
    )?;
    drop(uow);
    let run = autov_contracts::agent_run::AgentRunRecord::new(
        "run-recipe-audit".to_owned(),
        project_id.clone(),
        initial_revision.clone(),
        autov_contracts::agent_run::AgentRunMode::Assisted,
        autov_contracts::agent_run::AgentRunLimits {
            max_steps: 5,
            max_elapsed_ms: 10_000,
            max_cost_units: 100,
            max_consecutive_failures: 3,
        },
        Vec::new(),
        1_000,
    )?;
    match service.handle(HostRequest::CreateAgentRun(Box::new(run.clone()))) {
        HostResponse::AgentRun(Some(saved)) => assert_eq!(saved, run),
        other => panic!("create AgentRun for recipe audit failed: {other:?}"),
    }
    let slot_assignment = autov_contracts::recipe::RecipeSlotAssignment {
        pack_id: card_pin.pack_id.clone(),
        version: card_pin.version.clone(),
        component_id: card_pin.component_id.clone(),
        slot_name: "headline".to_owned(),
        value: ComponentSlotValue::Text {
            text: "Course introduction".to_owned(),
        },
    };
    let plan_request = autov_contracts::recipe::RecipePlanRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        actor_id: "agent-audit".to_owned(),
        base_revision_id: initial_revision.clone(),
        scenario_tags: vec!["training".to_owned()],
        available_inputs: vec!["script".to_owned()],
        available_features: BTreeSet::from(["2d".to_owned()]),
        slot_assignments: vec![slot_assignment.clone()],
        branch_selections: Vec::new(),
    };
    let first_proposal_id = match service.handle(HostRequest::InvokeAgentTool {
        run_id: "run-recipe-audit".to_owned(),
        call: autov_contracts::mcp::McpToolCall {
            name: "plan_recipe".to_owned(),
            arguments: serde_json::to_value(&plan_request)?,
        },
    }) {
        HostResponse::AgentToolCall(outcome) => {
            let proposal_id = match &*outcome.response {
                HostResponse::RecipePlan(plan) => {
                    let proposal = plan.proposal.as_ref().expect("recipe plan proposal");
                    assert_eq!(proposal.recipe_id, recipe.recipe_id);
                    assert_eq!(proposal.recipe_hash, recipe_document.content_hash);
                    assert_eq!(
                        proposal
                            .proposal
                            .recipe
                            .as_ref()
                            .map(|provenance| provenance.recipe_id.as_str()),
                        Some("recipe.agent.audit")
                    );
                    proposal.proposal.proposal_id.clone()
                }
                other => panic!("plan_recipe tool must return RecipePlan: {other:?}"),
            };
            assert_eq!(outcome.run.usage.steps, 1);
            assert_eq!(outcome.run.tool_calls.len(), 1);
            let audit = &outcome.run.tool_calls[0];
            assert_eq!(audit.tool_name, "plan_recipe");
            assert!(audit.succeeded);
            assert_eq!(audit.proposal_id, Some(proposal_id.clone()));
            assert_eq!(audit.revision_id, None);
            proposal_id
        }
        other => panic!("plan_recipe via agent tool failed: {other:?}"),
    };
    let preview_request = autov_contracts::recipe::RecipeProposalRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        actor_id: "agent-audit".to_owned(),
        base_revision_id: initial_revision.clone(),
        recipe_id: recipe.recipe_id.clone(),
        recipe_version: recipe.version.clone(),
        slot_assignments: vec![slot_assignment],
        branch_selections: Vec::new(),
    };
    let second_proposal_id = match service.handle(HostRequest::InvokeAgentTool {
        run_id: "run-recipe-audit".to_owned(),
        call: autov_contracts::mcp::McpToolCall {
            name: "preview_recipe_proposal".to_owned(),
            arguments: serde_json::to_value(&preview_request)?,
        },
    }) {
        HostResponse::AgentToolCall(outcome) => {
            let proposal_id = match &*outcome.response {
                HostResponse::RecipeProposalPreview(preview) => {
                    assert_eq!(preview.recipe_id, recipe.recipe_id);
                    preview.proposal.proposal_id.clone()
                }
                other => panic!(
                    "preview_recipe_proposal tool must return RecipeProposalPreview: {other:?}"
                ),
            };
            assert_eq!(outcome.run.usage.steps, 2);
            assert_eq!(outcome.run.tool_calls.len(), 2);
            let audit = &outcome.run.tool_calls[1];
            assert_eq!(audit.tool_name, "preview_recipe_proposal");
            assert!(audit.succeeded);
            assert_eq!(audit.proposal_id, Some(proposal_id.clone()));
            assert_eq!(audit.revision_id, None);
            proposal_id
        }
        other => panic!("preview_recipe_proposal via agent tool failed: {other:?}"),
    };
    assert_ne!(first_proposal_id, second_proposal_id);
    match service.handle(HostRequest::GetAgentRun {
        run_id: "run-recipe-audit".to_owned(),
    }) {
        HostResponse::AgentRun(Some(loaded)) => {
            assert_eq!(loaded.tool_calls.len(), 2);
            assert_eq!(loaded.tool_calls[0].tool_name, "plan_recipe");
            assert_eq!(loaded.tool_calls[0].proposal_id, Some(first_proposal_id));
            assert_eq!(loaded.tool_calls[1].proposal_id, Some(second_proposal_id));
            assert!(loaded
                .tool_calls
                .iter()
                .all(|audit| audit.revision_id.is_none()));
        }
        other => panic!("get AgentRun recipe audit refs failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn trusted_component_semantics_isolate_revision_versions_and_support_multiple(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("semantic-version-isolation")?;
    let service = service(&workspace);
    let mut pack_v1 = manifest();
    pack_v1.components[0].semantics =
        vec![autov_contracts::semantic_source::ComponentSemanticEntry {
            key: autov_contracts::semantic::SemanticTargetKey::Slot {
                name: "title".to_owned(),
            },
            targets: vec!["title".to_owned()],
            locked: false,
        }];
    let v1_path = write_manifest(&workspace, "semantic-v1-pack.json", &pack_v1);
    let registered_v1 = register_pack(
        &service,
        &v1_path,
        "review:pack-semantic@1.0.0",
        &std::env::current_exe()?,
    )?;
    let mut pack_v11 = pack_v1.clone();
    pack_v11.version = "1.1.0".to_owned();
    pack_v11.components[0].semantics = vec![
        autov_contracts::semantic_source::ComponentSemanticEntry {
            key: autov_contracts::semantic::SemanticTargetKey::Slot {
                name: "title".to_owned(),
            },
            targets: vec!["subtitle".to_owned()],
            locked: false,
        },
        autov_contracts::semantic_source::ComponentSemanticEntry {
            key: autov_contracts::semantic::SemanticTargetKey::Role {
                name: "card-parts".to_owned(),
            },
            targets: vec!["title".to_owned(), "subtitle".to_owned()],
            locked: false,
        },
    ];
    let v11_path = write_manifest(&workspace, "semantic-v11-pack.json", &pack_v11);
    let registered_v11 = register_pack(
        &service,
        &v11_path,
        "review:pack-semantic@1.1.0",
        &std::env::current_exe()?,
    )?;
    let (project_id, initial_revision) = create_project(&service)?;
    let scene_v1 = SceneId::new("semantic-version-scene-v1")?;
    let instance_v1 = ComponentInstanceId::new("semantic-version-instance-v1")?;
    let instance = build_component_instance(
        &pack_v1,
        scene_v1.clone(),
        instance_v1.clone(),
        "card",
        valid_values(),
        None,
    )?;
    let revision_v1 = apply_commands(
        &service,
        &project_id,
        &initial_revision,
        "semantic-version-v1",
        vec![
            CompositionCommand::AddScene {
                scene_id: scene_v1.clone(),
                duration: RationalTime::new(1, 1, 1)?,
            },
            CompositionCommand::SetPrimaryPlacement {
                placement: PlacementMode::Sequential {
                    ordered_refs: vec![scene_v1.clone()],
                    constraints: Vec::new(),
                },
            },
            CompositionCommand::InstantiateComponent { instance },
        ],
    )?;
    let compile_plan = |revision_id: &RevisionId| -> Result<
        autov_contracts::plan::PlanEnvelope,
        Box<dyn std::error::Error>,
    > {
        match service.handle(HostRequest::CreateProductionPlan(
            CreateProductionPlanRequest {
                project_id: project_id.clone(),
                revision_id: Some(revision_id.clone()),
                fps: Fps::new(30, 1)?,
                fonts: vec![FontResource {
                    family: "Noto Sans SC".to_owned(),
                    path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                    sha256: ContentHash::from_bytes(b"font"),
                }],
                video_codec: None,
            },
        )) {
            HostResponse::Plan(plan) => Ok(plan),
            HostResponse::Error(error) => Err(Box::new(error)),
            other => Err(format!("unexpected production plan response: {other:?}").into()),
        }
    };
    let plan_v1_before_new_revision = compile_plan(&revision_v1.revision_id)?;
    let scene_v11 = SceneId::new("semantic-version-scene-v11")?;
    let instance_v11 = ComponentInstanceId::new("semantic-version-instance-v11")?;
    let instance = build_component_instance(
        &pack_v11,
        scene_v11.clone(),
        instance_v11.clone(),
        "card",
        valid_values(),
        None,
    )?;
    let revision_v11 = apply_commands(
        &service,
        &project_id,
        &revision_v1.revision_id,
        "semantic-version-v11",
        vec![
            CompositionCommand::AddScene {
                scene_id: scene_v11.clone(),
                duration: RationalTime::new(1, 1, 1)?,
            },
            CompositionCommand::SetPrimaryPlacement {
                placement: PlacementMode::Sequential {
                    ordered_refs: vec![scene_v1, scene_v11],
                    constraints: Vec::new(),
                },
            },
            CompositionCommand::InstantiateComponent { instance },
        ],
    )?;
    let make_query =
        |revision_id: RevisionId,
         instance_id: ComponentInstanceId,
         pack: &RegisteredComponentPack,
         key: autov_contracts::semantic::SemanticTargetKey,
         selection: autov_contracts::semantic::SemanticTargetSelection| {
            autov_contracts::semantic::SemanticTargetQuery {
                revision_id,
                scope: autov_contracts::semantic::SemanticTargetScope::Component { instance_id },
                key,
                contract_version:
                    autov_contracts::semantic::SemanticContractVersion::ComponentPack {
                        pack_id: pack.manifest.pack_id.clone(),
                        version: pack.manifest.version.clone(),
                        hash: pack.content_hash.clone(),
                    },
                selection,
            }
        };
    let slot_title = || autov_contracts::semantic::SemanticTargetKey::Slot {
        name: "title".to_owned(),
    };
    let single = || autov_contracts::semantic::SemanticTargetSelection::Single;
    let resolve = |query| match service.handle(HostRequest::ResolveComponentSemanticTarget(
        autov_contracts::semantic::ResolveComponentSemanticTargetRequest { query },
    )) {
        HostResponse::SemanticTarget(resolution) => resolution,
        other => panic!("trusted component semantic resolution failed: {other:?}"),
    };
    match resolve(make_query(
        revision_v1.revision_id.clone(),
        instance_v1.clone(),
        &registered_v1,
        slot_title(),
        single(),
    )) {
        autov_contracts::semantic::SemanticTargetResolution::Unique(matched) => assert_eq!(
            matched.target,
            autov_contracts::semantic::StableTargetRef::ComponentSubobject {
                instance_id: instance_v1.clone(),
                subobject_id: "title".to_owned(),
            }
        ),
        other => panic!("v1 revision query must remain unique: {other:?}"),
    }
    for (revision_id, instance_id, pack) in [
        (
            revision_v11.revision_id.clone(),
            instance_v11.clone(),
            &registered_v1,
        ),
        (
            revision_v1.revision_id.clone(),
            instance_v1.clone(),
            &registered_v11,
        ),
    ] {
        match service.handle(HostRequest::ResolveComponentSemanticTarget(
            autov_contracts::semantic::ResolveComponentSemanticTargetRequest {
                query: make_query(revision_id, instance_id, pack, slot_title(), single()),
            },
        )) {
            HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::NotFound),
            other => panic!("cross-revision pack versions must not resolve: {other:?}"),
        }
    }
    match resolve(make_query(
        revision_v11.revision_id.clone(),
        instance_v11.clone(),
        &registered_v11,
        slot_title(),
        single(),
    )) {
        autov_contracts::semantic::SemanticTargetResolution::Unique(matched) => assert_eq!(
            matched.target,
            autov_contracts::semantic::StableTargetRef::ComponentSubobject {
                instance_id: instance_v11.clone(),
                subobject_id: "subtitle".to_owned(),
            }
        ),
        other => panic!("v1.1 revision query must resolve the new mapping: {other:?}"),
    }
    let role_key = || autov_contracts::semantic::SemanticTargetKey::Role {
        name: "card-parts".to_owned(),
    };
    match service.handle(HostRequest::ResolveComponentSemanticTarget(
        autov_contracts::semantic::ResolveComponentSemanticTargetRequest {
            query: make_query(
                revision_v11.revision_id.clone(),
                instance_v11.clone(),
                &registered_v11,
                role_key(),
                single(),
            ),
        },
    )) {
        HostResponse::Error(error) => {
            assert_eq!(error.code, ErrorCode::ValidationFailed);
            assert_eq!(error.stage.as_deref(), Some("semantic.target"));
        }
        other => panic!("multi-target namespace must be ambiguous for Single: {other:?}"),
    }
    match resolve(make_query(
        revision_v11.revision_id.clone(),
        instance_v11.clone(),
        &registered_v11,
        role_key(),
        autov_contracts::semantic::SemanticTargetSelection::Multiple { max_matches: 2 },
    )) {
        autov_contracts::semantic::SemanticTargetResolution::Multiple { matches } => {
            assert_eq!(matches.len(), 2);
            assert!(matches.iter().any(|matched| {
                matched.target
                    == autov_contracts::semantic::StableTargetRef::ComponentSubobject {
                        instance_id: instance_v11.clone(),
                        subobject_id: "title".to_owned(),
                    }
            }));
            assert!(matches.iter().any(|matched| {
                matched.target
                    == autov_contracts::semantic::StableTargetRef::ComponentSubobject {
                        instance_id: instance_v11.clone(),
                        subobject_id: "subtitle".to_owned(),
                    }
            }));
        }
        other => panic!("explicit multiple selection must return both targets: {other:?}"),
    }
    let plan_v1_after_new_revision = compile_plan(&revision_v1.revision_id)?;
    assert_eq!(
        plan_v1_before_new_revision.plan_id,
        plan_v1_after_new_revision.plan_id
    );
    assert_eq!(
        plan_v1_before_new_revision.canonical_plan_hash,
        plan_v1_after_new_revision.canonical_plan_hash
    );
    assert_eq!(
        plan_v1_before_new_revision
            .contract
            .input_asset_hashes
            .get("component-pack:pack-card@1.0.0"),
        Some(&registered_v1.content_hash)
    );
    let plan_v11 = compile_plan(&revision_v11.revision_id)?;
    assert_eq!(
        plan_v11
            .contract
            .input_asset_hashes
            .get("component-pack:pack-card@1.1.0"),
        Some(&registered_v11.content_hash)
    );
    let render_v1 = plan_v1_after_new_revision
        .contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::RenderScene2D { spec } => Some(spec.as_ref()),
            _ => None,
        })
        .expect("v1 render node");
    assert_eq!(render_v1.revision_id, revision_v1.revision_id);
    let render_v11 = plan_v11
        .contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::RenderScene2D { spec } => Some(spec.as_ref()),
            _ => None,
        })
        .expect("v1.1 render node");
    assert_eq!(render_v11.revision_id, revision_v11.revision_id);
    Ok(())
}

#[test]
fn resolved_component_semantics_submit_explicit_override_through_preview_and_cas(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("semantic-explicit-override")?;
    let service = service(&workspace);
    let mut pack_manifest = manifest();
    pack_manifest.components[0].semantics =
        vec![autov_contracts::semantic_source::ComponentSemanticEntry {
            key: autov_contracts::semantic::SemanticTargetKey::Slot {
                name: "title".to_owned(),
            },
            targets: vec!["title".to_owned()],
            locked: false,
        }];
    let pack_path = write_manifest(&workspace, "semantic-override-pack.json", &pack_manifest);
    let registered_pack = register_pack(
        &service,
        &pack_path,
        "review:pack-semantic-override@1",
        &std::env::current_exe()?,
    )?;
    let (project_id, initial_revision) = create_project(&service)?;
    let scene_id = SceneId::new("semantic-override-scene")?;
    let instance_id = ComponentInstanceId::new("semantic-override-instance")?;
    let instance = build_component_instance(
        &pack_manifest,
        scene_id.clone(),
        instance_id.clone(),
        "card",
        valid_values(),
        None,
    )?;
    let applied = apply_commands(
        &service,
        &project_id,
        &initial_revision,
        "semantic-override-add",
        vec![
            CompositionCommand::AddScene {
                scene_id: scene_id.clone(),
                duration: RationalTime::new(1, 1, 1)?,
            },
            CompositionCommand::SetPrimaryPlacement {
                placement: PlacementMode::Sequential {
                    ordered_refs: vec![scene_id],
                    constraints: Vec::new(),
                },
            },
            CompositionCommand::InstantiateComponent { instance },
        ],
    )?;
    let query = autov_contracts::semantic::SemanticTargetQuery {
        revision_id: applied.revision_id.clone(),
        scope: autov_contracts::semantic::SemanticTargetScope::Component {
            instance_id: instance_id.clone(),
        },
        key: autov_contracts::semantic::SemanticTargetKey::Slot {
            name: "title".to_owned(),
        },
        contract_version: autov_contracts::semantic::SemanticContractVersion::ComponentPack {
            pack_id: registered_pack.manifest.pack_id.clone(),
            version: registered_pack.manifest.version.clone(),
            hash: registered_pack.content_hash.clone(),
        },
        selection: autov_contracts::semantic::SemanticTargetSelection::Single,
    };
    let mut resolved: Option<autov_contracts::semantic::StableTargetRef> = None;
    for _ in 0..2 {
        match service.handle(HostRequest::ResolveComponentSemanticTarget(
            autov_contracts::semantic::ResolveComponentSemanticTargetRequest {
                query: query.clone(),
            },
        )) {
            HostResponse::SemanticTarget(
                autov_contracts::semantic::SemanticTargetResolution::Unique(matched),
            ) => {
                if let Some(previous) = &resolved {
                    assert_eq!(previous, &matched.target);
                } else {
                    resolved = Some(matched.target);
                }
            }
            other => panic!("semantic target resolution failed: {other:?}"),
        }
    }
    let autov_contracts::semantic::StableTargetRef::ComponentSubobject {
        instance_id: resolved_instance,
        subobject_id,
    } = resolved.ok_or("semantic query returned no target")?
    else {
        panic!("component scope must resolve a ComponentSubobject");
    };
    assert_eq!(subobject_id, "title");
    let expected_change_id = format!("{resolved_instance}:{subobject_id}:color");
    let command = CompositionCommand::SetComponentOverride {
        instance_id: resolved_instance,
        subobject_id,
        property: ComponentOverrideProperty::Color,
        value: ComponentOverrideValue::Color {
            color: Color::opaque(255, 0, 0),
        },
    };
    let preview_for = |actor: &str| -> Result<
        autov_contracts::proposal::PreviewChangeResult,
        Box<dyn std::error::Error>,
    > {
        match service.handle(HostRequest::PreviewChange(
            autov_contracts::proposal::PreviewChangeRequest {
                workspace_id: WorkspaceId::default_workspace()?,
                project_id: project_id.clone(),
                actor_id: actor.to_owned(),
                base_revision_id: applied.revision_id.clone(),
                targets: vec![autov_contracts::draft::DraftTarget::ProjectRoot],
                input_drafts: Vec::new(),
                commands: vec![command.clone()],
            },
        )) {
            HostResponse::ProposalPreview(preview) => Ok(preview),
            HostResponse::Error(error) => Err(Box::new(error)),
            other => Err(format!("unexpected preview response: {other:?}").into()),
        }
    };
    let agent_preview = preview_for("agent-color")?;
    let user_preview = preview_for("local-user")?;
    assert_ne!(agent_preview.proposal_id, user_preview.proposal_id);
    assert_eq!(agent_preview.changed_objects, user_preview.changed_objects);
    assert!(agent_preview.changed_objects.iter().any(|changed| {
        changed.kind == "component_override" && changed.id == expected_change_id
    }));
    let adopted = match service.handle(HostRequest::AdoptProposal(
        autov_contracts::proposal::AdoptProposalRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: project_id.clone(),
            actor_id: "agent-color".to_owned(),
            proposal_id: agent_preview.proposal_id.clone(),
            expected_base_revision_id: applied.revision_id.clone(),
            expected_input_drafts: Vec::new(),
            idempotency_key: "semantic-override-adopt".to_owned(),
        },
    )) {
        HostResponse::ProposalAdopted(adopted) => adopted,
        other => panic!("adopt semantic override proposal failed: {other:?}"),
    };
    let revision = adopted
        .revision
        .ok_or("semantic override proposal must create a revision")?;
    assert_eq!(revision.composition.components.len(), 1);
    assert_eq!(
        revision.composition.components[0]
            .manual_override
            .get("title")
            .and_then(|overrides| overrides.color),
        Some(Color::opaque(255, 0, 0))
    );
    match service.handle(HostRequest::AdoptProposal(
        autov_contracts::proposal::AdoptProposalRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: project_id.clone(),
            actor_id: "local-user".to_owned(),
            proposal_id: user_preview.proposal_id,
            expected_base_revision_id: applied.revision_id,
            expected_input_drafts: Vec::new(),
            idempotency_key: "semantic-override-stale".to_owned(),
        },
    )) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::StaleProposal),
        other => panic!("stale semantic override proposal must not adopt: {other:?}"),
    }
    Ok(())
}

#[test]
fn resolved_semantic_multiple_targets_are_previewed_as_explicit_ids_and_compile_without_semantics(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("resolved-multiple-compile")?;
    let service = service(&workspace);
    let mut pack_manifest = manifest();
    pack_manifest.components[0].semantics =
        vec![autov_contracts::semantic_source::ComponentSemanticEntry {
            key: autov_contracts::semantic::SemanticTargetKey::Role {
                name: "card-parts".to_owned(),
            },
            targets: vec!["title".to_owned(), "subtitle".to_owned()],
            locked: false,
        }];
    let pack_path = write_manifest(&workspace, "resolved-multiple-pack.json", &pack_manifest);
    let registered_pack = register_pack(
        &service,
        &pack_path,
        "review:pack-resolved-multiple@1",
        &std::env::current_exe()?,
    )?;
    let (project_id, initial_revision) = create_project(&service)?;
    let scene_id = SceneId::new("resolved-multiple-scene")?;
    let instance_id = ComponentInstanceId::new("resolved-multiple-instance")?;
    let instance = build_component_instance(
        &pack_manifest,
        scene_id.clone(),
        instance_id.clone(),
        "card",
        valid_values(),
        None,
    )?;
    let applied = apply_commands(
        &service,
        &project_id,
        &initial_revision,
        "resolved-multiple-add",
        vec![
            CompositionCommand::AddScene {
                scene_id: scene_id.clone(),
                duration: RationalTime::new(1, 1, 1)?,
            },
            CompositionCommand::SetPrimaryPlacement {
                placement: PlacementMode::Sequential {
                    ordered_refs: vec![scene_id],
                    constraints: Vec::new(),
                },
            },
            CompositionCommand::InstantiateComponent { instance },
        ],
    )?;
    let compile_plan = |revision_id: &RevisionId| -> Result<
        autov_contracts::plan::PlanEnvelope,
        Box<dyn std::error::Error>,
    > {
        match service.handle(HostRequest::CreateProductionPlan(
            CreateProductionPlanRequest {
                project_id: project_id.clone(),
                revision_id: Some(revision_id.clone()),
                fps: Fps::new(30, 1)?,
                fonts: vec![FontResource {
                    family: "Noto Sans SC".to_owned(),
                    path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                    sha256: ContentHash::from_bytes(b"font"),
                }],
                video_codec: None,
            },
        )) {
            HostResponse::Plan(plan) => Ok(plan),
            HostResponse::Error(error) => Err(Box::new(error)),
            other => Err(format!("unexpected production plan response: {other:?}").into()),
        }
    };
    let project_head = |service: &HostService| -> Result<RevisionId, Box<dyn std::error::Error>> {
        match service.handle(HostRequest::ProjectGet {
            project_id: project_id.clone(),
        }) {
            HostResponse::Project(Some(project)) => Ok(project.head_revision_id),
            other => Err(format!("unexpected project response: {other:?}").into()),
        }
    };
    let old_plan_before = compile_plan(&applied.revision_id)?;
    let query = autov_contracts::semantic::SemanticTargetQuery {
        revision_id: applied.revision_id.clone(),
        scope: autov_contracts::semantic::SemanticTargetScope::Component {
            instance_id: instance_id.clone(),
        },
        key: autov_contracts::semantic::SemanticTargetKey::Role {
            name: "card-parts".to_owned(),
        },
        contract_version: autov_contracts::semantic::SemanticContractVersion::ComponentPack {
            pack_id: registered_pack.manifest.pack_id.clone(),
            version: registered_pack.manifest.version.clone(),
            hash: registered_pack.content_hash.clone(),
        },
        selection: autov_contracts::semantic::SemanticTargetSelection::Multiple { max_matches: 2 },
    };
    let matches = match service.handle(HostRequest::ResolveComponentSemanticTarget(
        autov_contracts::semantic::ResolveComponentSemanticTargetRequest {
            query: query.clone(),
        },
    )) {
        HostResponse::SemanticTarget(
            autov_contracts::semantic::SemanticTargetResolution::Multiple { matches },
        ) => matches,
        other => panic!("explicit multiple semantic selection failed: {other:?}"),
    };
    assert_eq!(matches.len(), 2);
    assert_eq!(project_head(&service)?, applied.revision_id);
    let mut explicit_targets = BTreeMap::new();
    for matched in &matches {
        let autov_contracts::semantic::StableTargetRef::ComponentSubobject {
            instance_id: matched_instance,
            subobject_id,
        } = &matched.target
        else {
            panic!("component scope must resolve explicit component subobjects");
        };
        assert_eq!(matched_instance, &instance_id);
        explicit_targets.insert(subobject_id.clone(), matched.source.clone());
    }
    assert_eq!(
        explicit_targets.keys().cloned().collect::<Vec<_>>(),
        vec!["subtitle".to_owned(), "title".to_owned()]
    );
    assert!(explicit_targets.values().all(|source| source
        .starts_with("component_pack:pack-card@1.0.0#component:card#role:card-parts")));
    let title_color = Color::opaque(255, 0, 0);
    let subtitle_color = Color::opaque(0, 255, 0);
    let command_for = |subobject_id: &str, color: Color| CompositionCommand::SetComponentOverride {
        instance_id: instance_id.clone(),
        subobject_id: subobject_id.to_owned(),
        property: ComponentOverrideProperty::Color,
        value: ComponentOverrideValue::Color { color },
    };
    let commands = vec![
        command_for("title", title_color),
        command_for("subtitle", subtitle_color),
    ];
    let preview = match service.handle(HostRequest::PreviewChange(
        autov_contracts::proposal::PreviewChangeRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: project_id.clone(),
            actor_id: "resolved-preview".to_owned(),
            base_revision_id: applied.revision_id.clone(),
            targets: vec![autov_contracts::draft::DraftTarget::ProjectRoot],
            input_drafts: Vec::new(),
            commands,
        },
    )) {
        HostResponse::ProposalPreview(preview) => preview,
        other => panic!("unexpected multiple semantic preview response: {other:?}"),
    };
    let expected_changes = BTreeSet::from([
        format!("{instance_id}:subtitle:color"),
        format!("{instance_id}:title:color"),
    ]);
    let actual_changes = preview
        .changed_objects
        .iter()
        .filter(|changed| changed.kind == "component_override")
        .map(|changed| changed.id.clone())
        .collect::<BTreeSet<_>>();
    assert_eq!(actual_changes, expected_changes);
    assert_eq!(project_head(&service)?, applied.revision_id);
    let adopted = match service.handle(HostRequest::AdoptProposal(
        autov_contracts::proposal::AdoptProposalRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: project_id.clone(),
            actor_id: "resolved-preview".to_owned(),
            proposal_id: preview.proposal_id,
            expected_base_revision_id: applied.revision_id.clone(),
            expected_input_drafts: Vec::new(),
            idempotency_key: "resolved-multiple-adopt".to_owned(),
        },
    )) {
        HostResponse::ProposalAdopted(adopted) => adopted,
        other => panic!("adopt multiple semantic override proposal failed: {other:?}"),
    };
    let revision = adopted
        .revision
        .ok_or("multiple semantic override proposal must create a revision")?;
    assert_eq!(project_head(&service)?, revision.revision_id);
    assert_eq!(
        revision.composition.components[0]
            .manual_override
            .get("title")
            .and_then(|overrides| overrides.color),
        Some(title_color)
    );
    assert_eq!(
        revision.composition.components[0]
            .manual_override
            .get("subtitle")
            .and_then(|overrides| overrides.color),
        Some(subtitle_color)
    );
    let plan = compile_plan(&revision.revision_id)?;
    assert_eq!(
        plan.contract
            .input_asset_hashes
            .get("component-pack:pack-card@1.0.0"),
        Some(&registered_pack.content_hash)
    );
    let render = plan
        .contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::RenderScene2D { spec } => Some(spec.as_ref()),
            _ => None,
        })
        .ok_or("compiled semantic override plan has no render node")?;
    assert_eq!(render.revision_id, revision.revision_id);
    assert!(
        render.composition.components.is_empty(),
        "compiler must expand component instances before execution"
    );
    let rendered_text_colors = render
        .composition
        .scenes
        .iter()
        .flat_map(|scene| scene.layers.iter())
        .filter_map(|layer| match &layer.content {
            LayerContent::Text(text) => Some(text.color),
            LayerContent::Rect(_) | LayerContent::Image(_) => None,
        })
        .collect::<Vec<_>>();
    assert!(rendered_text_colors.contains(&title_color));
    assert!(rendered_text_colors.contains(&subtitle_color));
    let plan_json = serde_json::to_string(&plan)?;
    assert!(!plan_json.contains("card-parts"));
    assert!(
        !plan_json.contains("semantic"),
        "semantic substring context: {}",
        plan_json
            .find("semantic")
            .map(|index| &plan_json[index.saturating_sub(80)..(index + 120).min(plan_json.len())])
            .unwrap_or("")
    );
    let old_plan_after = compile_plan(&applied.revision_id)?;
    assert_eq!(old_plan_before.plan_id, old_plan_after.plan_id);
    assert_eq!(
        old_plan_before.canonical_plan_hash,
        old_plan_after.canonical_plan_hash
    );
    let old_render = old_plan_after
        .contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::RenderScene2D { spec } => Some(spec.as_ref()),
            _ => None,
        })
        .ok_or("old semantic override plan has no render node")?;
    let old_rendered_text_colors = old_render
        .composition
        .scenes
        .iter()
        .flat_map(|scene| scene.layers.iter())
        .filter_map(|layer| match &layer.content {
            LayerContent::Text(text) => Some(text.color),
            LayerContent::Rect(_) | LayerContent::Image(_) => None,
        })
        .collect::<Vec<_>>();
    assert!(!old_rendered_text_colors.contains(&title_color));
    assert!(!old_rendered_text_colors.contains(&subtitle_color));
    Ok(())
}

#[test]
fn agent_tool_authorization_requirement_stops_run_with_pending_item(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("agent-pending-auth")?;
    let service = service(&workspace);
    let (project_id, initial_revision) = create_project(&service)?;
    let run = autov_contracts::agent_run::AgentRunRecord::new(
        "run-pending-auth".to_owned(),
        project_id.clone(),
        initial_revision.clone(),
        autov_contracts::agent_run::AgentRunMode::Assisted,
        autov_contracts::agent_run::AgentRunLimits {
            max_steps: 5,
            max_elapsed_ms: 10_000,
            max_cost_units: 100,
            max_consecutive_failures: 3,
        },
        Vec::new(),
        1_000,
    )?;
    match service.handle(HostRequest::CreateAgentRun(Box::new(run))) {
        HostResponse::AgentRun(Some(_)) => {}
        other => panic!("create pending-auth AgentRun failed: {other:?}"),
    }
    let call = autov_contracts::mcp::McpToolCall {
        name: "create_import_plan".to_owned(),
        arguments: serde_json::to_value(autov_contracts::api::CreateImportPlanRequest {
            url: "https://example.invalid/source.mp4".to_owned(),
            purpose: autov_contracts::capability::SourceFetchPurpose::ImportForEditing,
            access_right_confirmed: true,
            use_right_confirmed: true,
            declarant: "agent".to_owned(),
            max_bytes: 1_000_000,
            acquired_at_ms: 1_000,
        })?,
    };
    match service.handle(HostRequest::InvokeAgentTool {
        run_id: "run-pending-auth".to_owned(),
        call,
    }) {
        HostResponse::AgentToolCall(outcome) => {
            match &*outcome.response {
                HostResponse::Error(error) => {
                    assert_eq!(error.code, ErrorCode::AuthorizationRequired);
                    assert_eq!(error.stage.as_deref(), Some("tool_gateway"));
                }
                other => panic!("protected agent tool must return an error: {other:?}"),
            }
            assert_eq!(
                outcome.run.status,
                autov_contracts::agent_run::AgentRunStatus::Stopped
            );
            assert_eq!(
                outcome.run.stop_reason,
                Some(autov_contracts::agent_run::AgentRunStopReason::PermissionDenied)
            );
            assert_eq!(outcome.run.usage.steps, 0);
            assert!(outcome.run.tool_calls.is_empty());
            assert_eq!(
                outcome.run.pending_items,
                vec![
                    autov_contracts::agent_run::AgentRunPendingItem::AuthorizationRequired {
                        tool_name: "create_import_plan".to_owned(),
                    }
                ]
            );
        }
        other => panic!("authorization-required agent tool must stop the run: {other:?}"),
    }
    match service.handle(HostRequest::GetAgentRun {
        run_id: "run-pending-auth".to_owned(),
    }) {
        HostResponse::AgentRun(Some(loaded)) => {
            assert_eq!(
                loaded.status,
                autov_contracts::agent_run::AgentRunStatus::Stopped
            );
            assert_eq!(
                loaded.pending_items,
                vec![
                    autov_contracts::agent_run::AgentRunPendingItem::AuthorizationRequired {
                        tool_name: "create_import_plan".to_owned(),
                    }
                ]
            );
            assert_eq!(loaded.usage.steps, 0);
        }
        other => panic!("get pending-auth AgentRun failed: {other:?}"),
    }
    let after_stop = autov_contracts::mcp::McpToolCall {
        name: "get_revision".to_owned(),
        arguments: serde_json::json!({ "revision_id": initial_revision.as_str() }),
    };
    match service.handle(HostRequest::InvokeAgentTool {
        run_id: "run-pending-auth".to_owned(),
        call: after_stop,
    }) {
        HostResponse::Error(error) => {
            assert_eq!(error.code, ErrorCode::ValidationFailed);
            assert!(error.message.contains("agent run is not running"));
        }
        other => panic!("stopped pending-auth run must reject tools: {other:?}"),
    }
    Ok(())
}

#[test]
fn agent_run_budget_stop_records_pending_proposal() -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("agent-pending-budget")?;
    let service = service(&workspace);
    let (project_id, initial_revision) = create_project(&service)?;
    let scene_id = SceneId::new("pending-budget-scene")?;
    let applied = apply_commands(
        &service,
        &project_id,
        &initial_revision,
        "pending-budget-add-scene",
        vec![CompositionCommand::AddScene {
            scene_id: scene_id.clone(),
            duration: RationalTime::new(1, 1, 1)?,
        }],
    )?;
    let run = autov_contracts::agent_run::AgentRunRecord::new(
        "run-pending-budget".to_owned(),
        project_id.clone(),
        applied.revision_id.clone(),
        autov_contracts::agent_run::AgentRunMode::Assisted,
        autov_contracts::agent_run::AgentRunLimits {
            max_steps: 1,
            max_elapsed_ms: 10_000,
            max_cost_units: 100,
            max_consecutive_failures: 3,
        },
        Vec::new(),
        1_000,
    )?;
    match service.handle(HostRequest::CreateAgentRun(Box::new(run))) {
        HostResponse::AgentRun(Some(_)) => {}
        other => panic!("create pending-budget AgentRun failed: {other:?}"),
    }
    let preview = autov_contracts::proposal::PreviewChangeRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        actor_id: "agent".to_owned(),
        base_revision_id: applied.revision_id.clone(),
        targets: vec![autov_contracts::draft::DraftTarget::ProjectRoot],
        input_drafts: Vec::new(),
        commands: vec![CompositionCommand::SetSceneDuration {
            scene_id,
            duration: RationalTime::new(2, 1, 1)?,
        }],
    };
    let pending_proposal = match service.handle(HostRequest::InvokeAgentTool {
        run_id: "run-pending-budget".to_owned(),
        call: autov_contracts::mcp::McpToolCall {
            name: "preview_change".to_owned(),
            arguments: serde_json::to_value(&preview)?,
        },
    }) {
        HostResponse::AgentToolCall(outcome) => {
            let proposal_id = match &*outcome.response {
                HostResponse::ProposalPreview(result) => result.proposal_id.clone(),
                other => panic!("preview_change must return a proposal: {other:?}"),
            };
            assert_eq!(
                outcome.run.status,
                autov_contracts::agent_run::AgentRunStatus::Stopped
            );
            assert_eq!(
                outcome.run.stop_reason,
                Some(autov_contracts::agent_run::AgentRunStopReason::MaxSteps)
            );
            assert_eq!(outcome.run.usage.steps, 1);
            assert_eq!(
                outcome.run.pending_items,
                vec![
                    autov_contracts::agent_run::AgentRunPendingItem::ProposalAdoption {
                        proposal_id: proposal_id.clone(),
                    }
                ]
            );
            proposal_id
        }
        other => panic!("budget-exhausting preview_change failed: {other:?}"),
    };
    match service.handle(HostRequest::GetAgentRun {
        run_id: "run-pending-budget".to_owned(),
    }) {
        HostResponse::AgentRun(Some(loaded)) => {
            assert_eq!(
                loaded.pending_items,
                vec![
                    autov_contracts::agent_run::AgentRunPendingItem::ProposalAdoption {
                        proposal_id: pending_proposal,
                    }
                ]
            );
        }
        other => panic!("get pending-budget AgentRun failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn capability_disclosure_l1_lists_reviewed_recipe_slots_and_gaps(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("capability-l1-recipe-slots")?;
    let service = service(&workspace);
    let pack = manifest();
    let manifest_path = write_manifest(&workspace, "disclosure-pack.json", &pack);
    register_pack(
        &service,
        &manifest_path,
        "review:disclosure-pack@1.0.0",
        &std::env::current_exe()?,
    )?;
    let recipe = autov_contracts::recipe::RecipeManifest {
        schema_version: autov_contracts::recipe::RECIPE_SCHEMA_VERSION,
        recipe_id: "recipe.disclosure.training".to_owned(),
        version: "1.0.0".to_owned(),
        title: "Disclosure recipe".to_owned(),
        summary: "Reviewed route disclosed at L1".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: vec!["script".to_owned()],
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![autov_contracts::recipe::RecipeComponentPin {
            pack_id: pack.pack_id.clone(),
            version: pack.version.clone(),
            component_id: "card".to_owned(),
        }],
        scenes: Vec::new(),
        optional_branches: Vec::new(),
        prerequisites: Vec::new(),
    };
    let recipe_path = workspace.path.join("disclosure-recipe.json");
    std::fs::write(&recipe_path, serde_json::to_vec(&recipe)?)?;
    let registered = match service.handle_for_client(
        HostRequest::RegisterPackDocument(autov_contracts::api::RegisterPackDocumentRequest {
            kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
            source_path: recipe_path.to_string_lossy().into_owned(),
            review_ref: "review:disclosure-recipe@1".to_owned(),
        }),
        Some(&std::env::current_exe()?),
    ) {
        HostResponse::PackDocument(Some(registered)) => registered,
        other => panic!("register disclosure recipe failed: {other:?}"),
    };
    let mut missing_recipe = recipe.clone();
    missing_recipe.recipe_id = "recipe.disclosure.missing".to_owned();
    missing_recipe.components[0].pack_id = PackId::new("pack-disclosure-missing")?;
    let missing_path = workspace.path.join("disclosure-missing-recipe.json");
    std::fs::write(&missing_path, serde_json::to_vec(&missing_recipe)?)?;
    match service.handle_for_client(
        HostRequest::RegisterPackDocument(autov_contracts::api::RegisterPackDocumentRequest {
            kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
            source_path: missing_path.to_string_lossy().into_owned(),
            review_ref: "review:disclosure-recipe-missing@1".to_owned(),
        }),
        Some(&std::env::current_exe()?),
    ) {
        HostResponse::PackDocument(Some(_)) => {}
        other => panic!("register missing-pin recipe failed: {other:?}"),
    }
    let disclosure = match service.handle(HostRequest::GetCapabilityDisclosure(
        autov_contracts::observation::CapabilityDisclosureRequest {
            capability_id: autov_contracts::capability::CapabilityId::Scene2DRender,
            level: autov_contracts::observation::CapabilityDisclosureLevel::L1,
            expected_version: None,
            expected_build_hash: None,
        },
    )) {
        HostResponse::CapabilityDisclosure(disclosure) => disclosure,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("get L1 disclosure failed: {other:?}"),
    };
    let autov_contracts::observation::CapabilityDisclosureBody::L1 {
        reviewed_recipes,
        reviewed_recipes_truncated,
        ..
    } = &disclosure.body
    else {
        panic!("expected L1 body");
    };
    assert!(!reviewed_recipes_truncated);
    let available = reviewed_recipes
        .iter()
        .find(|recipe| recipe.recipe_id == "recipe.disclosure.training")
        .expect("available reviewed recipe disclosed");
    assert!(available.available);
    assert_eq!(available.content_hash, registered.content_hash);
    assert_eq!(available.required_inputs, ["script"]);
    assert_eq!(available.allowed_features, ["2d"]);
    assert_eq!(available.slots.len(), 4);
    let title = available
        .slots
        .iter()
        .find(|slot| slot.slot_name == "title")
        .expect("title slot");
    assert_eq!(title.component_id, "card");
    assert_eq!(
        title.kind,
        autov_contracts::component_pack::ComponentSlotKind::Text
    );
    assert!(title.required);
    assert!(title.has_default);
    assert_eq!(title.max_text_bytes, Some(32));
    let count = available
        .slots
        .iter()
        .find(|slot| slot.slot_name == "count")
        .expect("count slot");
    assert_eq!(count.minimum, Some(0.0));
    assert_eq!(count.maximum, Some(10.0));
    assert_eq!(count.unit.as_deref(), Some("items"));
    let missing = reviewed_recipes
        .iter()
        .find(|recipe| recipe.recipe_id == "recipe.disclosure.missing")
        .expect("recipe with missing pin disclosed as gap");
    assert!(!missing.available);
    assert!(missing.slots.is_empty());
    Ok(())
}

#[test]
fn capability_disclosure_l1_truncates_reviewed_recipes_deterministically(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("capability-l1-recipe-truncation")?;
    let service = service(&workspace);
    let trusted = std::env::current_exe()?;
    let total = autov_contracts::observation::MAX_DISCLOSED_REVIEWED_RECIPES + 1;
    for index in 0..total {
        let recipe = autov_contracts::recipe::RecipeManifest {
            schema_version: autov_contracts::recipe::RECIPE_SCHEMA_VERSION,
            recipe_id: format!("recipe.truncate.{index:03}"),
            version: "1.0.0".to_owned(),
            title: format!("Truncation recipe {index:03}"),
            summary: "Reviewed route exercise for L1 truncation".to_owned(),
            scenario_tags: vec!["training".to_owned()],
            required_inputs: vec!["script".to_owned()],
            allowed_features: BTreeSet::from(["2d".to_owned()]),
            components: vec![autov_contracts::recipe::RecipeComponentPin {
                pack_id: PackId::new("pack.truncate.missing")?,
                version: "1.0.0".to_owned(),
                component_id: "card".to_owned(),
            }],
            scenes: Vec::new(),
            optional_branches: Vec::new(),
            prerequisites: Vec::new(),
        };
        let path = workspace.path.join(format!("truncate-{index:03}.json"));
        std::fs::write(&path, serde_json::to_vec(&recipe)?)?;
        match service.handle_for_client(
            HostRequest::RegisterPackDocument(autov_contracts::api::RegisterPackDocumentRequest {
                kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
                source_path: path.to_string_lossy().into_owned(),
                review_ref: format!("review:truncation-{index:03}@1"),
            }),
            Some(trusted.as_path()),
        ) {
            HostResponse::PackDocument(Some(_)) => {}
            HostResponse::Error(error) => return Err(Box::new(error)),
            other => panic!("register truncation recipe failed: {other:?}"),
        }
    }
    let disclosure = match service.handle(HostRequest::GetCapabilityDisclosure(
        autov_contracts::observation::CapabilityDisclosureRequest {
            capability_id: autov_contracts::capability::CapabilityId::Scene2DRender,
            level: autov_contracts::observation::CapabilityDisclosureLevel::L1,
            expected_version: None,
            expected_build_hash: None,
        },
    )) {
        HostResponse::CapabilityDisclosure(disclosure) => disclosure,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("get L1 disclosure failed: {other:?}"),
    };
    let autov_contracts::observation::CapabilityDisclosureBody::L1 {
        reviewed_recipes,
        reviewed_recipes_truncated,
        ..
    } = &disclosure.body
    else {
        panic!("expected L1 body");
    };
    assert_eq!(
        reviewed_recipes.len(),
        autov_contracts::observation::MAX_DISCLOSED_REVIEWED_RECIPES
    );
    assert!(reviewed_recipes_truncated);
    assert_eq!(
        reviewed_recipes
            .first()
            .map(|recipe| recipe.recipe_id.as_str()),
        Some("recipe.truncate.000")
    );
    assert_eq!(
        reviewed_recipes
            .last()
            .map(|recipe| recipe.recipe_id.as_str()),
        Some("recipe.truncate.063")
    );
    assert!(reviewed_recipes
        .iter()
        .all(|recipe| recipe.recipe_id != "recipe.truncate.064"));
    assert!(reviewed_recipes
        .iter()
        .all(|recipe| !recipe.available && recipe.slots.is_empty()));
    Ok(())
}

#[test]
fn capability_disclosure_l1_slots_align_with_l2_render_schema(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("capability-l1-l2-link")?;
    let service = service(&workspace);
    let pack = manifest();
    let manifest_path = write_manifest(&workspace, "l2-link-pack.json", &pack);
    register_pack(
        &service,
        &manifest_path,
        "review:l2-link-pack@1.0.0",
        Path::new(&std::env::current_exe()?),
    )?;
    let recipe = autov_contracts::recipe::RecipeManifest {
        schema_version: autov_contracts::recipe::RECIPE_SCHEMA_VERSION,
        recipe_id: "recipe.l2.link".to_owned(),
        version: "1.0.0".to_owned(),
        title: "L1/L2 linkage recipe".to_owned(),
        summary: "Reviewed recipe whose Slots are summarized at L1 and typed by L2".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: vec!["script".to_owned()],
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![autov_contracts::recipe::RecipeComponentPin {
            pack_id: pack.pack_id.clone(),
            version: pack.version.clone(),
            component_id: "card".to_owned(),
        }],
        scenes: Vec::new(),
        optional_branches: Vec::new(),
        prerequisites: Vec::new(),
    };
    let recipe_path = workspace.path.join("l2-link-recipe.json");
    std::fs::write(&recipe_path, serde_json::to_vec(&recipe)?)?;
    match service.handle_for_client(
        HostRequest::RegisterPackDocument(autov_contracts::api::RegisterPackDocumentRequest {
            kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
            source_path: recipe_path.to_string_lossy().into_owned(),
            review_ref: "review:l2-link-recipe@1".to_owned(),
        }),
        Some(Path::new(&std::env::current_exe()?)),
    ) {
        HostResponse::PackDocument(Some(_)) => {}
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("register L1/L2 recipe failed: {other:?}"),
    }
    let disclosure = |level| match service.handle(HostRequest::GetCapabilityDisclosure(
        autov_contracts::observation::CapabilityDisclosureRequest {
            capability_id: autov_contracts::capability::CapabilityId::Scene2DRender,
            level,
            expected_version: None,
            expected_build_hash: None,
        },
    )) {
        HostResponse::CapabilityDisclosure(disclosure) => Ok(disclosure),
        HostResponse::Error(error) => Err(Box::new(error) as Box<dyn std::error::Error>),
        other => panic!("get capability disclosure failed: {other:?}"),
    };
    let l1 = disclosure(autov_contracts::observation::CapabilityDisclosureLevel::L1)?;
    let autov_contracts::observation::CapabilityDisclosureBody::L1 {
        reviewed_recipes, ..
    } = &l1.body
    else {
        panic!("expected L1 body");
    };
    let recipe = reviewed_recipes
        .iter()
        .find(|recipe| recipe.recipe_id == "recipe.l2.link")
        .ok_or("L1 must disclose the registered recipe")?;
    assert!(recipe.available);
    let registered_slot_kinds = recipe
        .slots
        .iter()
        .map(|slot| slot.kind)
        .collect::<Vec<_>>();
    assert!(
        registered_slot_kinds.contains(&autov_contracts::component_pack::ComponentSlotKind::Text)
    );
    assert!(
        registered_slot_kinds.contains(&autov_contracts::component_pack::ComponentSlotKind::Number)
    );
    assert!(
        registered_slot_kinds.contains(&autov_contracts::component_pack::ComponentSlotKind::Asset)
    );
    assert!(recipe
        .slots
        .iter()
        .any(|slot| slot.slot_name == "title" && slot.required && slot.has_default));

    let l2 = disclosure(autov_contracts::observation::CapabilityDisclosureLevel::L2)?;
    let autov_contracts::observation::CapabilityDisclosureBody::L2 { full_schema } = &l2.body
    else {
        panic!("expected L2 body");
    };
    let definitions = full_schema
        .get("$defs")
        .or_else(|| full_schema.get("definitions"))
        .ok_or("L2 RenderSpec schema must contain definitions")?;
    let slot_value = definitions
        .get("ComponentSlotValue")
        .ok_or("L2 schema must define ComponentSlotValue")?;
    let slot_value_text = serde_json::to_string(slot_value)?;
    for kind in ["text", "number", "boolean", "asset"] {
        assert!(
            slot_value_text.contains(&format!("\"{kind}\"")),
            "L2 ComponentSlotValue must declare kind {kind}"
        );
    }
    let instance = definitions
        .get("ComponentInstance")
        .ok_or("L2 schema must define ComponentInstance")?;
    let instance_text = serde_json::to_string(instance)?;
    assert!(instance_text.contains("slot_values"));
    Ok(())
}

#[test]
fn compile_revision_prerequisites_reads_pinned_reviewed_recipe(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("revision-prerequisite-pin")?;
    let service = service(&workspace);
    let ffmpeg_provider = autov_core::plan_support::default_provider_builds()
        .get(autov_core::plan_support::FFMPEG_PROVIDER_ID)
        .cloned()
        .ok_or("ffmpeg provider build must exist")?;
    let declaration =
        |id: &str, branch: &str| -> autov_contracts::prerequisite::RecipePrerequisiteDeclaration {
            autov_contracts::prerequisite::RecipePrerequisiteDeclaration {
                declaration_id: id.to_owned(),
                branch_ids: vec![branch.to_owned()],
                capability: autov_contracts::capability::CapabilityId::MediaProbe,
                parameters: autov_contracts::plan::NodeParameters::MediaProbe {
                    request: autov_contracts::capability::MediaProbeRequest {
                        source: autov_contracts::capability::FileSource {
                            path: "lesson.mp4".to_owned(),
                            content_hash: ContentHash::from_bytes(b"lesson-source"),
                            byte_len: 1024,
                        },
                    },
                },
                provider: ffmpeg_provider.clone(),
                output_contract: autov_contracts::plan::OutputContract {
                    media_type: "application/json".to_owned(),
                    artifact_kind: autov_contracts::content::ArtifactKind::MediaProbe,
                    width: None,
                    height: None,
                    fps: None,
                    frame_count: None,
                },
                input_hashes: BTreeMap::from([(
                    "source".to_owned(),
                    ContentHash::from_bytes(b"lesson-source"),
                )]),
                effects: BTreeSet::from([autov_contracts::plan::EffectKind::LocalCompute]),
            }
        };
    let recipe = autov_contracts::recipe::RecipeManifest {
        schema_version: autov_contracts::recipe::RECIPE_SCHEMA_VERSION,
        recipe_id: "recipe.prerequisite.pinned".to_owned(),
        version: "1.0.0".to_owned(),
        title: "Pinned prerequisite recipe".to_owned(),
        summary: "Recipe pins shared reviewed prerequisites".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: vec!["script".to_owned()],
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: Vec::new(),
        scenes: Vec::new(),
        optional_branches: vec![
            autov_contracts::recipe::RecipeOptionalBranch {
                branch_id: "existing-narration".to_owned(),
                description: "Reuse adopted narration".to_owned(),
                kind: autov_contracts::recipe::RecipeBranchKind::Note,
            },
            autov_contracts::recipe::RecipeOptionalBranch {
                branch_id: "note".to_owned(),
                description: "Add a note branch".to_owned(),
                kind: autov_contracts::recipe::RecipeBranchKind::Note,
            },
        ],
        prerequisites: vec![
            declaration("d1", "existing-narration"),
            declaration("d2", "note"),
        ],
    };
    let recipe_path = workspace.path.join("pinned-recipe.json");
    std::fs::write(&recipe_path, serde_json::to_vec(&recipe)?)?;
    let registered = match service.handle_for_client(
        HostRequest::RegisterPackDocument(autov_contracts::api::RegisterPackDocumentRequest {
            kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
            source_path: recipe_path.to_string_lossy().into_owned(),
            review_ref: "review:pinned-recipe@1".to_owned(),
        }),
        Some(std::path::Path::new(&std::env::current_exe()?)),
    ) {
        HostResponse::PackDocument(Some(document)) => document,
        other => panic!("register pinned recipe failed: {other:?}"),
    };
    let (project_id, initial_revision) = create_project(&service)?;
    let upgraded = {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        autov_core::pack_documents::upgrade_pack_document(
            &mut uow,
            &autov_contracts::pack_document::UpgradePackRequest {
                project_id: project_id.clone(),
                base_revision_id: initial_revision.clone(),
                idempotency_key: "pin-recipe-prerequisite".to_owned(),
                kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
                pack_id: PackId::new("recipe.prerequisite.pinned")?,
                to_version: "1.0.0".to_owned(),
                actor: "test".to_owned(),
            },
            2_000,
        )?
    };
    let result = match service.handle(HostRequest::CompileRevisionPrerequisites(
        autov_contracts::prerequisite::RevisionPrerequisiteRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: project_id.clone(),
            revision_id: upgraded.revision_id.clone(),
            rules_version: "rules-1".to_owned(),
            budget_units: 100,
        },
    )) {
        HostResponse::RevisionPrerequisites(result) => result,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("compile revision prerequisites failed: {other:?}"),
    };
    assert_eq!(result.revision_id, upgraded.revision_id);
    assert_eq!(result.recipes.len(), 1);
    let compiled = &result.recipes[0];
    assert_eq!(compiled.recipe_id, recipe.recipe_id);
    assert_eq!(compiled.recipe_version, recipe.version);
    assert_eq!(compiled.recipe_hash, registered.content_hash);
    assert_eq!(compiled.nodes.len(), 1);
    let node = &compiled.nodes[0];
    assert!(node.shared);
    assert!(node.pure_compute);
    assert_eq!(node.required_by, ["existing-narration", "note"]);
    assert_eq!(node.source_declaration_ids, ["d1", "d2"]);
    assert_eq!(compiled.merged_declaration_count, 1);
    let plan_request = autov_contracts::prerequisite::RevisionPrerequisitePlanRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        revision_id: upgraded.revision_id.clone(),
        rules_version: "rules-1".to_owned(),
        budget_units: 100,
        recipe_id: recipe.recipe_id.clone(),
        recipe_version: recipe.version.clone(),
        node_id: node.node_id.clone(),
    };
    let plan = match service.handle(HostRequest::CreateRevisionPrerequisitePlan(
        plan_request.clone(),
    )) {
        HostResponse::Plan(plan) => plan,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("create revision prerequisite plan failed: {other:?}"),
    };
    assert_eq!(
        plan.contract.purpose,
        autov_contracts::plan::PlanPurpose::Prepare
    );
    assert_eq!(
        plan.contract.scope,
        autov_contracts::plan::PlanScope::Project {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: project_id.clone(),
        }
    );
    match &plan.contract.body {
        autov_contracts::plan::PlanBody::Preparation(spec) => {
            assert_eq!(
                spec.preparation_kind,
                autov_contracts::plan::PreparationKind::Generic
            );
            assert_eq!(
                spec.adoption_target_base_revision,
                Some(upgraded.revision_id.clone())
            );
            assert_eq!(
                spec.input_refs,
                vec![autov_contracts::plan::InputRef::File(
                    autov_contracts::capability::FileSource {
                        path: "lesson.mp4".to_owned(),
                        content_hash: ContentHash::from_bytes(b"lesson-source"),
                        byte_len: 1024,
                    }
                )]
            );
            assert_eq!(spec.candidate_output_contract, node.output_contract);
        }
        other => panic!("prerequisite plan must have a Preparation body: {other:?}"),
    }
    assert_eq!(plan.contract.graph.nodes.len(), 1);
    assert_eq!(plan.contract.graph.nodes[0].node_id, node.node_id);
    assert_eq!(plan.contract.graph.nodes[0].capability, node.capability);
    assert_eq!(plan.contract.graph.nodes[0].parameters, node.parameters);
    assert_eq!(
        plan.contract.graph.nodes[0].output_contract,
        node.output_contract
    );
    assert!(plan
        .contract
        .effects
        .contains(&autov_contracts::plan::EffectKind::LocalCompute));
    assert_eq!(plan.contract.input_asset_hashes, node.input_hashes);
    let replay = match service.handle(HostRequest::CreateRevisionPrerequisitePlan(plan_request)) {
        HostResponse::Plan(plan) => plan,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("replay revision prerequisite plan failed: {other:?}"),
    };
    assert_eq!(replay.plan_id, plan.plan_id);
    assert_eq!(replay.canonical_plan_hash, plan.canonical_plan_hash);
    assert_eq!(replay.contract, plan.contract);
    let no_pins = match service.handle(HostRequest::CompileRevisionPrerequisites(
        autov_contracts::prerequisite::RevisionPrerequisiteRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: project_id.clone(),
            revision_id: initial_revision,
            rules_version: "rules-1".to_owned(),
            budget_units: 100,
        },
    )) {
        HostResponse::RevisionPrerequisites(result) => result,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("compile revision with no Recipe pins failed: {other:?}"),
    };
    assert!(no_pins.recipes.is_empty());
    match service.handle(HostRequest::CompileRevisionPrerequisites(
        autov_contracts::prerequisite::RevisionPrerequisiteRequest {
            workspace_id: WorkspaceId::new("foreign-workspace")?,
            project_id: project_id.clone(),
            revision_id: upgraded.revision_id.clone(),
            rules_version: "rules-1".to_owned(),
            budget_units: 100,
        },
    )) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::WorkspaceMismatch),
        other => panic!("foreign workspace prerequisite request must fail: {other:?}"),
    }
    let missing_recipe_plan = autov_contracts::prerequisite::RevisionPrerequisitePlanRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        revision_id: upgraded.revision_id.clone(),
        rules_version: "rules-1".to_owned(),
        budget_units: 100,
        recipe_id: "recipe.missing".to_owned(),
        recipe_version: recipe.version.clone(),
        node_id: node.node_id.clone(),
    };
    match service.handle(HostRequest::CreateRevisionPrerequisitePlan(
        missing_recipe_plan,
    )) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::NotFound),
        other => panic!("unknown pinned recipe plan must be NotFound: {other:?}"),
    }
    let missing_node_plan = autov_contracts::prerequisite::RevisionPrerequisitePlanRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        revision_id: upgraded.revision_id.clone(),
        rules_version: "rules-1".to_owned(),
        budget_units: 100,
        recipe_id: recipe.recipe_id.clone(),
        recipe_version: recipe.version.clone(),
        node_id: autov_contracts::ids::NodeId::new("missing-prerequisite-node")?,
    };
    match service.handle(HostRequest::CreateRevisionPrerequisitePlan(
        missing_node_plan,
    )) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::NotFound),
        other => panic!("unknown prerequisite node plan must be NotFound: {other:?}"),
    }
    let mut tampered_revision = match service.handle(HostRequest::RevisionGet {
        revision_id: upgraded.revision_id.clone(),
    }) {
        HostResponse::Revision(Some(revision)) => revision,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("read pinned revision failed: {other:?}"),
    };
    tampered_revision.revision_id = RevisionId::new("rev-tampered-recipe-pin")?;
    tampered_revision.revision_number = tampered_revision.revision_number.saturating_add(100);
    tampered_revision.parent_revision_id = Some(upgraded.revision_id.clone());
    tampered_revision.idempotency_key = Some("tampered-recipe-pin".to_owned());
    let tampered_pin = tampered_revision
        .pack_document_pins
        .iter_mut()
        .find(|pin| pin.kind == autov_contracts::pack_document::PackDocumentKind::Recipe)
        .ok_or("tampered revision must retain its Recipe pin")?;
    tampered_pin.content_hash = ContentHash::from_bytes(b"tampered-recipe-hash");
    let tampered_revision_id = tampered_revision.revision_id.clone();
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        uow.transaction(&mut |repositories| {
            repositories.revisions().insert_revision(&tampered_revision)
        })?;
    }
    match service.handle(HostRequest::CompileRevisionPrerequisites(
        autov_contracts::prerequisite::RevisionPrerequisiteRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id,
            revision_id: tampered_revision_id,
            rules_version: "rules-1".to_owned(),
            budget_units: 100,
        },
    )) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::ValidationFailed),
        other => panic!("tampered Recipe pin must be rejected: {other:?}"),
    }
    Ok(())
}

#[test]
fn revision_prerequisite_plan_rejects_unavailable_provider_and_unsupported_nodes(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("revision-prerequisite-reject")?;
    let service = service(&workspace);
    let (project_id, initial_revision) = create_project(&service)?;
    let source_hash = ContentHash::from_bytes(b"reject-source");
    let probe = autov_contracts::prerequisite::RecipePrerequisiteDeclaration {
        declaration_id: "probe".to_owned(),
        branch_ids: vec!["note".to_owned()],
        capability: autov_contracts::capability::CapabilityId::MediaProbe,
        parameters: autov_contracts::plan::NodeParameters::MediaProbe {
            request: autov_contracts::capability::MediaProbeRequest {
                source: autov_contracts::capability::FileSource {
                    path: "reject-source.mp4".to_owned(),
                    content_hash: source_hash.clone(),
                    byte_len: 1024,
                },
            },
        },
        provider: autov_contracts::capability::ProviderBuild {
            provider_id: "uninstalled-provider".to_owned(),
            version: "1".to_owned(),
            build_hash: ContentHash::from_bytes(b"uninstalled-provider-build"),
        },
        output_contract: autov_contracts::plan::OutputContract {
            media_type: "application/json".to_owned(),
            artifact_kind: autov_contracts::content::ArtifactKind::MediaProbe,
            width: None,
            height: None,
            fps: None,
            frame_count: None,
        },
        input_hashes: BTreeMap::from([("source".to_owned(), source_hash)]),
        effects: BTreeSet::from([autov_contracts::plan::EffectKind::LocalCompute]),
    };
    let (probe_recipe, revision_with_probe) = register_pinned_prerequisite_recipe(
        &service,
        &workspace,
        &project_id,
        &initial_revision,
        "recipe.prerequisite.uninstalled",
        probe,
        "pin-uninstalled-prerequisite",
        2_000,
    )?;
    let compiled = match service.handle(HostRequest::CompileRevisionPrerequisites(
        autov_contracts::prerequisite::RevisionPrerequisiteRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: project_id.clone(),
            revision_id: revision_with_probe.clone(),
            rules_version: "rules-1".to_owned(),
            budget_units: 100,
        },
    )) {
        HostResponse::RevisionPrerequisites(result) => result,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("compile uninstalled-provider prerequisites failed: {other:?}"),
    };
    let probe_compiled = compiled
        .recipes
        .iter()
        .find(|recipe| recipe.recipe_id == probe_recipe.recipe_id)
        .ok_or("uninstalled-provider recipe must compile its declarations")?;
    let probe_node = probe_compiled
        .nodes
        .first()
        .ok_or("uninstalled-provider node missing")?;
    assert!(probe_node.pure_compute);
    let probe_plan_request = autov_contracts::prerequisite::RevisionPrerequisitePlanRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        revision_id: revision_with_probe.clone(),
        rules_version: "rules-1".to_owned(),
        budget_units: 100,
        recipe_id: probe_recipe.recipe_id.clone(),
        recipe_version: probe_recipe.version.clone(),
        node_id: probe_node.node_id.clone(),
    };
    match service.handle(HostRequest::CreateRevisionPrerequisitePlan(
        probe_plan_request,
    )) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::UnsupportedCapability),
        other => panic!("uninstalled provider must not create a preparation plan: {other:?}"),
    }
    let compose = autov_contracts::prerequisite::RecipePrerequisiteDeclaration {
        declaration_id: "compose".to_owned(),
        branch_ids: vec!["note".to_owned()],
        capability: autov_contracts::capability::CapabilityId::MediaCompose,
        parameters: autov_contracts::plan::NodeParameters::MediaCompose {
            spec: autov_contracts::capability::MediaEncodeSpec {
                first_frame: 0,
                frame_count: 1,
                fps: Fps::new(30, 1)?,
                width: 320,
                height: 180,
                video_codec: "libopenh264".to_owned(),
                output_media_type: "video/mp4".to_owned(),
                mux_timing: None,
                video_encoder_selection: None,
                audio_input: None,
                video_clips: Vec::new(),
            },
        },
        provider: autov_core::plan_support::default_provider_builds()
            .get(autov_core::plan_support::FFMPEG_PROVIDER_ID)
            .cloned()
            .ok_or("ffmpeg provider build must exist")?,
        output_contract: autov_contracts::plan::OutputContract {
            media_type: "video/mp4".to_owned(),
            artifact_kind: autov_contracts::content::ArtifactKind::RenderedVideo,
            width: Some(320),
            height: Some(180),
            fps: Some(Fps::new(30, 1)?),
            frame_count: Some(1),
        },
        input_hashes: BTreeMap::new(),
        effects: BTreeSet::from([autov_contracts::plan::EffectKind::LocalCompute]),
    };
    let (compose_recipe, revision_with_compose) = register_pinned_prerequisite_recipe(
        &service,
        &workspace,
        &project_id,
        &revision_with_probe,
        "recipe.prerequisite.compose",
        compose,
        "pin-compose-prerequisite",
        3_000,
    )?;
    let compiled = match service.handle(HostRequest::CompileRevisionPrerequisites(
        autov_contracts::prerequisite::RevisionPrerequisiteRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: project_id.clone(),
            revision_id: revision_with_compose.clone(),
            rules_version: "rules-1".to_owned(),
            budget_units: 100,
        },
    )) {
        HostResponse::RevisionPrerequisites(result) => result,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("compile non-MediaProbe prerequisites failed: {other:?}"),
    };
    let compose_compiled = compiled
        .recipes
        .iter()
        .find(|recipe| recipe.recipe_id == compose_recipe.recipe_id)
        .ok_or("non-MediaProbe recipe must compile its declarations")?;
    let compose_node = compose_compiled
        .nodes
        .first()
        .ok_or("non-MediaProbe node missing")?;
    assert!(!compose_node.pure_compute);
    let compose_plan_request = autov_contracts::prerequisite::RevisionPrerequisitePlanRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id,
        revision_id: revision_with_compose,
        rules_version: "rules-1".to_owned(),
        budget_units: 100,
        recipe_id: compose_recipe.recipe_id.clone(),
        recipe_version: compose_recipe.version.clone(),
        node_id: compose_node.node_id.clone(),
    };
    match service.handle(HostRequest::CreateRevisionPrerequisitePlan(
        compose_plan_request,
    )) {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::UnsupportedCapability),
        other => panic!("non-MediaProbe node must not create a preparation plan: {other:?}"),
    }
    Ok(())
}

fn register_pinned_prerequisite_recipe(
    service: &HostService,
    workspace: &TestDir,
    project_id: &ProjectId,
    base_revision: &RevisionId,
    recipe_id: &str,
    declaration: autov_contracts::prerequisite::RecipePrerequisiteDeclaration,
    pin_key: &str,
    now_ms: i64,
) -> Result<(autov_contracts::recipe::RecipeManifest, RevisionId), Box<dyn std::error::Error>> {
    let recipe = autov_contracts::recipe::RecipeManifest {
        schema_version: autov_contracts::recipe::RECIPE_SCHEMA_VERSION,
        recipe_id: recipe_id.to_owned(),
        version: "1.0.0".to_owned(),
        title: "Prerequisite rejection recipe".to_owned(),
        summary: "Recipe used to test prerequisite plan rejection".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: vec!["script".to_owned()],
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: Vec::new(),
        scenes: Vec::new(),
        optional_branches: vec![autov_contracts::recipe::RecipeOptionalBranch {
            branch_id: "note".to_owned(),
            description: "Reviewed note branch".to_owned(),
            kind: autov_contracts::recipe::RecipeBranchKind::Note,
        }],
        prerequisites: vec![declaration],
    };
    let recipe_path = workspace.path.join(format!("{recipe_id}.json"));
    std::fs::write(&recipe_path, serde_json::to_vec(&recipe)?)?;
    match service.handle_for_client(
        HostRequest::RegisterPackDocument(autov_contracts::api::RegisterPackDocumentRequest {
            kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
            source_path: recipe_path.to_string_lossy().into_owned(),
            review_ref: format!("review:{recipe_id}@1"),
        }),
        Some(std::path::Path::new(&std::env::current_exe()?)),
    ) {
        HostResponse::PackDocument(Some(_)) => {}
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("register prerequisite rejection recipe failed: {other:?}"),
    }
    let upgraded = {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        autov_core::pack_documents::upgrade_pack_document(
            &mut uow,
            &autov_contracts::pack_document::UpgradePackRequest {
                project_id: project_id.clone(),
                base_revision_id: base_revision.clone(),
                idempotency_key: pin_key.to_owned(),
                kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
                pack_id: PackId::new(recipe_id)?,
                to_version: recipe.version.clone(),
                actor: "test".to_owned(),
            },
            now_ms,
        )?
    };
    Ok((recipe, upgraded.revision_id))
}

#[test]
fn host_scenario_kit_registration_requires_ready_references_and_example_assets(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("scenario-kit-ready-host")?;
    let service = service(&workspace);
    let pack_path = write_manifest(&workspace, "scenario-kit-pack.json", &manifest());
    register_pack(
        &service,
        &pack_path,
        "review:scenario-kit-pack@1",
        &std::env::current_exe()?,
    )?;
    let rule_id = autov_contracts::ids::KnowledgeEntryId::new("scenario-kit-review-rule")?;
    let asset_id = AssetId::new("scenario-kit-example-asset")?;
    let asset_hash = ContentHash::from_bytes(b"scenario-kit-example");
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        let skill = HostSkillInstallRecord::install(
            "scenario-kit-playbook".to_owned(),
            "1.0.0".to_owned(),
            ContentHash::from_bytes(b"scenario-kit-playbook"),
            CapabilityPackSupplyChain {
                license_identifier: "Apache-2.0".to_owned(),
                license_notice: None,
                sbom_hash: ContentHash::from_bytes(b"scenario-kit-sbom"),
            },
            1_000,
        )?;
        let rule = autov_contracts::content::KnowledgeEntry {
            knowledge_id: rule_id.clone(),
            kind: autov_contracts::content::KnowledgeKind::ToolPlaybook,
            scope: autov_contracts::content::KnowledgeScope::Workspace,
            project_id: None,
            source_ref: "scenario-kit-host://review-rule".to_owned(),
            source_hash: ContentHash::from_bytes(b"scenario-kit-review-rule"),
            locator: "section-1".to_owned(),
            version: 1,
            status: autov_contracts::content::KnowledgeStatus::Reviewed,
            trust_tier: autov_contracts::content::KnowledgeTrustTier::T2,
            applicability: autov_contracts::content::KnowledgeApplicability::default(),
            rights_ref: "internal-reviewed".to_owned(),
            review_ref: Some("review:scenario-kit-rule@1".to_owned()),
            title: "Scenario kit host review rule".to_owned(),
            body: "Check scenario kit references and example rights.".to_owned(),
            tags: Vec::new(),
            keywords: Vec::new(),
            created_at_ms: 1_000,
            updated_at_ms: 1_000,
        };
        let asset = Asset {
            asset_id: asset_id.clone(),
            content_hash: asset_hash.clone(),
            media_type: "image/png".to_owned(),
            byte_len: 16,
            original_name: Some("scenario-kit-example.png".to_owned()),
            rights: RightsRecord {
                status: autov_contracts::content::RightsStatus::Declared,
                use_right: autov_contracts::content::RightsStatus::Declared,
                ..RightsRecord::default()
            },
            created_at_ms: 1_000,
            kind: AssetKind::SourceAsset,
        };
        uow.transaction(&mut |repositories| {
            repositories.content().insert_host_skill(&skill)?;
            repositories.content().insert_knowledge_entry(&rule)?;
            repositories.content().insert_asset(&asset)
        })?;
    }
    let kit = autov_contracts::scenario_kit::ScenarioKitManifest {
        schema_version: autov_contracts::scenario_kit::SCENARIO_KIT_SCHEMA_VERSION,
        pack_id: PackId::new("scenario-kit-host")?,
        version: "1.0.0".to_owned(),
        license: ComponentPackLicense {
            identifier: "Apache-2.0".to_owned(),
            notice: None,
        },
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        templates: Vec::new(),
        components: vec![autov_contracts::scenario_kit::ComponentPackPin {
            pack_id: PackId::new("pack-card")?,
            version: "1.0.0".to_owned(),
            component_id: "card".to_owned(),
        }],
        knowledge_refs: Vec::new(),
        skills: vec![autov_contracts::scenario_kit::SkillPackRef {
            skill_id: "scenario-kit-playbook".to_owned(),
            version: "1.0.0".to_owned(),
        }],
        recipes: vec![autov_contracts::scenario_kit::RecipePackRef {
            recipe_id: "scenario-kit.recipe".to_owned(),
            version: "1.0.0".to_owned(),
        }],
        review_rule_refs: vec![rule_id],
        examples: vec![AssetRef {
            asset_id: asset_id.clone(),
            content_hash: asset_hash,
        }],
    };
    let kit_path = workspace.path.join("scenario-kit-host.json");
    std::fs::write(&kit_path, serde_json::to_vec(&kit)?)?;
    let current = std::env::current_exe()?;
    let register_kit = || {
        service.handle_for_client(
            HostRequest::RegisterPackDocument(autov_contracts::api::RegisterPackDocumentRequest {
                kind: autov_contracts::pack_document::PackDocumentKind::ScenarioKit,
                source_path: kit_path.to_string_lossy().into_owned(),
                review_ref: "review:scenario-kit-host@1".to_owned(),
            }),
            Some(current.as_path()),
        )
    };
    match register_kit() {
        HostResponse::Error(error) => {
            assert_eq!(error.code, ErrorCode::NotFound);
            assert!(
                error.message.contains("scenario-kit.recipe@1.0.0"),
                "unexpected host scenario kit error: {}",
                error.message
            );
        }
        other => panic!("missing recipe must reject ready scenario kit: {other:?}"),
    }
    let recipe = autov_contracts::recipe::RecipeManifest {
        schema_version: autov_contracts::recipe::RECIPE_SCHEMA_VERSION,
        recipe_id: "scenario-kit.recipe".to_owned(),
        version: "1.0.0".to_owned(),
        title: "Scenario kit host recipe".to_owned(),
        summary: "Reviewed recipe for Host ScenarioKit registration.".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: Vec::new(),
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: Vec::new(),
        scenes: Vec::new(),
        optional_branches: Vec::new(),
        prerequisites: Vec::new(),
    };
    let recipe_path = workspace.path.join("scenario-kit-recipe.json");
    std::fs::write(&recipe_path, serde_json::to_vec(&recipe)?)?;
    match service.handle_for_client(
        HostRequest::RegisterPackDocument(autov_contracts::api::RegisterPackDocumentRequest {
            kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
            source_path: recipe_path.to_string_lossy().into_owned(),
            review_ref: "review:scenario-kit-recipe@1".to_owned(),
        }),
        Some(current.as_path()),
    ) {
        HostResponse::PackDocument(Some(document)) => {
            assert_eq!(
                document.kind,
                autov_contracts::pack_document::PackDocumentKind::Recipe
            );
        }
        other => panic!("register scenario kit recipe failed: {other:?}"),
    }
    match register_kit() {
        HostResponse::PackDocument(Some(document)) => {
            assert_eq!(
                document.kind,
                autov_contracts::pack_document::PackDocumentKind::ScenarioKit
            );
            assert_eq!(document.pack_id, kit.pack_id);
            assert_eq!(document.version, kit.version);
        }
        other => panic!("ready scenario kit registration failed: {other:?}"),
    }
    Ok(())
}

#[test]
fn golden_b_long_form_candidates_adopt_cut_and_media_op_acceptance(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("golden-b-long-form")?;
    let service = service(&workspace);
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("examples")
        .join("golden-b");
    let video = std::fs::read(fixture.join("lesson-long.mp4"))?;
    let srt = std::fs::read_to_string(fixture.join("lesson-long.zh.srt"))?;
    assert!(video.len() > 1_000_000);
    assert_eq!(&video[4..8], b"ftyp", "long fixture must be a real MP4");
    let source_hash = ContentHash::from_bytes(&video);
    let source = AnalysisSourceRef {
        asset_id: AssetId::new("asset-golden-b-long")?,
        content_hash: source_hash.clone(),
    };
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        uow.transaction(&mut |repositories| {
            repositories.content().insert_asset(&Asset {
                asset_id: source.asset_id.clone(),
                content_hash: source_hash.clone(),
                media_type: "video/mp4".to_owned(),
                byte_len: video.len() as u64,
                original_name: Some("lesson-long.mp4".to_owned()),
                rights: RightsRecord::default(),
                created_at_ms: 1_000,
                kind: AssetKind::SourceAsset,
            })
        })?;
    }
    let analysis_version = "golden-b-long-1";
    match service.handle(HostRequest::RegisterAuthorSubtitle(
        RegisterAuthorSubtitleRequest {
            analysis_version: analysis_version.to_owned(),
            source: source.clone(),
            language: "zh".to_owned(),
            format: SubtitleFormat::Srt,
            content: srt,
        },
    )) {
        HostResponse::AnalysisArtifact(Some(record)) => {
            let AnalysisArtifact::Transcript(transcript) = &record.artifact else {
                panic!("expected long transcript artifact");
            };
            assert_eq!(transcript.cues.len(), 24);
            assert_eq!(
                transcript.cues[0].text,
                "第1段：课程要点1，先看现象再拆解结构。"
            );
            assert_eq!(
                transcript.cues[23].text,
                "第24段：课程要点24，先看现象再拆解结构。"
            );
        }
        other => panic!("register long author subtitle failed: {other:?}"),
    }
    let outcome = match service.handle(HostRequest::GenerateClipCandidates(
        GenerateClipCandidatesRequest {
            analysis_version: analysis_version.to_owned(),
            seeds: vec![
                CandidateSeed {
                    kind: CandidateSeedKind::TimeWindow,
                    range: AnalysisTimeRange {
                        start_ms: 5_000,
                        end_ms: 15_000,
                    },
                    label: Some("opening".to_owned()),
                },
                CandidateSeed {
                    kind: CandidateSeedKind::TimeWindow,
                    range: AnalysisTimeRange {
                        start_ms: 55_000,
                        end_ms: 65_000,
                    },
                    label: Some("middle".to_owned()),
                },
                CandidateSeed {
                    kind: CandidateSeedKind::TimeWindow,
                    range: AnalysisTimeRange {
                        start_ms: 105_000,
                        end_ms: 115_000,
                    },
                    label: Some("ending".to_owned()),
                },
            ],
            candidate_prefix: "golden-b-long".to_owned(),
        },
    )) {
        HostResponse::ClipCandidateGeneration(outcome) => outcome,
        other => panic!("generate long candidates failed: {other:?}"),
    };
    let AnalysisArtifact::ClipCandidateSet(set) = &outcome.record.artifact else {
        panic!("expected long clip candidate set");
    };
    assert!(
        set.candidates.len() >= 3,
        "three long-video windows must yield at least three candidates"
    );
    assert!(set
        .candidates
        .iter()
        .all(|candidate| candidate.review_state == CandidateReviewState::Pending));
    let candidate_id = set.candidates[0].candidate_id.clone();

    let (project_id, initial_revision) = create_project(&service)?;
    let track_id = TrackId::new("golden-b-long-clip-track")?;
    let added = apply_commands(
        &service,
        &project_id,
        &initial_revision,
        "golden-b-long-add-track",
        vec![CompositionCommand::AddTrack {
            track: Track {
                id: track_id.clone(),
                kind: TrackKind::Overlay,
                z_order: 0,
                muted: false,
                locked: false,
                items: Vec::new(),
            },
        }],
    )?;
    let adopted = match service.handle(HostRequest::AdoptClipCandidate(AdoptClipCandidateRequest {
        project_id: project_id.clone(),
        base_revision_id: added.revision_id.clone(),
        idempotency_key: "golden-b-long-adopt-1".to_owned(),
        analysis_version: analysis_version.to_owned(),
        candidate_id,
        track_id,
        item_id: TrackItemId::new("golden-b-long-clip-1")?,
        timeline_start_ms: 0,
        actor: "golden-b-long-e2e".to_owned(),
    })) {
        HostResponse::CommandsApplied(result) => result,
        other => panic!("adopt long golden B candidate failed: {other:?}"),
    };
    let adopted_source_range = match service.handle(HostRequest::RevisionGet {
        revision_id: adopted.revision_id.clone(),
    }) {
        HostResponse::Revision(Some(revision)) => revision
            .composition
            .tracks
            .iter()
            .flat_map(|track| track.items.iter())
            .find(|item| item.id.as_str() == "golden-b-long-clip-1")
            .and_then(|item| item.source_range.clone())
            .ok_or("long adopted source clip must have a source range")?,
        other => panic!("get long adopted revision failed: {other:?}"),
    };
    match service.handle(HostRequest::BuildReframePlans(BuildReframePlansRequest {
        source: source.clone(),
        analysis_version: analysis_version.to_owned(),
        source_width: 640,
        source_height: 360,
        key_content_regions: vec![KeyContentRegion {
            kind: VisualContentKind::Person,
            rect: AnalysisNormalizedRect {
                x: 0.35,
                y: 0.1,
                width: 0.3,
                height: 0.8,
            },
            label: "presenter".to_owned(),
        }],
    })) {
        HostResponse::ReframePlans(set) => {
            set.validate()?;
            assert_eq!(set.plans.len(), 2);
        }
        other => panic!("build long reframe plans failed: {other:?}"),
    }
    let profile = DeliveryProfile {
        profile_id: "golden-b-long-profile".to_owned(),
        version: "1.0.0".to_owned(),
        width: 1_280,
        height: 720,
        fps_num: 30,
        fps_den: 1,
        container: "mp4".to_owned(),
        video_codec: "h264".to_owned(),
        audio_codec: Some("aac".to_owned()),
        subtitle_policy: SubtitlePolicy::Required,
        subtitle_format: Some("srt".to_owned()),
        cover_required: true,
        cover_width: Some(320),
        cover_height: Some(180),
    };
    match service.handle(HostRequest::SaveDeliveryProfile(profile.clone())) {
        HostResponse::DeliveryProfile(Some(saved)) => assert_eq!(saved, profile),
        other => panic!("save long delivery profile failed: {other:?}"),
    }
    let delivery = match service.handle(HostRequest::CreateDeliveryRevision(
        CreateDeliveryRevisionRequest {
            delivery_revision_id: "golden-b-long-delivery-landscape".to_owned(),
            project_id: project_id.clone(),
            revision_id: adopted.revision_id.clone(),
            profile_id: profile.profile_id.clone(),
            profile_version: profile.version.clone(),
            variant: DeliveryVariantOverride {
                variant_id: "landscape".to_owned(),
                aspect: ReframeAspect::Landscape16x9,
                width: None,
                height: None,
                subtitle_policy: None,
                cover_required: None,
            },
        },
    )) {
        HostResponse::DeliveryRevision(Some(revision)) => revision,
        other => panic!("create long delivery revision failed: {other:?}"),
    };
    assert_eq!(delivery.revision_id, adopted.revision_id);
    assert_eq!(delivery.status, DeliveryRevisionStatus::Pending);

    if std::env::var_os("AUTOV_FFMPEG").is_none() || std::env::var_os("AUTOV_FFPROBE").is_none() {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE are not set");
        return Ok(());
    }
    std::env::set_var("AUTOV_WORKER", env!("CARGO_BIN_EXE_autov-worker"));
    let heartbeats = Arc::new(WorkerHeartbeatRegistry::new());
    let worker =
        Arc::new(WorkerProcessClient::from_env()?.with_heartbeat_registry(Arc::clone(&heartbeats)));
    let real_providers = Arc::new(worker_providers(worker));
    let probe_providers = Arc::clone(&real_providers);
    let real_service = HostService::new_with_worker_heartbeats(
        workspace.path.clone(),
        WorkspaceId::default_workspace()?,
        1,
        real_providers,
        heartbeats,
    );
    real_service.recover_on_start()?;
    let long_path = fixture.join("lesson-long.mp4");
    let probed_source = probe_providers.media_probe.probe(
        &MediaProbeRequest {
            source: FileSource {
                path: long_path.to_string_lossy().into_owned(),
                content_hash: source_hash.clone(),
                byte_len: video.len() as u64,
            },
        },
        &CancelToken::new(),
    )?;
    assert!(probed_source.has_video && probed_source.has_audio);
    assert_eq!(probed_source.width, Some(640));
    assert_eq!(probed_source.height, Some(360));
    assert!(
        probed_source.duration_ms >= 120_000,
        "long fixture must probe as at least 120s"
    );
    let cut_request = autov_contracts::media_cut::MediaCutRequest {
        source: FileSource {
            path: long_path.to_string_lossy().into_owned(),
            content_hash: source_hash.clone(),
            byte_len: video.len() as u64,
        },
        output_path: workspace
            .path
            .join("golden-b-long-cut.mp4")
            .to_string_lossy()
            .into_owned(),
        interval: adopted_source_range,
        fps: Fps::new(30, 1)?,
        video_codec: "libopenh264".to_owned(),
        mode: autov_contracts::media_cut::MediaCutMode::ReencodeExact,
        preserve_audio: true,
    };
    let plan = match real_service.handle(HostRequest::CreateMediaOpPlan(CreateMediaOpPlanRequest {
        request: autov_contracts::media_ops::MediaOpRequest::Cut {
            request: cut_request,
        },
    })) {
        HostResponse::Plan(plan) => plan,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("create long golden B cut plan failed: {other:?}"),
    };
    let started = match real_service.handle(HostRequest::StartJob(StartJobRequest {
        plan_id: plan.plan_id,
        actor: "golden-b-long".to_owned(),
        idempotency_key: "golden-b-long-real-cut".to_owned(),
        grant_ids: Vec::new(),
    })) {
        HostResponse::JobStarted(started) => started,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("start long golden B cut job failed: {other:?}"),
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    let job = loop {
        match real_service.handle(HostRequest::GetJob {
            job_id: started.job.job_id.clone(),
        }) {
            HostResponse::Job(Some(job)) if job.state.is_terminal() => break job,
            HostResponse::Job(Some(_)) => {}
            HostResponse::Error(error) => return Err(Box::new(error)),
            other => panic!("get long golden B cut job failed: {other:?}"),
        }
        if std::time::Instant::now() >= deadline {
            return Err("timed out waiting for long golden B cut job".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    };
    if job.state != autov_contracts::job::JobState::Succeeded {
        return Err(format!(
            "long golden B cut failed: state={:?} reason={:?}",
            job.state, job.terminal_reason
        )
        .into());
    }
    let result = match real_service.handle(HostRequest::GetJobResult {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::JobResult(result) => result,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("get long golden B cut result failed: {other:?}"),
    };
    let clip = result
        .artifacts
        .iter()
        .find(|artifact| {
            artifact.artifact.kind == autov_contracts::content::ArtifactKind::RenderedVideo
        })
        .ok_or("long golden B cut must produce a rendered video artifact")?;
    if clip.artifact.byte_len <= 1_000 || !Path::new(&clip.path).is_file() {
        return Err("long golden B cut produced no real MP4 file".into());
    }
    let acceptance = match real_service.handle(HostRequest::CreateAcceptanceReport(
        CreateAcceptanceReportRequest {
            job_id: job.job_id.clone(),
        },
    )) {
        HostResponse::AcceptanceReport(Some(report)) => report,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("long MediaOp acceptance failed: {other:?}"),
    };
    assert_eq!(acceptance.technical_status, TechnicalStatus::Passed);
    assert_eq!(acceptance.policy_status, PolicyStatus::NotRequired);
    assert_eq!(acceptance.review_status, ReviewStatus::Pending);
    assert_eq!(acceptance.project_id, None);
    assert_eq!(acceptance.revision_id, None);
    assert_eq!(acceptance.goal, None);
    assert_eq!(acceptance.required_outputs.len(), 1);
    assert!(acceptance.required_outputs[0].satisfied);
    Ok(())
}

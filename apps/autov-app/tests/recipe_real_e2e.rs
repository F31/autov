use autov_app::agent_runtime::{run_agent_loop, AgentRuntimeConfig};
use autov_app::files::font_resource;
use autov_app::service::HostService;
use autov_app::worker_heartbeat::WorkerHeartbeatRegistry;
use autov_app::worker_proxy::{worker_providers, WorkerProcessClient};
use autov_contracts::agent_run::{AgentRunLimits, AgentRunMode, AgentRunRecord, AgentRunStatus};
use autov_contracts::api::{
    CreateProductionPlanRequest, HostRequest, HostResponse, PreviewFrameRequest, StartJobRequest,
};
use autov_contracts::component::ComponentSlotValue;
use autov_contracts::component_pack::{
    ComponentDefinition, ComponentPackLicense, ComponentPackManifest, ComponentSlotDefinition,
    ComponentSlotKind, COMPONENT_PACK_SCHEMA_VERSION,
};
use autov_contracts::component_template::{
    ComponentLayerContent, ComponentLayerTemplate, ComponentRectTemplate, ComponentTemplate,
    ComponentTextTemplate, TemplateNumber, TemplateText,
};
use autov_contracts::composition::Color;
use autov_contracts::content::ContentHash;
use autov_contracts::editability::{
    ComponentEditOperation, ComponentEditability, EditabilityLevel,
};
use autov_contracts::ids::{JobId, PackId, ProjectId, RevisionId, WorkspaceId};
use autov_contracts::job::{Job, JobState};
use autov_contracts::project::CompositionCommand;
use autov_contracts::proposal::{AdoptProposalRequest, PreviewChangeRequest};
use autov_contracts::recipe::{
    RecipeComponentPin, RecipeManifest, RecipeOptionalBranch, RecipePlanRequest, RecipeScene,
    RecipeSlotAssignment, RECIPE_SCHEMA_VERSION,
};
use autov_contracts::time::{Fps, RationalTime};
use autov_core::proposal::get_proposal;
use autov_infra::SqliteUnitOfWork;
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("autov-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(path.join(".autov"))?;
        Ok(Self { path })
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn real_pack_manifest() -> Result<ComponentPackManifest, Box<dyn std::error::Error>> {
    Ok(ComponentPackManifest {
        schema_version: COMPONENT_PACK_SCHEMA_VERSION,
        pack_id: PackId::new("pack-real-recipe")?,
        version: "1.0.0".to_owned(),
        license: ComponentPackLicense {
            identifier: "Apache-2.0".to_owned(),
            notice: Some("Recipe end-to-end test pack".to_owned()),
        },
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![ComponentDefinition {
            component_id: "title-card".to_owned(),
            stable_subobjects: vec!["background".to_owned(), "title".to_owned()],
            semantics: Vec::new(),
            slots: vec![ComponentSlotDefinition {
                name: "title".to_owned(),
                kind: ComponentSlotKind::Text,
                required: true,
                max_text_bytes: Some(200),
                minimum: None,
                maximum: None,
                unit: None,
                default: None,
            }],
            template: ComponentTemplate {
                layers: vec![
                    ComponentLayerTemplate {
                        subobject_id: "background".to_owned(),
                        parent: None,
                        transform: Default::default(),
                        opacity: TemplateNumber::Literal { value: 1.0 },
                        content: ComponentLayerContent::Rect(ComponentRectTemplate {
                            width: TemplateNumber::Literal { value: 640.0 },
                            height: TemplateNumber::Literal { value: 360.0 },
                            color: Color::opaque(12, 20, 32),
                            corner_radius: 0.0,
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
                            font_size: TemplateNumber::Literal { value: 36.0 },
                            color: Color::opaque(255, 255, 255),
                            max_width: Some(560.0),
                            line_height: None,
                        }),
                    },
                ],
                animations: Vec::new(),
                dataset: None,
            },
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
            illustration: None,
            styles: Vec::new(),
            animation_intents: Vec::new(),
            required_features: BTreeSet::from(["2d".to_owned()]),
        }],
    })
}

fn trusted_client() -> Result<PathBuf, Box<dyn std::error::Error>> {
    Ok(std::env::current_exe()?)
}

fn register_pack(
    service: &HostService,
    workspace: &TestDir,
    manifest: &ComponentPackManifest,
) -> Result<(), Box<dyn std::error::Error>> {
    let path = workspace.path.join("real-pack.json");
    std::fs::write(&path, serde_json::to_vec(manifest)?)?;
    let client = trusted_client()?;
    match service.handle_for_client(
        HostRequest::RegisterComponentPack(autov_contracts::api::RegisterComponentPackRequest {
            source_path: path.to_string_lossy().into_owned(),
            review_ref: "review:pack-real-recipe@1".to_owned(),
        }),
        Some(client.as_path()),
    ) {
        HostResponse::ComponentPack(Some(_)) => Ok(()),
        HostResponse::Error(error) => Err(Box::new(error)),
        other => Err(format!("unexpected component pack response: {other:?}").into()),
    }
}

fn register_recipe(
    service: &HostService,
    workspace: &TestDir,
    name: &str,
    manifest: &RecipeManifest,
) -> Result<(), Box<dyn std::error::Error>> {
    let path = workspace.path.join(name);
    std::fs::write(&path, serde_json::to_vec(manifest)?)?;
    let client = trusted_client()?;
    match service.handle_for_client(
        HostRequest::RegisterPackDocument(autov_contracts::api::RegisterPackDocumentRequest {
            kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
            source_path: path.to_string_lossy().into_owned(),
            review_ref: format!("review:{name}@1"),
        }),
        Some(client.as_path()),
    ) {
        HostResponse::PackDocument(Some(_)) => Ok(()),
        HostResponse::Error(error) => Err(Box::new(error)),
        other => Err(format!("unexpected recipe registration response: {other:?}").into()),
    }
}

fn create_project(
    service: &HostService,
    project_id: &ProjectId,
    title: &str,
) -> Result<RevisionId, Box<dyn std::error::Error>> {
    match service.handle(HostRequest::ProjectCreate(Box::new(
        autov_contracts::project::CreateProjectRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: Some(project_id.clone()),
            name: title.to_owned(),
            goal: autov_contracts::project::VideoGoalSpec::new(title),
            initial_composition: None,
            actor: "e2e".to_owned(),
        },
    ))) {
        HostResponse::ProjectCreated(project) => Ok(project.initial_revision.revision_id),
        HostResponse::Error(error) => Err(Box::new(error)),
        other => Err(format!("unexpected project creation response: {other:?}").into()),
    }
}

fn wait_for_job(service: &HostService, job_id: &JobId) -> Result<Job, Box<dyn std::error::Error>> {
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        match service.handle(HostRequest::GetJob {
            job_id: job_id.clone(),
        }) {
            HostResponse::Job(Some(job)) if job.state.is_terminal() => return Ok(job),
            HostResponse::Job(Some(_)) => {}
            HostResponse::Error(error) => return Err(Box::new(error)),
            other => return Err(format!("unexpected job response: {other:?}").into()),
        }
        if Instant::now() >= deadline {
            return Err("timed out waiting for real recipe render job".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn render_revision_artifact(
    service: &HostService,
    project_id: &ProjectId,
    revision_id: &RevisionId,
    font_path: &Path,
    key_prefix: &str,
) -> Result<(ContentHash, PathBuf, JobId), Box<dyn std::error::Error>> {
    let production_plan = match service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id: project_id.clone(),
            revision_id: Some(revision_id.clone()),
            fps: Fps::new(30, 1)?,
            fonts: vec![font_resource("Noto Sans SC", &font_path.to_string_lossy())?],
            video_codec: None,
        },
    )) {
        HostResponse::Plan(plan) => plan,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected production plan response: {other:?}").into()),
    };
    let started = match service.handle(HostRequest::StartProduction(StartJobRequest {
        plan_id: production_plan.plan_id,
        actor: "e2e".to_owned(),
        idempotency_key: format!("{key_prefix}-start"),
        grant_ids: Vec::new(),
    })) {
        HostResponse::JobStarted(started) => started,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected start response: {other:?}").into()),
    };
    let job = wait_for_job(service, &started.job.job_id)?;
    if job.state != JobState::Succeeded {
        return Err(format!(
            "recipe render job failed: state={:?} reason={:?}",
            job.state, job.terminal_reason
        )
        .into());
    }
    let result = match service.handle(HostRequest::GetJobResult {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::JobResult(result) => result,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected job result response: {other:?}").into()),
    };
    let video = result
        .artifacts
        .iter()
        .find(|artifact| artifact.artifact.media_type == "video/mp4")
        .ok_or("successful recipe render must produce an MP4 artifact")?;
    if video.artifact.byte_len <= 1_000 || !Path::new(&video.path).is_file() {
        return Err("recipe render produced no real MP4 file".into());
    }
    Ok((
        video.artifact.content_hash.clone(),
        PathBuf::from(&video.path),
        job.job_id.clone(),
    ))
}

fn render_revision(
    service: &HostService,
    project_id: &ProjectId,
    revision_id: &RevisionId,
    font_path: &Path,
    key_prefix: &str,
) -> Result<ContentHash, Box<dyn std::error::Error>> {
    render_revision_artifact(service, project_id, revision_id, font_path, key_prefix)
        .map(|(hash, _, _)| hash)
}

fn preview_agent_frame(
    service: &HostService,
    project_id: &ProjectId,
    revision_id: &RevisionId,
    font_path: &Path,
    actor: &str,
    key: &str,
    frame_index: u64,
) -> Result<(PathBuf, JobId), Box<dyn std::error::Error>> {
    let started = match service.handle(HostRequest::PreviewFrame(PreviewFrameRequest {
        project_id: project_id.clone(),
        revision_id: revision_id.clone(),
        frame_index,
        fps: Fps::new(30, 1)?,
        fonts: vec![font_resource("Noto Sans SC", &font_path.to_string_lossy())?],
        actor_id: actor.to_owned(),
        request_key: key.to_owned(),
    })) {
        HostResponse::PreviewFrameStarted(started) => started,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected preview frame response: {other:?}").into()),
    };
    let job = wait_for_job(service, &started.job.job_id)?;
    if job.state != JobState::Succeeded {
        return Err(format!(
            "preview frame job failed: state={:?} reason={:?}",
            job.state, job.terminal_reason
        )
        .into());
    }
    let result = match service.handle(HostRequest::GetJobResult {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::JobResult(result) => result,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected preview result response: {other:?}").into()),
    };
    let frame = result
        .artifacts
        .first()
        .ok_or("preview frame job produced no PNG artifact")?;
    let bytes = std::fs::read(&frame.path)?;
    if bytes.len() < 8 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("preview frame artifact must be a real PNG".into());
    }
    Ok((PathBuf::from(&frame.path), job.job_id.clone()))
}

fn render_recipe(
    service: &HostService,
    project_id: &ProjectId,
    base_revision_id: &RevisionId,
    tag: &str,
    input: &str,
    recipe_id: &str,
    pin: &RecipeComponentPin,
    title: &str,
    font_path: &Path,
    key_prefix: &str,
) -> Result<ContentHash, Box<dyn std::error::Error>> {
    let plan = match service.handle(HostRequest::PlanRecipe(RecipePlanRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        actor_id: "e2e".to_owned(),
        base_revision_id: base_revision_id.clone(),
        scenario_tags: vec![tag.to_owned()],
        available_inputs: vec![input.to_owned()],
        available_features: BTreeSet::from(["2d".to_owned()]),
        slot_assignments: vec![RecipeSlotAssignment {
            pack_id: pin.pack_id.clone(),
            version: pin.version.clone(),
            component_id: pin.component_id.clone(),
            slot_name: "title".to_owned(),
            value: autov_contracts::component::ComponentSlotValue::Text {
                text: title.to_owned(),
            },
        }],
        branch_selections: Vec::new(),
    })) {
        HostResponse::RecipePlan(plan) => plan,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected plan recipe response: {other:?}").into()),
    };
    let proposal = plan
        .proposal
        .as_ref()
        .ok_or("ready recipe must produce a proposal")?;
    if proposal.recipe_id != recipe_id {
        return Err(format!(
            "planner selected {} instead of {recipe_id}",
            proposal.recipe_id
        )
        .into());
    }
    let adopted = match service.handle(HostRequest::AdoptProposal(AdoptProposalRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        actor_id: "e2e".to_owned(),
        proposal_id: proposal.proposal.proposal_id.clone(),
        expected_base_revision_id: base_revision_id.clone(),
        expected_input_drafts: Vec::new(),
        idempotency_key: format!("{key_prefix}-adopt"),
    })) {
        HostResponse::ProposalAdopted(adopted) => adopted,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected adopt response: {other:?}").into()),
    };
    let revision = adopted
        .revision
        .ok_or("adopted recipe proposal must create a revision")?;
    render_revision(
        service,
        project_id,
        &revision.revision_id,
        font_path,
        key_prefix,
    )
}

#[test]
fn two_reviewed_recipes_render_real_mp4_through_worker_skia_and_ffmpeg(
) -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os("AUTOV_FFMPEG").is_none() || std::env::var_os("AUTOV_FFPROBE").is_none() {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE are not set");
        return Ok(());
    }
    let font_path = std::env::var_os("AUTOV_FONT_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Windows/Fonts/NotoSansSC-VF.ttf"));
    if !font_path.is_file() {
        eprintln!("not_run: Noto Sans SC font is not available");
        return Ok(());
    }
    std::env::set_var("AUTOV_WORKER", env!("CARGO_BIN_EXE_autov-worker"));
    let workspace = TestDir::new("real-recipe-e2e")?;
    let heartbeats = Arc::new(WorkerHeartbeatRegistry::new());
    let worker =
        Arc::new(WorkerProcessClient::from_env()?.with_heartbeat_registry(Arc::clone(&heartbeats)));
    let providers = Arc::new(worker_providers(worker));
    let service = HostService::new_with_worker_heartbeats(
        workspace.path.clone(),
        WorkspaceId::default_workspace()?,
        1,
        providers,
        heartbeats,
    )
    .with_trusted_approver(Some(trusted_client()?));
    service.recover_on_start()?;
    let pack = real_pack_manifest()?;
    register_pack(&service, &workspace, &pack)?;
    let pin = RecipeComponentPin {
        pack_id: pack.pack_id.clone(),
        version: pack.version.clone(),
        component_id: "title-card".to_owned(),
    };
    let recipe = |recipe_id: &str, tag: &str, input: &str, title: &str| RecipeManifest {
        schema_version: RECIPE_SCHEMA_VERSION,
        recipe_id: recipe_id.to_owned(),
        version: "1.0.0".to_owned(),
        title: title.to_owned(),
        summary: format!("Reviewed fixed-topology recipe for {tag}"),
        scenario_tags: vec![tag.to_owned()],
        required_inputs: vec![input.to_owned()],
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![pin.clone()],
        scenes: vec![RecipeScene {
            scene_key: "intro".to_owned(),
            duration: RationalTime::from_seconds(1),
            components: vec![pin.clone()],
        }],
        optional_branches: Vec::<RecipeOptionalBranch>::new(),
        prerequisites: Vec::new(),
    };
    let training = recipe(
        "recipe.real.training",
        "training",
        "script",
        "Training recipe",
    );
    let marketing = recipe(
        "recipe.real.marketing",
        "marketing",
        "product-sheet",
        "Marketing recipe",
    );
    register_recipe(&service, &workspace, "real-training.json", &training)?;
    register_recipe(&service, &workspace, "real-marketing.json", &marketing)?;
    let training_project = ProjectId::new("project-real-training")?;
    let training_revision = create_project(&service, &training_project, "Training")?;
    let training_hash = render_recipe(
        &service,
        &training_project,
        &training_revision,
        "training",
        "script",
        "recipe.real.training",
        &pin,
        "Training title",
        &font_path,
        "real-training",
    )?;
    let marketing_project = ProjectId::new("project-real-marketing")?;
    let marketing_revision = create_project(&service, &marketing_project, "Marketing")?;
    let marketing_hash = render_recipe(
        &service,
        &marketing_project,
        &marketing_revision,
        "marketing",
        "product-sheet",
        "recipe.real.marketing",
        &pin,
        "Marketing title",
        &font_path,
        "real-marketing",
    )?;
    assert_ne!(training_hash, marketing_hash);
    Ok(())
}

#[test]
fn agent_recipe_plan_user_edit_and_gap_rejection_render_real_mp4(
) -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os("AUTOV_FFMPEG").is_none() || std::env::var_os("AUTOV_FFPROBE").is_none() {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE are not set");
        return Ok(());
    }
    let font_path = std::env::var_os("AUTOV_FONT_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Windows/Fonts/NotoSansSC-VF.ttf"));
    if !font_path.is_file() {
        eprintln!("not_run: Noto Sans SC font is not available");
        return Ok(());
    }
    std::env::set_var("AUTOV_WORKER", env!("CARGO_BIN_EXE_autov-worker"));
    let workspace = TestDir::new("agent-real-recipe")?;
    let heartbeats = Arc::new(WorkerHeartbeatRegistry::new());
    let worker =
        Arc::new(WorkerProcessClient::from_env()?.with_heartbeat_registry(Arc::clone(&heartbeats)));
    let providers = Arc::new(worker_providers(worker));
    let service = HostService::new_with_worker_heartbeats(
        workspace.path.clone(),
        WorkspaceId::default_workspace()?,
        1,
        providers,
        heartbeats,
    )
    .with_trusted_approver(Some(trusted_client()?));
    service.recover_on_start()?;
    let pack = real_pack_manifest()?;
    register_pack(&service, &workspace, &pack)?;
    let pin = RecipeComponentPin {
        pack_id: pack.pack_id.clone(),
        version: pack.version.clone(),
        component_id: "title-card".to_owned(),
    };
    let recipe = RecipeManifest {
        schema_version: RECIPE_SCHEMA_VERSION,
        recipe_id: "recipe.real.agent".to_owned(),
        version: "1.0.0".to_owned(),
        title: "Agent recipe".to_owned(),
        summary: "Reviewed recipe used by Agent plan and user edit".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: vec!["script".to_owned()],
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![pin.clone()],
        scenes: vec![RecipeScene {
            scene_key: "intro".to_owned(),
            duration: RationalTime::from_seconds(1),
            components: vec![pin.clone()],
        }],
        optional_branches: Vec::new(),
        prerequisites: Vec::new(),
    };
    register_recipe(&service, &workspace, "real-agent.json", &recipe)?;
    let project_id = ProjectId::new("project-real-agent")?;
    let initial_revision = create_project(&service, &project_id, "Agent real recipe")?;
    let run = AgentRunRecord::new(
        "run-real-agent".to_owned(),
        project_id.clone(),
        initial_revision.clone(),
        AgentRunMode::Assisted,
        AgentRunLimits {
            max_steps: 5,
            max_elapsed_ms: 60_000,
            max_cost_units: 1_000,
            max_consecutive_failures: 3,
        },
        Vec::new(),
        1_000,
    )?;
    match service.handle(HostRequest::CreateAgentRun(Box::new(run.clone()))) {
        HostResponse::AgentRun(Some(saved)) => assert_eq!(saved, run),
        other => panic!("create real recipe AgentRun failed: {other:?}"),
    }
    let slot_assignment = RecipeSlotAssignment {
        pack_id: pin.pack_id.clone(),
        version: pin.version.clone(),
        component_id: pin.component_id.clone(),
        slot_name: "title".to_owned(),
        value: ComponentSlotValue::Text {
            text: "Agent title".to_owned(),
        },
    };
    let plan_request = RecipePlanRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        actor_id: "agent-e2e".to_owned(),
        base_revision_id: initial_revision.clone(),
        scenario_tags: vec!["training".to_owned()],
        available_inputs: vec!["script".to_owned()],
        available_features: BTreeSet::from(["2d".to_owned()]),
        slot_assignments: vec![slot_assignment.clone()],
        branch_selections: Vec::new(),
    };
    let proposal_id = match service.handle(HostRequest::InvokeAgentTool {
        run_id: "run-real-agent".to_owned(),
        call: autov_contracts::mcp::McpToolCall {
            name: "plan_recipe".to_owned(),
            arguments: serde_json::to_value(&plan_request)?,
        },
    }) {
        HostResponse::AgentToolCall(outcome) => {
            let proposal_id = match &*outcome.response {
                HostResponse::RecipePlan(plan) => {
                    let preview = plan.proposal.as_ref().expect("agent recipe proposal");
                    assert_eq!(preview.recipe_id, "recipe.real.agent");
                    assert_eq!(
                        preview
                            .proposal
                            .recipe
                            .as_ref()
                            .map(|provenance| provenance.recipe_id.as_str()),
                        Some("recipe.real.agent")
                    );
                    preview.proposal.proposal_id.clone()
                }
                other => panic!("agent plan_recipe must return RecipePlan: {other:?}"),
            };
            assert_eq!(outcome.run.usage.steps, 1);
            let audit = &outcome.run.tool_calls[0];
            assert_eq!(audit.tool_name, "plan_recipe");
            assert_eq!(audit.proposal_id, Some(proposal_id.clone()));
            assert_eq!(audit.revision_id, None);
            proposal_id
        }
        other => panic!("agent plan_recipe failed: {other:?}"),
    };
    let adopt_request = AdoptProposalRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        actor_id: "agent-e2e".to_owned(),
        proposal_id: proposal_id.clone(),
        expected_base_revision_id: initial_revision.clone(),
        expected_input_drafts: Vec::new(),
        idempotency_key: "agent-real-adopt".to_owned(),
    };
    let agent_revision = match service.handle(HostRequest::InvokeAgentTool {
        run_id: "run-real-agent".to_owned(),
        call: autov_contracts::mcp::McpToolCall {
            name: "adopt_proposal".to_owned(),
            arguments: serde_json::to_value(&adopt_request)?,
        },
    }) {
        HostResponse::AgentToolCall(outcome) => {
            let revision = match &*outcome.response {
                HostResponse::ProposalAdopted(adopted) => adopted
                    .revision
                    .clone()
                    .ok_or("agent adopted recipe must create a revision")?,
                other => panic!("agent adopt_proposal must return ProposalAdopted: {other:?}"),
            };
            assert_eq!(outcome.run.usage.steps, 2);
            let audit = &outcome.run.tool_calls[1];
            assert_eq!(audit.tool_name, "adopt_proposal");
            assert_eq!(audit.proposal_id, Some(proposal_id));
            assert_eq!(audit.revision_id, Some(revision.revision_id.clone()));
            revision
        }
        other => panic!("agent adopt_proposal failed: {other:?}"),
    };
    let agent_hash = render_revision(
        &service,
        &project_id,
        &agent_revision.revision_id,
        &font_path,
        "agent-real-v1",
    )?;
    let instance_id = agent_revision.composition.components[0].instance_id.clone();
    let user_preview = match service.handle(HostRequest::PreviewChange(PreviewChangeRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        actor_id: "local-user".to_owned(),
        base_revision_id: agent_revision.revision_id.clone(),
        targets: vec![autov_contracts::draft::DraftTarget::ProjectRoot],
        input_drafts: Vec::new(),
        commands: vec![CompositionCommand::SetComponentSlot {
            instance_id,
            slot_name: "title".to_owned(),
            value: ComponentSlotValue::Text {
                text: "User edited title".to_owned(),
            },
        }],
    })) {
        HostResponse::ProposalPreview(preview) => preview,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("user recipe edit preview failed: {other:?}"),
    };
    let user_revision = match service.handle(HostRequest::AdoptProposal(AdoptProposalRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        actor_id: "local-user".to_owned(),
        proposal_id: user_preview.proposal_id,
        expected_base_revision_id: agent_revision.revision_id.clone(),
        expected_input_drafts: Vec::new(),
        idempotency_key: "agent-real-user-edit".to_owned(),
    })) {
        HostResponse::ProposalAdopted(adopted) => adopted
            .revision
            .ok_or("user recipe edit must create a revision")?,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => panic!("user recipe edit adoption failed: {other:?}"),
    };
    let user_hash = render_revision(
        &service,
        &project_id,
        &user_revision.revision_id,
        &font_path,
        "agent-real-v2",
    )?;
    assert_ne!(agent_hash, user_hash);
    let gap_run = AgentRunRecord::new(
        "run-real-recipe-gaps".to_owned(),
        project_id.clone(),
        user_revision.revision_id.clone(),
        AgentRunMode::Assisted,
        AgentRunLimits {
            max_steps: 5,
            max_elapsed_ms: 60_000,
            max_cost_units: 1_000,
            max_consecutive_failures: 3,
        },
        Vec::new(),
        2_000,
    )?;
    match service.handle(HostRequest::CreateAgentRun(Box::new(gap_run))) {
        HostResponse::AgentRun(Some(_)) => {}
        other => panic!("create gap AgentRun failed: {other:?}"),
    }
    let mut missing_input = plan_request.clone();
    missing_input.base_revision_id = user_revision.revision_id.clone();
    missing_input.available_inputs.clear();
    let missing_input_plan = match service.handle(HostRequest::InvokeAgentTool {
        run_id: "run-real-recipe-gaps".to_owned(),
        call: autov_contracts::mcp::McpToolCall {
            name: "plan_recipe".to_owned(),
            arguments: serde_json::to_value(&missing_input)?,
        },
    }) {
        HostResponse::AgentToolCall(outcome) => {
            let plan = match &*outcome.response {
                HostResponse::RecipePlan(plan) => plan.clone(),
                other => panic!("missing-input plan_recipe must return RecipePlan: {other:?}"),
            };
            assert_eq!(outcome.run.usage.steps, 1);
            assert_eq!(outcome.run.tool_calls[0].proposal_id, None);
            plan
        }
        other => panic!("missing-input agent plan_recipe failed: {other:?}"),
    };
    assert!(missing_input_plan.selection.selected.is_none());
    assert!(missing_input_plan.proposal.is_none());
    assert!(missing_input_plan
        .preparation
        .as_ref()
        .is_some_and(
            |requirements| requirements.requirements.iter().any(|requirement| matches!(
                requirement,
                autov_contracts::recipe::RecipePreparationRequirement::Input { name }
                    if name == "script"
            ))
        ));
    let mut missing_capability = plan_request;
    missing_capability.base_revision_id = user_revision.revision_id.clone();
    missing_capability.available_features.clear();
    let missing_capability_plan = match service.handle(HostRequest::InvokeAgentTool {
        run_id: "run-real-recipe-gaps".to_owned(),
        call: autov_contracts::mcp::McpToolCall {
            name: "plan_recipe".to_owned(),
            arguments: serde_json::to_value(&missing_capability)?,
        },
    }) {
        HostResponse::AgentToolCall(outcome) => {
            let plan = match &*outcome.response {
                HostResponse::RecipePlan(plan) => plan.clone(),
                other => {
                    panic!("missing-capability plan_recipe must return RecipePlan: {other:?}")
                }
            };
            assert_eq!(outcome.run.usage.steps, 2);
            assert_eq!(outcome.run.tool_calls[1].proposal_id, None);
            plan
        }
        other => panic!("missing-capability agent plan_recipe failed: {other:?}"),
    };
    assert!(missing_capability_plan.selection.selected.is_none());
    assert!(missing_capability_plan.proposal.is_none());
    assert!(missing_capability_plan
        .preparation
        .as_ref()
        .is_some_and(
            |requirements| requirements.requirements.iter().any(|requirement| matches!(
                requirement,
                autov_contracts::recipe::RecipePreparationRequirement::Feature { feature }
                    if feature == "2d"
            ))
        ));
    Ok(())
}

#[test]
fn agent_run_interrupt_preserves_authorized_real_render_job(
) -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os("AUTOV_FFMPEG").is_none() || std::env::var_os("AUTOV_FFPROBE").is_none() {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE are not set");
        return Ok(());
    }
    let font_path = std::env::var_os("AUTOV_FONT_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Windows/Fonts/NotoSansSC-VF.ttf"));
    if !font_path.is_file() {
        eprintln!("not_run: Noto Sans SC font is not available");
        return Ok(());
    }
    std::env::set_var("AUTOV_WORKER", env!("CARGO_BIN_EXE_autov-worker"));
    let workspace = TestDir::new("agent-interrupt-real-job")?;
    let heartbeats = Arc::new(WorkerHeartbeatRegistry::new());
    let worker =
        Arc::new(WorkerProcessClient::from_env()?.with_heartbeat_registry(Arc::clone(&heartbeats)));
    let providers = Arc::new(worker_providers(worker));
    let service = HostService::new_with_worker_heartbeats(
        workspace.path.clone(),
        WorkspaceId::default_workspace()?,
        1,
        providers,
        heartbeats,
    )
    .with_trusted_approver(Some(trusted_client()?));
    service.recover_on_start()?;
    let pack = real_pack_manifest()?;
    register_pack(&service, &workspace, &pack)?;
    let pin = RecipeComponentPin {
        pack_id: pack.pack_id.clone(),
        version: pack.version.clone(),
        component_id: "title-card".to_owned(),
    };
    let recipe = RecipeManifest {
        schema_version: RECIPE_SCHEMA_VERSION,
        recipe_id: "recipe.real.interrupt".to_owned(),
        version: "1.0.0".to_owned(),
        title: "Interrupt recipe".to_owned(),
        summary: "Reviewed recipe used for agent interrupt evidence".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: vec!["script".to_owned()],
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![pin.clone()],
        scenes: vec![RecipeScene {
            scene_key: "intro".to_owned(),
            duration: RationalTime::from_seconds(1),
            components: vec![pin.clone()],
        }],
        optional_branches: Vec::new(),
        prerequisites: Vec::new(),
    };
    register_recipe(&service, &workspace, "real-interrupt.json", &recipe)?;
    let project_id = ProjectId::new("project-real-interrupt")?;
    let initial_revision = create_project(&service, &project_id, "Interrupt real job")?;
    let plan = match service.handle(HostRequest::PlanRecipe(RecipePlanRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        actor_id: "e2e".to_owned(),
        base_revision_id: initial_revision.clone(),
        scenario_tags: vec!["training".to_owned()],
        available_inputs: vec!["script".to_owned()],
        available_features: BTreeSet::from(["2d".to_owned()]),
        slot_assignments: vec![RecipeSlotAssignment {
            pack_id: pin.pack_id.clone(),
            version: pin.version.clone(),
            component_id: pin.component_id.clone(),
            slot_name: "title".to_owned(),
            value: ComponentSlotValue::Text {
                text: "Interrupt title".to_owned(),
            },
        }],
        branch_selections: Vec::new(),
    })) {
        HostResponse::RecipePlan(plan) => plan,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected plan recipe response: {other:?}").into()),
    };
    let proposal = plan
        .proposal
        .as_ref()
        .ok_or("ready interrupt recipe must produce a proposal")?;
    let adopted = match service.handle(HostRequest::AdoptProposal(AdoptProposalRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        actor_id: "e2e".to_owned(),
        proposal_id: proposal.proposal.proposal_id.clone(),
        expected_base_revision_id: initial_revision,
        expected_input_drafts: Vec::new(),
        idempotency_key: "real-interrupt-adopt".to_owned(),
    })) {
        HostResponse::ProposalAdopted(adopted) => adopted,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected adopt response: {other:?}").into()),
    };
    let revision = adopted
        .revision
        .ok_or("adopted interrupt proposal must create a revision")?;
    let production_plan = match service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id: project_id.clone(),
            revision_id: Some(revision.revision_id.clone()),
            fps: Fps::new(30, 1)?,
            fonts: vec![font_resource("Noto Sans SC", &font_path.to_string_lossy())?],
            video_codec: None,
        },
    )) {
        HostResponse::Plan(plan) => plan,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected production plan response: {other:?}").into()),
    };
    let started = match service.handle(HostRequest::StartProduction(StartJobRequest {
        plan_id: production_plan.plan_id,
        actor: "e2e".to_owned(),
        idempotency_key: "real-interrupt-start".to_owned(),
        grant_ids: Vec::new(),
    })) {
        HostResponse::JobStarted(started) => started,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected start response: {other:?}").into()),
    };
    let job_id = started.job.job_id.clone();
    let run = AgentRunRecord::new(
        "run-real-interrupt".to_owned(),
        project_id.clone(),
        revision.revision_id.clone(),
        AgentRunMode::Automatic,
        AgentRunLimits {
            max_steps: 5,
            max_elapsed_ms: 60_000,
            max_cost_units: 1_000,
            max_consecutive_failures: 3,
        },
        vec![job_id.clone()],
        1_000,
    )?;
    match service.handle(HostRequest::CreateAgentRun(Box::new(run))) {
        HostResponse::AgentRun(Some(_)) => {}
        other => return Err(format!("create interrupt AgentRun failed: {other:?}").into()),
    }
    match service.handle(HostRequest::InterruptAgentRun {
        run_id: "run-real-interrupt".to_owned(),
    }) {
        HostResponse::AgentRunInterrupted(outcome) => {
            assert_eq!(outcome.run.status, AgentRunStatus::Interrupted);
            assert_eq!(outcome.recovery.preserved_job_ids, vec![job_id.clone()]);
            assert!(outcome.recovery.cancel_job_ids.is_empty());
            assert!(outcome.recovery.must_reload_current_revision);
            assert!(outcome.recovery.must_reload_authorization);
            assert!(outcome.recovery.must_reload_job_state);
        }
        other => return Err(format!("interrupt real AgentRun failed: {other:?}").into()),
    }
    let job = wait_for_job(&service, &job_id)?;
    if job.state != JobState::Succeeded {
        return Err(format!(
            "interrupted agent run must not cancel an authorized job: state={:?} reason={:?}",
            job.state, job.terminal_reason
        )
        .into());
    }
    let result = match service.handle(HostRequest::GetJobResult {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::JobResult(result) => result,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected job result response: {other:?}").into()),
    };
    let video = result
        .artifacts
        .iter()
        .find(|artifact| artifact.artifact.media_type == "video/mp4")
        .ok_or("authorized render job must produce an MP4 artifact")?;
    if video.artifact.byte_len <= 1_000 || !Path::new(&video.path).is_file() {
        return Err("authorized render job produced no real MP4 file".into());
    }
    match service.handle(HostRequest::ResumeAgentRun {
        run_id: "run-real-interrupt".to_owned(),
    }) {
        HostResponse::AgentRun(Some(resumed)) => {
            assert_eq!(resumed.status, AgentRunStatus::Running);
            assert_eq!(resumed.revision_id, revision.revision_id);
        }
        other => return Err(format!("resume real AgentRun failed: {other:?}").into()),
    }
    Ok(())
}

#[test]
fn direct_and_agent_recipe_planning_yield_same_ir_and_real_mp4(
) -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os("AUTOV_FFMPEG").is_none() || std::env::var_os("AUTOV_FFPROBE").is_none() {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE are not set");
        return Ok(());
    }
    let font_path = std::env::var_os("AUTOV_FONT_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Windows/Fonts/NotoSansSC-VF.ttf"));
    if !font_path.is_file() {
        eprintln!("not_run: Noto Sans SC font is not available");
        return Ok(());
    }
    std::env::set_var("AUTOV_WORKER", env!("CARGO_BIN_EXE_autov-worker"));
    let workspace = TestDir::new("direct-agent-same-ir")?;
    let heartbeats = Arc::new(WorkerHeartbeatRegistry::new());
    let worker =
        Arc::new(WorkerProcessClient::from_env()?.with_heartbeat_registry(Arc::clone(&heartbeats)));
    let providers = Arc::new(worker_providers(worker));
    let service = HostService::new_with_worker_heartbeats(
        workspace.path.clone(),
        WorkspaceId::default_workspace()?,
        1,
        providers,
        heartbeats,
    )
    .with_trusted_approver(Some(trusted_client()?));
    service.recover_on_start()?;
    let pack = real_pack_manifest()?;
    register_pack(&service, &workspace, &pack)?;
    let pin = RecipeComponentPin {
        pack_id: pack.pack_id.clone(),
        version: pack.version.clone(),
        component_id: "title-card".to_owned(),
    };
    let recipe = RecipeManifest {
        schema_version: RECIPE_SCHEMA_VERSION,
        recipe_id: "recipe.real.compare".to_owned(),
        version: "1.0.0".to_owned(),
        title: "Same IR recipe".to_owned(),
        summary: "Reviewed recipe used to compare direct and agent planning".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: vec!["script".to_owned()],
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![pin.clone()],
        scenes: vec![RecipeScene {
            scene_key: "intro".to_owned(),
            duration: RationalTime::from_seconds(1),
            components: vec![pin.clone()],
        }],
        optional_branches: Vec::new(),
        prerequisites: Vec::new(),
    };
    register_recipe(&service, &workspace, "real-compare.json", &recipe)?;
    let project_id = ProjectId::new("project-real-compare")?;
    let initial_revision = create_project(&service, &project_id, "Compare direct and agent IR")?;
    let request = RecipePlanRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        actor_id: "compare".to_owned(),
        base_revision_id: initial_revision.clone(),
        scenario_tags: vec!["training".to_owned()],
        available_inputs: vec!["script".to_owned()],
        available_features: BTreeSet::from(["2d".to_owned()]),
        slot_assignments: vec![RecipeSlotAssignment {
            pack_id: pin.pack_id.clone(),
            version: pin.version.clone(),
            component_id: pin.component_id.clone(),
            slot_name: "title".to_owned(),
            value: ComponentSlotValue::Text {
                text: "Same IR title".to_owned(),
            },
        }],
        branch_selections: Vec::new(),
    };
    let direct_preview = match service.handle(HostRequest::PlanRecipe(request.clone())) {
        HostResponse::RecipePlan(plan) => plan
            .proposal
            .ok_or("direct plan_recipe must produce a proposal")?,
        other => return Err(format!("direct PlanRecipe failed: {other:?}").into()),
    };
    let run = AgentRunRecord::new(
        "run-real-compare".to_owned(),
        project_id.clone(),
        initial_revision.clone(),
        AgentRunMode::Assisted,
        AgentRunLimits {
            max_steps: 5,
            max_elapsed_ms: 60_000,
            max_cost_units: 1_000,
            max_consecutive_failures: 3,
        },
        Vec::new(),
        1_000,
    )?;
    match service.handle(HostRequest::CreateAgentRun(Box::new(run))) {
        HostResponse::AgentRun(Some(_)) => {}
        other => return Err(format!("create compare AgentRun failed: {other:?}").into()),
    }
    let agent_preview = match service.handle(HostRequest::InvokeAgentTool {
        run_id: "run-real-compare".to_owned(),
        call: autov_contracts::mcp::McpToolCall {
            name: "plan_recipe".to_owned(),
            arguments: serde_json::to_value(&request)?,
        },
    }) {
        HostResponse::AgentToolCall(outcome) => {
            let preview = match &*outcome.response {
                HostResponse::RecipePlan(plan) => plan
                    .proposal
                    .clone()
                    .ok_or("agent plan_recipe must produce a proposal")?,
                other => panic!("agent plan_recipe must return RecipePlan: {other:?}"),
            };
            assert_eq!(outcome.run.usage.steps, 1);
            assert_eq!(outcome.run.tool_calls.len(), 1);
            assert_eq!(outcome.run.tool_calls[0].tool_name, "plan_recipe");
            assert_eq!(
                outcome.run.tool_calls[0].proposal_id,
                Some(preview.proposal.proposal_id.clone())
            );
            preview
        }
        other => return Err(format!("agent plan_recipe failed: {other:?}").into()),
    };
    assert_ne!(
        direct_preview.proposal.proposal_id,
        agent_preview.proposal.proposal_id
    );
    assert_eq!(direct_preview.recipe_id, agent_preview.recipe_id);
    assert_eq!(direct_preview.recipe_version, agent_preview.recipe_version);
    assert_eq!(direct_preview.recipe_hash, agent_preview.recipe_hash);
    assert_eq!(direct_preview.commands, agent_preview.commands);
    assert_eq!(
        direct_preview.proposal.command_digest,
        agent_preview.proposal.command_digest
    );
    assert_eq!(direct_preview.proposal.base_revision_id, initial_revision);
    assert_eq!(agent_preview.proposal.base_revision_id, initial_revision);
    assert_eq!(
        direct_preview.proposal.changed_objects,
        agent_preview.proposal.changed_objects
    );
    assert_eq!(
        direct_preview.proposal.targets,
        agent_preview.proposal.targets
    );
    assert_eq!(
        direct_preview.proposal.missing_requirements,
        agent_preview.proposal.missing_requirements
    );
    assert_eq!(
        direct_preview.proposal.disposition,
        agent_preview.proposal.disposition
    );
    assert_eq!(
        direct_preview.proposal.recipe,
        agent_preview.proposal.recipe
    );
    assert_eq!(direct_preview.scene_ids, agent_preview.scene_ids);
    assert_eq!(
        direct_preview.component_instance_ids,
        agent_preview.component_instance_ids
    );
    assert_eq!(
        direct_preview.audio_track_ids,
        agent_preview.audio_track_ids
    );
    assert_eq!(direct_preview.audio_item_ids, agent_preview.audio_item_ids);
    let adopted = match service.handle(HostRequest::AdoptProposal(AdoptProposalRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: project_id.clone(),
        actor_id: "compare".to_owned(),
        proposal_id: direct_preview.proposal.proposal_id,
        expected_base_revision_id: initial_revision,
        expected_input_drafts: Vec::new(),
        idempotency_key: "real-compare-adopt".to_owned(),
    })) {
        HostResponse::ProposalAdopted(adopted) => adopted,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("adopt same-IR proposal failed: {other:?}").into()),
    };
    let revision = adopted
        .revision
        .ok_or("same-IR proposal adoption must create a revision")?;
    render_revision(
        &service,
        &project_id,
        &revision.revision_id,
        &font_path,
        "real-compare",
    )?;
    Ok(())
}

#[test]
fn real_agent_runtime_plans_two_goals_for_same_material_and_renders_mp4(
) -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os("AUTOV_FFMPEG").is_none() || std::env::var_os("AUTOV_FFPROBE").is_none() {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE are not set");
        return Ok(());
    }
    let font_path = std::env::var_os("AUTOV_FONT_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Windows/Fonts/NotoSansSC-VF.ttf"));
    if !font_path.is_file() {
        eprintln!("not_run: Noto Sans SC font is not available");
        return Ok(());
    }
    let (Some(server_path), Some(model_path)) = (
        std::env::var_os("AUTOV_LLAMA_SERVER").map(PathBuf::from),
        std::env::var_os("AUTOV_LLM_MODEL").map(PathBuf::from),
    ) else {
        eprintln!("not_run: AUTOV_LLAMA_SERVER/AUTOV_LLM_MODEL are not set");
        return Ok(());
    };
    if !server_path.is_file() || !model_path.is_file() {
        eprintln!("not_run: configured llama-server or model file is missing");
        return Ok(());
    }
    let port = free_port()?;
    let mut llama_server = LlamaServerGuard {
        child: Command::new(&server_path)
            .arg("-m")
            .arg(&model_path)
            .args([
                "--host",
                "127.0.0.1",
                "--port",
                &port.to_string(),
                "--ctx-size",
                "4096",
                "--threads",
                "4",
                "--no-webui",
                "--jinja",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?,
    };
    wait_for_llama_health(port, &mut llama_server.child)?;

    std::env::set_var("AUTOV_WORKER", env!("CARGO_BIN_EXE_autov-worker"));
    let workspace = TestDir::new("agent-goal-real-recipe")?;
    let heartbeats = Arc::new(WorkerHeartbeatRegistry::new());
    let worker =
        Arc::new(WorkerProcessClient::from_env()?.with_heartbeat_registry(Arc::clone(&heartbeats)));
    let providers = Arc::new(worker_providers(worker));
    let service = HostService::new_with_worker_heartbeats(
        workspace.path.clone(),
        WorkspaceId::default_workspace()?,
        1,
        providers,
        heartbeats,
    )
    .with_trusted_approver(Some(trusted_client()?));
    service.recover_on_start()?;
    let pack = real_pack_manifest()?;
    register_pack(&service, &workspace, &pack)?;
    let pin = RecipeComponentPin {
        pack_id: pack.pack_id.clone(),
        version: pack.version.clone(),
        component_id: "title-card".to_owned(),
    };
    let register_goal_recipe =
        |recipe_id: &str, tag: &str, title: &str| -> Result<(), Box<dyn std::error::Error>> {
            let recipe = RecipeManifest {
                schema_version: RECIPE_SCHEMA_VERSION,
                recipe_id: recipe_id.to_owned(),
                version: "1.0.0".to_owned(),
                title: title.to_owned(),
                summary: format!("Reviewed fixed-topology recipe for {tag} planning"),
                scenario_tags: vec![tag.to_owned()],
                required_inputs: vec!["product-brief".to_owned()],
                allowed_features: BTreeSet::from(["2d".to_owned()]),
                components: vec![pin.clone()],
                scenes: vec![RecipeScene {
                    scene_key: "goal".to_owned(),
                    duration: RationalTime::from_seconds(1),
                    components: vec![pin.clone()],
                }],
                optional_branches: Vec::new(),
                prerequisites: Vec::new(),
            };
            register_recipe(&service, &workspace, &format!("{tag}-goal.json"), &recipe)
        };
    register_goal_recipe(
        "recipe.real.goal.training",
        "training",
        "Training goal recipe",
    )?;
    register_goal_recipe(
        "recipe.real.goal.marketing",
        "marketing",
        "Marketing goal recipe",
    )?;

    let endpoint = format!("http://127.0.0.1:{port}/v1");
    let model_name = "qwen2.5-1.5b-instruct";
    let evidence_path = std::env::var_os("AUTOV_AGENT_GOAL_EVIDENCE").map(PathBuf::from);
    let evidence_dir = evidence_path
        .as_ref()
        .and_then(|path| path.parent())
        .map(PathBuf::from);
    let mut evidence_entries = Vec::new();
    let mut hashes = Vec::new();
    let mut titles = Vec::new();
    for (project_id_text, project_title, tag, recipe_id, goal) in [
        (
            "project-agent-goal-training",
            "Agent training goal",
            "training",
            "recipe.real.goal.training",
            "a short internal training explainer that teaches engineers why every Agent tool call must stay inside Host ownership and approval boundaries",
        ),
        (
            "project-agent-goal-marketing",
            "Agent marketing goal",
            "marketing",
            "recipe.real.goal.marketing",
            "a short customer-facing marketing video for a local-first video workspace that keeps creative control and evidence in the user's hands",
        ),
    ] {
        let project_id = ProjectId::new(project_id_text)?;
        let base_revision_id = create_project(&service, &project_id, project_title)?;
        let run_id = format!("run-agent-goal-{tag}");
        let run = AgentRunRecord::new(
            run_id.clone(),
            project_id.clone(),
            base_revision_id.clone(),
            AgentRunMode::Assisted,
            AgentRunLimits {
                max_steps: 8,
                max_elapsed_ms: 120_000,
                max_cost_units: 20_000,
                max_consecutive_failures: 3,
            },
            Vec::new(),
            1_000,
        )?;
        match service.handle(HostRequest::CreateAgentRun(Box::new(run))) {
            HostResponse::AgentRun(Some(_)) => {}
            other => return Err(format!("create goal AgentRun failed: {other:?}").into()),
        }
        let prompt = format!(
            "Create {goal}. Use the reviewed recipe \"{recipe_id}\" version \"1.0.0\" and the same available material product-brief; only the 2d feature is available. Call plan_recipe now with workspace_id \"default\", project_id \"{project_id_text}\", actor_id \"agent-goal\", base_revision_id \"{}\", scenario_tags [\"{tag}\"], available_inputs [\"product-brief\"], available_features [\"2d\"], branch_selections [], and the required slot_assignments that set pack-real-recipe@1.0.0 component title-card slot title to a concise title under 120 bytes that you write for this goal (value kind \"text\"). Replace YOUR_TITLE in this example and do not omit the slot_assignments: [{{\"pack_id\":\"pack-real-recipe\",\"version\":\"1.0.0\",\"component_id\":\"title-card\",\"slot_name\":\"title\",\"value\":{{\"kind\":\"text\",\"text\":\"YOUR_TITLE\"}}}}]. Do not adopt the proposal. After plan_recipe returns a proposal id, report it and stop.",
            base_revision_id.as_str(),
        );
        let session_path = workspace.path.join(format!("agent-goal-{tag}.json"));
        let mut config = AgentRuntimeConfig::new(endpoint.clone(), model_name, session_path.clone());
        config.allowed_tools = Some(vec!["plan_recipe".to_owned()]);
        config.force_initial_tool_call = true;
        config.max_response_tokens = Some(512);
        config.temperature = Some(0.0);
        config.context_token_budget = 1_024;
        config.actor_id = Some("agent-goal".to_owned());
        config.timeout_ms = 120_000;
        let mut host =
            |request: HostRequest| -> autov_contracts::error::CoreResult<HostResponse> {
                Ok(service.handle(request))
            };
        let outcome = run_agent_loop(&mut host, &run_id, Some(&prompt), &config)?;
        if let Some(dir) = &evidence_dir {
            std::fs::create_dir_all(dir)?;
            std::fs::copy(
                &session_path,
                dir.join(format!("agent-goal-{tag}-session.json")),
            )?;
        }
        if outcome.run.status != AgentRunStatus::Completed {
            return Err(format!(
                "real Agent goal run did not complete: status={:?} stop={:?} usage={:?} final={:?}",
                outcome.run.status, outcome.run.stop_reason, outcome.run.usage, outcome.final_text
            )
            .into());
        }
        let proposal_id = outcome
            .run
            .tool_calls
            .iter()
            .rev()
            .find(|call| call.tool_name == "plan_recipe" && call.succeeded)
            .and_then(|call| call.proposal_id.clone())
            .ok_or("real Agent goal run did not produce a plan_recipe proposal")?;
        let proposal_id_text = proposal_id.as_str().to_owned();
        let request = last_plan_recipe_request(&session_path)?;
        if request.project_id != project_id || request.scenario_tags != vec![tag.to_owned()] {
            return Err("real Agent plan_recipe arguments did not bind the goal query".into());
        }
        let title = recipe_title_text(&request)
            .ok_or("real Agent plan_recipe arguments did not fill the title slot")?;
        if title.trim().is_empty() {
            return Err("real Agent wrote an empty title slot".into());
        }
        titles.push(title.clone());
        let direct_preview = match service.handle(HostRequest::PlanRecipe(request.clone())) {
            HostResponse::RecipePlan(plan) => plan
                .proposal
                .ok_or("direct no-LLM plan_recipe must produce a proposal")?,
            HostResponse::Error(error) => return Err(Box::new(error)),
            other => return Err(format!("direct no-LLM plan_recipe failed: {other:?}").into()),
        };
        let proposal = {
            let mut uow =
                SqliteUnitOfWork::open(workspace.path.join(".autov").join("autov.db"))?;
            get_proposal(
                &mut uow,
                &WorkspaceId::default_workspace()?,
                &project_id,
                &request.actor_id,
                &proposal_id,
            )?
            .ok_or("real Agent recipe proposal was not persisted")?
        };
        if proposal
            .recipe
            .as_ref()
            .map(|provenance| provenance.recipe_id.as_str())
            != Some(recipe_id)
        {
            return Err(format!(
                "real Agent selected an unexpected recipe: {:?}",
                proposal.recipe
            )
            .into());
        }
        if direct_preview.commands != proposal.commands
            || direct_preview.proposal.command_digest != proposal.command_digest
            || direct_preview.proposal.changed_objects != proposal.changed_objects
            || direct_preview.proposal.recipe != proposal.recipe
        {
            return Err(
                "direct no-LLM and real Agent goal planning must produce the same recipe IR".into(),
            );
        }
        let adopted = match service.handle(HostRequest::AdoptProposal(AdoptProposalRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: project_id.clone(),
            actor_id: request.actor_id.clone(),
            proposal_id,
            expected_base_revision_id: base_revision_id.clone(),
            expected_input_drafts: Vec::new(),
            idempotency_key: format!("{run_id}-adopt"),
        })) {
            HostResponse::ProposalAdopted(adopted) => adopted,
            HostResponse::Error(error) => return Err(Box::new(error)),
            other => return Err(format!("adopt real Agent goal proposal failed: {other:?}").into()),
        };
        let revision = adopted
            .revision
            .ok_or("real Agent goal proposal adoption must create a revision")?;
        let (first_hash, first_path, first_job_id) = render_revision_artifact(
            &service,
            &project_id,
            &revision.revision_id,
            &font_path,
            &format!("{run_id}-v1"),
        )?;
        let (preview_path, preview_job_id) = preview_agent_frame(
            &service,
            &project_id,
            &revision.revision_id,
            &font_path,
            "agent-goal",
            &format!("{run_id}-preview"),
            0,
        )?;
        if let Some(dir) = &evidence_dir {
            std::fs::copy(
                &first_path,
                dir.join(format!("agent-goal-{tag}.mp4")),
            )?;
            std::fs::copy(
                &preview_path,
                dir.join(format!("agent-goal-{tag}-preview.png")),
            )?;
        }
        hashes.push(first_hash.clone());
        let mut edited_mp4_hash = None;
        let mut edited_job_id_text = None;
        if tag == "training" {
            let instance_id = revision.composition.components[0].instance_id.clone();
            let user_preview =
                match service.handle(HostRequest::PreviewChange(PreviewChangeRequest {
                    workspace_id: WorkspaceId::default_workspace()?,
                    project_id: project_id.clone(),
                    actor_id: "local-user".to_owned(),
                    base_revision_id: revision.revision_id.clone(),
                    targets: vec![autov_contracts::draft::DraftTarget::ProjectRoot],
                    input_drafts: Vec::new(),
                    commands: vec![CompositionCommand::SetComponentSlot {
                        instance_id,
                        slot_name: "title".to_owned(),
                        value: ComponentSlotValue::Text {
                            text: "User revised Agent title".to_owned(),
                        },
                    }],
                })) {
                    HostResponse::ProposalPreview(preview) => preview,
                    HostResponse::Error(error) => return Err(Box::new(error)),
                    other => return Err(format!("preview Agent user edit failed: {other:?}").into()),
                };
            let user_revision = match service.handle(HostRequest::AdoptProposal(AdoptProposalRequest {
                workspace_id: WorkspaceId::default_workspace()?,
                project_id: project_id.clone(),
                actor_id: "local-user".to_owned(),
                proposal_id: user_preview.proposal_id,
                expected_base_revision_id: revision.revision_id.clone(),
                expected_input_drafts: Vec::new(),
                idempotency_key: format!("{run_id}-user-edit"),
            })) {
                HostResponse::ProposalAdopted(adopted) => adopted
                    .revision
                    .ok_or("Agent user edit must create a revision")?,
                HostResponse::Error(error) => return Err(Box::new(error)),
                other => return Err(format!("adopt Agent user edit failed: {other:?}").into()),
            };
            let (edited_hash, edited_path, edited_job_id) = render_revision_artifact(
                &service,
                &project_id,
                &user_revision.revision_id,
                &font_path,
                &format!("{run_id}-v2"),
            )?;
            if edited_hash == first_hash {
                return Err("user edit to the Agent-produced revision did not change the MP4".into());
            }
            if let Some(dir) = &evidence_dir {
                std::fs::copy(
                    &edited_path,
                    dir.join("agent-goal-training-edited.mp4"),
                )?;
            }
            edited_mp4_hash = Some(edited_hash.as_str().to_owned());
            edited_job_id_text = Some(edited_job_id.as_str().to_owned());
        }
        eprintln!(
            "AGENT_GOAL_EVIDENCE tag={tag} status={:?} steps={} cost_units={} elapsed_ms={} recipe={} title={:?}",
            outcome.run.status,
            outcome.run.usage.steps,
            outcome.run.usage.cost_units,
            outcome.run.usage.elapsed_ms,
            recipe_id,
            title
        );
        evidence_entries.push(serde_json::json!({
            "tag": tag,
            "project_id": project_id.as_str(),
            "recipe_id": recipe_id,
            "title": title,
            "proposal_id": proposal_id_text,
            "command_digest": proposal.command_digest.as_str(),
            "mp4_hash": first_hash.as_str(),
            "production_job_id": first_job_id.as_str(),
            "preview_job_id": preview_job_id.as_str(),
            "user_edit_mp4_hash": edited_mp4_hash,
            "user_edit_job_id": edited_job_id_text,
            "tool_names": outcome.run.tool_calls.iter().map(|call| call.tool_name.clone()).collect::<Vec<_>>(),
            "usage": outcome.run.usage.clone(),
        }));
    }
    if hashes.len() != 2 || hashes[0] == hashes[1] {
        return Err("two goals on the same material must produce different real MP4s".into());
    }
    if titles.len() != 2 || titles[0] == titles[1] {
        return Err("the LLM should fill distinct title slots for the two goals".into());
    }
    if let Some(path) = evidence_path {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let evidence = serde_json::json!({
            "schema_version": 1,
            "date": "2027-01-02",
            "runtime": "Rust-native agent_runtime",
            "model": model_name,
            "same_material_input": "product-brief",
            "direct_and_agent_same_ir": true,
            "goals": evidence_entries,
        });
        std::fs::write(&path, serde_json::to_vec_pretty(&evidence)?)?;
    }
    Ok(())
}

#[test]
fn shared_prerequisite_preparation_plan_runs_through_real_worker_and_ffmpeg(
) -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os("AUTOV_FFMPEG").is_none() || std::env::var_os("AUTOV_FFPROBE").is_none() {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE are not set");
        return Ok(());
    }
    std::env::set_var("AUTOV_WORKER", env!("CARGO_BIN_EXE_autov-worker"));
    let workspace = TestDir::new("shared-prerequisite-preparation")?;
    let heartbeats = Arc::new(WorkerHeartbeatRegistry::new());
    let worker =
        Arc::new(WorkerProcessClient::from_env()?.with_heartbeat_registry(Arc::clone(&heartbeats)));
    let providers = Arc::new(worker_providers(worker));
    let service = HostService::new_with_worker_heartbeats(
        workspace.path.clone(),
        WorkspaceId::default_workspace()?,
        1,
        providers,
        heartbeats,
    )
    .with_trusted_approver(Some(trusted_client()?));
    service.recover_on_start()?;
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("examples")
        .join("golden-b")
        .join("lesson.mp4");
    let fixture = fixture.canonicalize()?;
    let video = std::fs::read(&fixture)?;
    let source = autov_contracts::capability::FileSource {
        path: fixture.to_string_lossy().into_owned(),
        content_hash: ContentHash::from_bytes(&video),
        byte_len: video.len() as u64,
    };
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
                        source: source.clone(),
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
                input_hashes: std::collections::BTreeMap::from([(
                    "source".to_owned(),
                    source.content_hash.clone(),
                )]),
                effects: BTreeSet::from([autov_contracts::plan::EffectKind::LocalCompute]),
            }
        };
    let recipe = RecipeManifest {
        schema_version: RECIPE_SCHEMA_VERSION,
        recipe_id: "recipe.prerequisite.prepare".to_owned(),
        version: "1.0.0".to_owned(),
        title: "Prerequisite preparation recipe".to_owned(),
        summary: "Two branches share one real media probe prerequisite".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: vec!["lesson".to_owned()],
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: Vec::new(),
        scenes: Vec::new(),
        optional_branches: vec![
            RecipeOptionalBranch {
                branch_id: "existing-narration".to_owned(),
                description: "Reuse existing narration".to_owned(),
                kind: autov_contracts::recipe::RecipeBranchKind::Note,
            },
            RecipeOptionalBranch {
                branch_id: "note".to_owned(),
                description: "Add a reviewed note".to_owned(),
                kind: autov_contracts::recipe::RecipeBranchKind::Note,
            },
        ],
        prerequisites: vec![
            declaration("probe-narration", "existing-narration"),
            declaration("probe-note", "note"),
        ],
    };
    register_recipe(&service, &workspace, "real-prepare-recipe.json", &recipe)?;
    let project_id = ProjectId::new("project-real-preparation")?;
    let initial_revision = create_project(&service, &project_id, "Real prerequisite preparation")?;
    let scene_id = autov_contracts::ids::SceneId::new("shared-prerequisite-scene")?;
    let scene_revision = match service.handle(HostRequest::ApplyCommands(
        autov_contracts::project::ApplyCommandsRequest {
            project_id: project_id.clone(),
            base_revision_id: initial_revision,
            idempotency_key: "real-prepare-scene".to_owned(),
            commands: vec![
                CompositionCommand::AddScene {
                    scene_id: scene_id.clone(),
                    duration: RationalTime::new(1, 1, 1)?,
                },
                CompositionCommand::SetPrimaryPlacement {
                    placement: autov_contracts::composition::PlacementMode::Sequential {
                        ordered_refs: vec![scene_id],
                        constraints: Vec::new(),
                    },
                },
            ],
            actor: "e2e".to_owned(),
        },
    )) {
        HostResponse::CommandsApplied(result) => result.revision_id,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("create real preparation scene failed: {other:?}").into()),
    };
    let upgraded = {
        let mut uow =
            autov_infra::SqliteUnitOfWork::open(workspace.path.join(".autov").join("autov.db"))?;
        autov_core::pack_documents::upgrade_pack_document(
            &mut uow,
            &autov_contracts::pack_document::UpgradePackRequest {
                project_id: project_id.clone(),
                base_revision_id: scene_revision,
                idempotency_key: "real-prepare-pin-recipe".to_owned(),
                kind: autov_contracts::pack_document::PackDocumentKind::Recipe,
                pack_id: PackId::new(&recipe.recipe_id)?,
                to_version: recipe.version.clone(),
                actor: "e2e".to_owned(),
            },
            2_000,
        )?
    };
    let compile_production_plan = |revision_id: &RevisionId| -> Result<
        autov_contracts::plan::PlanEnvelope,
        Box<dyn std::error::Error>,
    > {
        match service.handle(HostRequest::CreateProductionPlan(
            CreateProductionPlanRequest {
                project_id: project_id.clone(),
                revision_id: Some(revision_id.clone()),
                fps: Fps::new(30, 1)?,
                fonts: vec![font_resource(
                    "Noto Sans SC",
                    "C:/Windows/Fonts/NotoSansSC-VF.ttf",
                )?],
                video_codec: None,
            },
        )) {
            HostResponse::Plan(plan) => Ok(plan),
            HostResponse::Error(error) => Err(Box::new(error)),
            other => Err(format!("unexpected production plan response: {other:?}").into()),
        }
    };
    let production_plan_before_prerequisite = compile_production_plan(&upgraded.revision_id)?;
    let compiled = match service.handle(HostRequest::CompileRevisionPrerequisites(
        autov_contracts::prerequisite::RevisionPrerequisiteRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: project_id.clone(),
            revision_id: upgraded.revision_id.clone(),
            rules_version: "rules-1".to_owned(),
            budget_units: 100,
        },
    )) {
        HostResponse::RevisionPrerequisites(compiled) => compiled,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("compile real prerequisites failed: {other:?}").into()),
    };
    let recipe_prerequisites = compiled
        .recipes
        .iter()
        .find(|entry| entry.recipe_id == recipe.recipe_id)
        .ok_or("compiled real recipe prerequisites missing")?;
    let shared = recipe_prerequisites
        .nodes
        .first()
        .ok_or("shared real prerequisite node missing")?;
    if recipe_prerequisites.nodes.len() != 1 || !shared.shared {
        return Err("real prerequisite branches must share exactly one node".into());
    }
    assert_eq!(shared.required_by, ["existing-narration", "note"]);
    let plan = match service.handle(HostRequest::CreateRevisionPrerequisitePlan(
        autov_contracts::prerequisite::RevisionPrerequisitePlanRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: project_id.clone(),
            revision_id: upgraded.revision_id.clone(),
            rules_version: "rules-1".to_owned(),
            budget_units: 100,
            recipe_id: recipe.recipe_id.clone(),
            recipe_version: recipe.version.clone(),
            node_id: shared.node_id.clone(),
        },
    )) {
        HostResponse::Plan(plan) => plan,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("create real prerequisite plan failed: {other:?}").into()),
    };
    if plan.contract.graph.nodes.len() != 1
        || plan.contract.graph.nodes[0].node_id != shared.node_id
    {
        return Err("real preparation plan must contain the single shared node".into());
    }
    let started = match service.handle(HostRequest::StartPreparation(StartJobRequest {
        plan_id: plan.plan_id.clone(),
        actor: "e2e".to_owned(),
        idempotency_key: "real-prerequisite-start".to_owned(),
        grant_ids: Vec::new(),
    })) {
        HostResponse::JobStarted(started) => started,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("start real prerequisite job failed: {other:?}").into()),
    };
    let job = wait_for_job(&service, &started.job.job_id)?;
    if job.state != JobState::Succeeded {
        return Err(format!(
            "shared prerequisite preparation job failed: state={:?} reason={:?}",
            job.state, job.terminal_reason
        )
        .into());
    }
    let result = match service.handle(HostRequest::GetJobResult {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::JobResult(result) => result,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("get real prerequisite job result failed: {other:?}").into()),
    };
    let probe = result
        .artifacts
        .iter()
        .find(|artifact| {
            artifact.artifact.kind == autov_contracts::content::ArtifactKind::MediaProbe
        })
        .ok_or("real shared prerequisite job must produce a media probe artifact")?;
    if probe.artifact.byte_len == 0 || !Path::new(&probe.path).is_file() {
        return Err("real shared prerequisite job produced no probe file".into());
    }
    let probe_json: serde_json::Value = serde_json::from_slice(&std::fs::read(&probe.path)?)?;
    if probe_json.get("has_video") != Some(&serde_json::Value::Bool(true)) {
        return Err(format!("real media probe did not report video: {probe_json}").into());
    }
    let second_started = match service.handle(HostRequest::StartPreparation(StartJobRequest {
        plan_id: plan.plan_id.clone(),
        actor: "e2e".to_owned(),
        idempotency_key: "real-prerequisite-start-second".to_owned(),
        grant_ids: Vec::new(),
    })) {
        HostResponse::JobStarted(started) => started,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("start second prerequisite job failed: {other:?}").into()),
    };
    if second_started.job.job_id == job.job_id {
        return Err("a new idempotency key must start an independent prerequisite job".into());
    }
    let second_job = wait_for_job(&service, &second_started.job.job_id)?;
    if second_job.state != JobState::Succeeded {
        return Err(format!(
            "second shared prerequisite preparation job failed: state={:?} reason={:?}",
            second_job.state, second_job.terminal_reason
        )
        .into());
    }
    let second_result = match service.handle(HostRequest::GetJobResult {
        job_id: second_job.job_id.clone(),
    }) {
        HostResponse::JobResult(result) => result,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => {
            return Err(format!("get second prerequisite job result failed: {other:?}").into())
        }
    };
    let second_probe = second_result
        .artifacts
        .iter()
        .find(|artifact| {
            artifact.artifact.kind == autov_contracts::content::ArtifactKind::MediaProbe
        })
        .ok_or("second shared prerequisite job must produce a media probe artifact")?;
    let second_probe_json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&second_probe.path)?)?;
    if second_probe_json != probe_json {
        return Err(format!(
            "independent executions of the shared prerequisite must produce the same probe output: first={probe_json} second={second_probe_json}"
        )
        .into());
    }
    let replay = match service.handle(HostRequest::StartPreparation(StartJobRequest {
        plan_id: plan.plan_id.clone(),
        actor: "e2e".to_owned(),
        idempotency_key: "real-prerequisite-start".to_owned(),
        grant_ids: Vec::new(),
    })) {
        HostResponse::JobStarted(replayed) => replayed,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("replay real prerequisite start failed: {other:?}").into()),
    };
    if replay.job.job_id != job.job_id {
        return Err("replayed prerequisite start must return the same job".into());
    }
    let warm_plan = match service.handle(HostRequest::CreateRevisionPrerequisitePlan(
        autov_contracts::prerequisite::RevisionPrerequisitePlanRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: project_id.clone(),
            revision_id: upgraded.revision_id.clone(),
            rules_version: "rules-1".to_owned(),
            budget_units: 100,
            recipe_id: recipe.recipe_id.clone(),
            recipe_version: recipe.version.clone(),
            node_id: shared.node_id.clone(),
        },
    )) {
        HostResponse::Plan(plan) => plan,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("recompile warm prerequisite plan failed: {other:?}").into()),
    };
    if warm_plan.plan_id != plan.plan_id
        || warm_plan.canonical_plan_hash != plan.canonical_plan_hash
        || warm_plan.contract != plan.contract
    {
        return Err("preparation plan identity changed after a real job completed".into());
    }
    let production_plan_after_prerequisite = compile_production_plan(&upgraded.revision_id)?;
    if production_plan_after_prerequisite.plan_id != production_plan_before_prerequisite.plan_id
        || production_plan_after_prerequisite.canonical_plan_hash
            != production_plan_before_prerequisite.canonical_plan_hash
        || production_plan_after_prerequisite.contract
            != production_plan_before_prerequisite.contract
    {
        return Err(
            "shared prerequisite execution and warm cache must not change the production plan"
                .into(),
        );
    }
    Ok(())
}

fn recipe_title_text(request: &RecipePlanRequest) -> Option<String> {
    request.slot_assignments.iter().find_map(|assignment| {
        if assignment.slot_name != "title" {
            return None;
        }
        match &assignment.value {
            ComponentSlotValue::Text { text } => Some(text.clone()),
            _ => None,
        }
    })
}

fn last_plan_recipe_request(path: &Path) -> Result<RecipePlanRequest, Box<dyn std::error::Error>> {
    let session: serde_json::Value = serde_json::from_slice(&std::fs::read(path)?)?;
    let messages = session["messages"]
        .as_array()
        .ok_or("Agent session must contain messages")?;
    for message in messages.iter().rev() {
        if message["role"] != "assistant" {
            continue;
        }
        let Some(calls) = message["tool_calls"].as_array() else {
            continue;
        };
        for call in calls.iter().rev() {
            if call["function"]["name"] != "plan_recipe" {
                continue;
            }
            let arguments = &call["function"]["arguments"];
            let value = match arguments {
                serde_json::Value::String(text) => serde_json::from_str(text)?,
                other => other.clone(),
            };
            return Ok(serde_json::from_value(value)?);
        }
    }
    Err("Agent session contains no plan_recipe call".into())
}

fn free_port() -> Result<u16, Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    Ok(listener.local_addr()?.port())
}

struct LlamaServerGuard {
    child: Child,
}

impl Drop for LlamaServerGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn wait_for_llama_health(port: u16, child: &mut Child) -> Result<(), Box<dyn std::error::Error>> {
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        if let Some(status) = child.try_wait()? {
            return Err(format!("llama-server exited before health check: {status}").into());
        }
        let address: std::net::SocketAddr = format!("127.0.0.1:{port}")
            .parse()
            .expect("loopback address");
        if let Ok(mut stream) = TcpStream::connect_timeout(&address, Duration::from_millis(500)) {
            let _ = stream.write_all(
                format!(
                    "GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
                )
                .as_bytes(),
            );
            let mut response = String::new();
            let _ = stream.read_to_string(&mut response);
            if response.contains(" 200 ") || response.contains("200 OK") {
                return Ok(());
            }
        }
        if Instant::now() >= deadline {
            return Err("llama-server did not become healthy".into());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

use autov_app::files::font_resource;
use autov_app::service::HostService;
use autov_app::worker_heartbeat::WorkerHeartbeatRegistry;
use autov_app::worker_proxy::{worker_providers, WorkerProcessClient};
use autov_contracts::api::{
    CreateProductionPlanRequest, HostRequest, HostResponse, StartJobRequest,
};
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
use autov_contracts::proposal::AdoptProposalRequest;
use autov_contracts::recipe::{
    RecipeComponentPin, RecipeManifest, RecipeOptionalBranch, RecipePlanRequest, RecipeScene,
    RecipeSlotAssignment, RECIPE_SCHEMA_VERSION,
};
use autov_contracts::time::{Fps, RationalTime};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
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
                max_text_bytes: Some(64),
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
    Ok(video.artifact.content_hash.clone())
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

use autov_app::service::HostService;
use autov_app::worker_heartbeat::WorkerHeartbeatRegistry;
use autov_app::worker_proxy::{
    worker_providers_with_image_resolver, BlobImageResolver, WorkerProcessClient,
};
use autov_contracts::analysis::{
    AnalysisArtifact, AnalysisSourceRef, ReframeAspect, RegisterAuthorSubtitleRequest,
};
use autov_contracts::analysis_subtitles::SubtitleFormat;
use autov_contracts::api::{
    CreateAcceptanceReportRequest, CreateLocalImportPlanRequest, CreateMediaOpPlanRequest,
    CreateProductionPlanRequest, HostRequest, HostResponse, PreviewFrameRequest, StartJobRequest,
};
use autov_contracts::capability::{FileSource, FontResource, SourceFetchPurpose};
use autov_contracts::composition::{
    Canvas, Color, Composition, DurationSpec, ImageLayer, Layer, LayerContent, PlacementMode,
    PrimarySceneTrack, RectLayer, Scene, SequenceConstraint, TextLayer, Track, TrackItem,
    TrackItemSource, TrackKind, Transform, COMPOSITION_SCHEMA_VERSION,
};
use autov_contracts::content::{
    ArtifactRef, Asset, AssetKind, AssetRef, ContentHash, Representation, RepresentationKind,
    RightsRecord,
};
use autov_contracts::delivery::{DeliveryStatus, ReviewStatus, TechnicalStatus};
use autov_contracts::delivery_profile::{
    CreateDeliveryRevisionRequest, DeliveryProfile, DeliveryVariantOverride, SubtitlePolicy,
};
use autov_contracts::ids::{
    AssetId, JobId, LayerId, ProjectId, SceneId, TrackId, TrackItemId, WorkspaceId,
};
use autov_contracts::job::{Job, JobState};
use autov_contracts::media_ops::MediaOpRequest;
use autov_contracts::media_subtitle::{MediaSubtitleCue, MediaSubtitleRequest};
use autov_contracts::plan::{NodeParameters, PlanBody, PlanPurpose};
use autov_contracts::ports::UnitOfWork;
use autov_contracts::project::{CreateProjectRequest, VideoGoalSpec};
use autov_contracts::publish_kit::{
    PublishMetadata, PublishProvenance, PUBLISH_KIT_SCHEMA_VERSION,
};
use autov_contracts::time::{Fps, RationalTime, TimeInterval};
use autov_core::publish_kit::{
    verify_publish_kit_directory, write_publish_kit, PublishKitWriteRequest,
};
use autov_infra::SqliteUnitOfWork;
use autov_providers::LocalFileImportProvider;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock")
        .as_millis() as i64
}

fn wait_for_job(service: &HostService, job_id: &JobId) -> Result<Job, Box<dyn std::error::Error>> {
    let deadline = Instant::now() + Duration::from_secs(240);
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
            return Err("timed out waiting for golden A job".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn start_and_wait(
    service: &HostService,
    plan_id: &autov_contracts::ids::PlanId,
    key: &str,
) -> Result<Job, Box<dyn std::error::Error>> {
    let started = match service.handle(HostRequest::StartJob(StartJobRequest {
        plan_id: plan_id.clone(),
        actor: "golden-a".to_owned(),
        idempotency_key: key.to_owned(),
        grant_ids: Vec::new(),
    })) {
        HostResponse::JobStarted(started) => started,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected start response: {other:?}").into()),
    };
    let job = wait_for_job(service, &started.job.job_id)?;
    if job.state != JobState::Succeeded {
        return Err(format!(
            "golden A job {key} failed: state={:?} reason={:?}",
            job.state, job.terminal_reason
        )
        .into());
    }
    Ok(job)
}

fn job_result(
    service: &HostService,
    job_id: &JobId,
) -> Result<autov_contracts::api::JobResult, Box<dyn std::error::Error>> {
    match service.handle(HostRequest::GetJobResult {
        job_id: job_id.clone(),
    }) {
        HostResponse::JobResult(result) => Ok(result),
        HostResponse::Error(error) => Err(Box::new(error)),
        other => Err(format!("unexpected job result response: {other:?}").into()),
    }
}

fn import_file(
    service: &HostService,
    trusted: &Path,
    path: &Path,
    label: &str,
) -> Result<autov_contracts::content::ImportReport, Box<dyn std::error::Error>> {
    let request = CreateLocalImportPlanRequest {
        source_path: path.to_string_lossy().into_owned(),
        purpose: SourceFetchPurpose::ImportForEditing,
        access_right_confirmed: true,
        use_right_confirmed: true,
        declarant: "golden-a-local".to_owned(),
        max_bytes: 64 * 1024 * 1024,
        acquired_at_ms: now_ms(),
        dataset: None,
    };
    let plan = match service
        .handle_for_client(HostRequest::CreateLocalImportPlan(request), Some(trusted))
    {
        HostResponse::Plan(plan) => plan,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected local import plan response: {other:?}").into()),
    };
    let job = start_and_wait(service, &plan.plan_id, &format!("import-{label}"))?;
    let result = job_result(service, &job.job_id)?;
    result
        .import_report
        .ok_or_else(|| format!("local import {label} did not register an ImportReport").into())
}

fn asset_detail(
    service: &HostService,
    asset_id: &AssetId,
) -> Result<autov_contracts::api::AssetDetail, Box<dyn std::error::Error>> {
    match service.handle(HostRequest::GetAsset {
        asset_id: asset_id.clone(),
    }) {
        HostResponse::Asset(Some(detail)) => Ok(detail),
        HostResponse::Error(error) => Err(Box::new(error)),
        other => Err(format!("unexpected asset response: {other:?}").into()),
    }
}

fn acceptance_for(
    service: &HostService,
    job_id: &JobId,
) -> Result<autov_contracts::delivery::AcceptanceReport, Box<dyn std::error::Error>> {
    match service.handle(HostRequest::CreateAcceptanceReport(
        CreateAcceptanceReportRequest {
            job_id: job_id.clone(),
        },
    )) {
        HostResponse::AcceptanceReport(Some(report)) => Ok(report),
        HostResponse::Error(error) => Err(Box::new(error)),
        other => Err(format!("unexpected acceptance response: {other:?}").into()),
    }
}

fn probe_video(
    service: &HostService,
    path: &str,
    label: &str,
) -> Result<autov_contracts::capability::MediaProbeResult, Box<dyn std::error::Error>> {
    let plan = match service.handle(HostRequest::CreateProbePlan(
        autov_contracts::api::CreateProbePlanRequest {
            source_path: path.to_owned(),
        },
    )) {
        HostResponse::Plan(plan) => plan,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected probe plan response: {other:?}").into()),
    };
    let job = start_and_wait(service, &plan.plan_id, &format!("probe-{label}"))?;
    let result = job_result(service, &job.job_id)?;
    let probe = result
        .artifacts
        .first()
        .ok_or("probe job produced no probe report")?;
    let bytes = std::fs::read(&probe.path)?;
    Ok(serde_json::from_slice(&bytes)?)
}

fn text_layer(
    id: &str,
    text: &str,
    x: f32,
    y: f32,
    font_size: f32,
    max_width: f32,
    color: Color,
) -> Result<Layer, Box<dyn std::error::Error>> {
    Ok(Layer {
        id: LayerId::new(id)?,
        parent: None,
        transform: Transform {
            x,
            y,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation_deg: 0.0,
        },
        opacity: 1.0,
        content: LayerContent::Text(TextLayer {
            text: text.to_owned(),
            font_family: "Noto Sans SC".to_owned(),
            font_fallbacks: Vec::new(),
            font_size,
            color,
            max_width: Some(max_width),
            line_height: Some(font_size * 1.3),
        }),
        clip_rect: None,
        overlay_role: None,
        overlay_target: None,
    })
}

fn full_frame_image_layer(id: &str, asset: &AssetRef) -> Result<Layer, Box<dyn std::error::Error>> {
    Ok(Layer {
        id: LayerId::new(id)?,
        parent: None,
        transform: Transform::default(),
        opacity: 1.0,
        content: LayerContent::Image(ImageLayer {
            asset: asset.clone(),
            width: 1280.0,
            height: 720.0,
        }),
        clip_rect: None,
        overlay_role: None,
        overlay_target: None,
    })
}

fn card_layer(id: &str, width: f32, height: f32) -> Result<Layer, Box<dyn std::error::Error>> {
    Ok(Layer {
        id: LayerId::new(id)?,
        parent: None,
        transform: Transform {
            x: 72.0,
            y: 72.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation_deg: 0.0,
        },
        opacity: 1.0,
        content: LayerContent::Rect(RectLayer {
            width,
            height,
            color: Color::rgba(10, 18, 32, 200),
            corner_radius: 24.0,
        }),
        clip_rect: None,
        overlay_role: None,
        overlay_target: None,
    })
}

fn golden_a_composition(
    image_asset: &AssetRef,
    narration_asset: &AssetRef,
    cue_starts_ms: [u64; 3],
    cue_end_ms: u64,
    pptx_title: &str,
    pptx_body: &str,
    pdf_body: &str,
) -> Result<Composition, Box<dyn std::error::Error>> {
    let overlap = RationalTime::new(2, 1, 15)?;
    let first_start = cue_starts_ms[1] - cue_starts_ms[0];
    let second_start = cue_starts_ms[2] - cue_starts_ms[0];
    let total = cue_end_ms - cue_starts_ms[0];
    let first_boundary = RationalTime::new(first_start as i64, 1, 1_000)?;
    let second_boundary = RationalTime::new(second_start as i64, 1, 1_000)?;
    let total_time = RationalTime::new(total as i64, 1, 1_000)?;
    let first_duration = first_boundary
        .checked_add(overlap)
        .map_err(|error| format!("first scene duration: {error}"))?;
    let second_duration = second_boundary
        .checked_sub(first_boundary)
        .map_err(|error| format!("second scene start: {error}"))?
        .checked_add(overlap)
        .map_err(|error| format!("second scene duration: {error}"))?;
    let third_duration = total_time
        .checked_sub(second_boundary)
        .map_err(|error| format!("third scene duration: {error}"))?;
    let first = SceneId::new("golden-a-scene-1")?;
    let second = SceneId::new("golden-a-scene-2")?;
    let third = SceneId::new("golden-a-scene-3")?;
    let scenes = vec![
        Scene {
            id: first.clone(),
            duration: DurationSpec::fixed(first_duration)?,
            layers: vec![
                full_frame_image_layer("page-1-image", image_asset)?,
                text_layer(
                    "page-1-title",
                    pptx_title,
                    96.0,
                    150.0,
                    54.0,
                    1_050.0,
                    Color::opaque(10, 22, 42),
                )?,
                text_layer(
                    "page-1-body",
                    pptx_body,
                    96.0,
                    280.0,
                    34.0,
                    1_050.0,
                    Color::opaque(18, 36, 64),
                )?,
            ],
            animations: Vec::new(),
        },
        Scene {
            id: second.clone(),
            duration: DurationSpec::fixed(second_duration)?,
            layers: vec![
                card_layer("page-2-card", 1136.0, 576.0)?,
                text_layer(
                    "page-2-title",
                    "内容导入与转换损失",
                    118.0,
                    138.0,
                    56.0,
                    1_020.0,
                    Color::opaque(248, 250, 252),
                )?,
                text_layer(
                    "page-2-body",
                    pdf_body,
                    118.0,
                    270.0,
                    36.0,
                    1_020.0,
                    Color::opaque(226, 232, 240),
                )?,
            ],
            animations: Vec::new(),
        },
        Scene {
            id: third.clone(),
            duration: DurationSpec::fixed(third_duration)?,
            layers: vec![
                card_layer("page-3-card", 1136.0, 576.0)?,
                text_layer(
                    "page-3-title",
                    "导入旁白驱动时间轴",
                    118.0,
                    138.0,
                    56.0,
                    1_020.0,
                    Color::opaque(248, 250, 252),
                )?,
                text_layer(
                    "page-3-body",
                    "已上传音频与作者 Cue 直接进入 Base：不调用 TTS；时间轴在旁白时长内按 Cue 边界与转场重叠解析，预览复用同一渲染语义。",
                    118.0,
                    270.0,
                    36.0,
                    1_020.0,
                    Color::opaque(226, 232, 240),
                )?,
            ],
            animations: Vec::new(),
        },
    ];
    let composition = Composition {
        schema_version: COMPOSITION_SCHEMA_VERSION,
        canvas: Canvas::new(1280, 720, Color::opaque(10, 16, 28))?,
        scenes,
        primary_scene_track: PrimarySceneTrack {
            id: TrackId::new("golden-a-primary")?,
            muted: false,
            locked: false,
            placement: PlacementMode::Sequential {
                ordered_refs: vec![first.clone(), second.clone(), third.clone()],
                constraints: vec![
                    SequenceConstraint::Transition {
                        after_scene: first,
                        duration: overlap,
                    },
                    SequenceConstraint::Transition {
                        after_scene: second,
                        duration: overlap,
                    },
                ],
            },
        },
        tracks: vec![Track {
            id: TrackId::new("golden-a-narration")?,
            kind: TrackKind::Audio,
            z_order: 0,
            muted: false,
            locked: false,
            items: vec![TrackItem {
                id: TrackItemId::new("golden-a-narration-item")?,
                source: TrackItemSource::Asset {
                    asset: narration_asset.clone(),
                },
                start: RationalTime::zero(),
                duration: total_time,
                source_range: Some(TimeInterval::new(RationalTime::zero(), total_time)?),
                speed: Default::default(),
            }],
        }],
        components: Vec::new(),
        manual_locks: Vec::new(),
        cue_bindings: Vec::new(),
        illustration: None,
    };
    composition.validate()?;
    Ok(composition)
}

#[test]
fn golden_a_import_narration_cue_timeline_preview_subtitles_and_publish_kit(
) -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os("AUTOV_FFMPEG").is_none() || std::env::var_os("AUTOV_FFPROBE").is_none() {
        eprintln!("not_run: golden A real path requires AUTOV_FFMPEG/AUTOV_FFPROBE");
        return Ok(());
    }
    let font_path = PathBuf::from("C:/Windows/Fonts/NotoSansSC-VF.ttf");
    if !font_path.is_file() {
        eprintln!("not_run: Noto Sans SC font is missing");
        return Ok(());
    }
    let workspace = TestDir::new("golden-a")?;
    std::env::set_var("AUTOV_WORKER", env!("CARGO_BIN_EXE_autov-worker"));
    let heartbeats = Arc::new(WorkerHeartbeatRegistry::new());
    let worker =
        Arc::new(WorkerProcessClient::from_env()?.with_heartbeat_registry(Arc::clone(&heartbeats)));
    let mut providers = worker_providers_with_image_resolver(
        worker,
        Some(Arc::new(BlobImageResolver::new(
            workspace.path.join(".autov"),
        ))),
    );
    providers.local_import = Some(Arc::new(LocalFileImportProvider::from_env()));
    let providers = Arc::new(providers);
    let service = HostService::new_with_worker_heartbeats(
        workspace.path.clone(),
        WorkspaceId::default_workspace()?,
        1,
        providers,
        heartbeats,
    )
    .with_trusted_approver(Some(std::env::current_exe()?));
    service.recover_on_start()?;
    let trusted = std::env::current_exe()?;

    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let pptx = repo.join("experiments/g03_docs/fixtures/pptx_content.pptx");
    let pdf = repo.join("experiments/g03_docs/fixtures/pdf_text.pdf");
    let image = repo.join("apps/autov-app/tests/fixtures/frame_720p.png");
    let narration = repo.join("experiments/reports/evidence/G05-2027-01-01-harness-narration.wav");
    let video = repo.join("examples/golden-a/insert-720p.mp4");

    let pptx_report = import_file(&service, &trusted, &pptx, "pptx")?;
    let pdf_report = import_file(&service, &trusted, &pdf, "pdf")?;
    let image_report = import_file(&service, &trusted, &image, "image")?;
    let narration_report = import_file(&service, &trusted, &narration, "narration")?;
    let video_report = import_file(&service, &trusted, &video, "main-video")?;

    let pptx_document = pptx_report
        .format_report
        .as_ref()
        .and_then(|format| format.document_content_report.as_ref())
        .ok_or("PPTX import must expose a DocumentContentReport")?;
    if pptx_document.text_blocks.is_empty() || pptx_document.outline.is_empty() {
        return Err("PPTX content import must expose body text and an outline".into());
    }
    if pptx_document.losses.is_empty() {
        return Err("PPTX content fixture must report conversion losses".into());
    }
    let pdf_document = pdf_report
        .format_report
        .as_ref()
        .and_then(|format| format.document_content_report.as_ref())
        .ok_or("PDF import must expose a DocumentContentReport")?;
    if pdf_document.text_blocks.is_empty()
        || pdf_document
            .text_blocks
            .iter()
            .any(|block| block.locator.page_number.is_none())
    {
        return Err("PDF content import must expose page-located text blocks".into());
    }
    if narration_report.media_type != "audio/wav" {
        return Err(format!(
            "narration import media type mismatch: {}",
            narration_report.media_type
        )
        .into());
    }
    let pptx_title = pptx_document
        .title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
        .unwrap_or("PPTX 导入页面");
    let pptx_body = pptx_document
        .text_blocks
        .iter()
        .map(|block| block.text.trim())
        .find(|text| !text.is_empty() && *text != pptx_title)
        .ok_or("PPTX import must provide non-title body text")?;
    let pdf_body = pdf_document
        .text_blocks
        .iter()
        .map(|block| block.text.trim())
        .find(|text| !text.is_empty())
        .ok_or("PDF import must provide body text")?;
    let pptx_title = pptx_title.chars().take(48).collect::<String>();
    let pptx_body = pptx_body.chars().take(72).collect::<String>();
    let pdf_body = pdf_body.chars().take(72).collect::<String>();
    let narration_detail = asset_detail(&service, &narration_report.asset_id)?;
    if !narration_detail
        .representations
        .iter()
        .any(|representation| {
            representation.representation_kind == RepresentationKind::Original
                && representation.content_hash == narration_report.content_hash
        })
    {
        return Err("narration import must register an Original representation".into());
    }

    let pptx_asset = AssetRef {
        asset_id: pptx_report.asset_id.clone(),
        content_hash: pptx_report.content_hash.clone(),
    };
    let pdf_asset = AssetRef {
        asset_id: pdf_report.asset_id.clone(),
        content_hash: pdf_report.content_hash.clone(),
    };
    let image_asset = AssetRef {
        asset_id: image_report.asset_id.clone(),
        content_hash: image_report.content_hash.clone(),
    };
    let narration_asset = AssetRef {
        asset_id: narration_report.asset_id.clone(),
        content_hash: narration_report.content_hash.clone(),
    };
    let video_asset = AssetRef {
        asset_id: video_report.asset_id.clone(),
        content_hash: video_report.content_hash.clone(),
    };
    if pptx_asset.content_hash == pdf_asset.content_hash
        || image_asset.content_hash == narration_asset.content_hash
    {
        return Err("golden A source assets must be distinct".into());
    }

    // The authored cue timings are registered as real analysis data. The
    // production composition below derives its scene durations from these cues.
    let srt = concat!(
        "1\n00:00:00,000 --> 00:00:01,867\n",
        "把项目复盘做成清晰、可编辑的短视频\n\n",
        "2\n00:00:01,867 --> 00:00:03,733\n",
        "文档内容按页与段落进入可编辑页面，并保留来源定位\n\n",
        "3\n00:00:03,733 --> 00:00:05,733\n",
        "已导入旁白与作者 Cue 驱动时间轴，不调用 TTS\n",
    );
    let transcript = match service.handle(HostRequest::RegisterAuthorSubtitle(
        RegisterAuthorSubtitleRequest {
            analysis_version: "golden-a-author-1".to_owned(),
            source: AnalysisSourceRef {
                asset_id: narration_report.asset_id.clone(),
                content_hash: narration_report.content_hash.clone(),
            },
            language: "zh".to_owned(),
            format: SubtitleFormat::Srt,
            content: srt.to_owned(),
        },
    )) {
        HostResponse::AnalysisArtifact(Some(record)) => match &record.artifact {
            AnalysisArtifact::Transcript(transcript) => transcript.clone(),
            other => return Err(format!("expected a transcript artifact: {other:?}").into()),
        },
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("register author subtitle failed: {other:?}").into()),
    };
    if transcript.cues.len() != 3 {
        return Err("author subtitle must produce exactly three narration cues".into());
    }
    let cue_starts_ms = [
        transcript.cues[0].range.start_ms,
        transcript.cues[1].range.start_ms,
        transcript.cues[2].range.start_ms,
    ];
    let cue_end_ms = transcript.cues[2].range.end_ms;
    if cue_starts_ms != [0, 1867, 3733] || cue_end_ms != 5733 {
        return Err(
            format!("unexpected narration cue timings: {cue_starts_ms:?} -> {cue_end_ms}").into(),
        );
    }

    let mut composition = golden_a_composition(
        &image_asset,
        &narration_asset,
        cue_starts_ms,
        cue_end_ms,
        &pptx_title,
        &pptx_body,
        &pdf_body,
    )?;
    composition.tracks.push(Track {
        id: TrackId::new("golden-a-video-track")?,
        kind: TrackKind::Overlay,
        z_order: 1,
        muted: false,
        locked: false,
        items: vec![TrackItem {
            id: TrackItemId::new("golden-a-video-clip")?,
            source: TrackItemSource::Asset { asset: video_asset },
            start: RationalTime::new(60, 1, 30)?,
            duration: RationalTime::new(60, 1, 30)?,
            source_range: Some(TimeInterval::new(
                RationalTime::zero(),
                RationalTime::new(60, 1, 30)?,
            )?),
            speed: Default::default(),
        }],
    });
    composition.validate()?;
    let project_id = ProjectId::new("project-golden-a")?;
    let (project_id, revision_id) =
        match service.handle(HostRequest::ProjectCreate(Box::new(CreateProjectRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: Some(project_id.clone()),
            name: "黄金 A 真实链路".to_owned(),
            goal: VideoGoalSpec::new("用 PPTX/PDF 页面、作者旁白 Cue 和真实预览生成 16:9 成片"),
            initial_composition: Some(composition),
            actor: "golden-a".to_owned(),
        }))) {
            HostResponse::ProjectCreated(created) => (
                created.project.project_id.clone(),
                created.initial_revision.revision_id.clone(),
            ),
            HostResponse::Error(error) => return Err(Box::new(error)),
            other => return Err(format!("unexpected project create response: {other:?}").into()),
        };

    let font_bytes = std::fs::read(&font_path)?;
    let font = FontResource {
        family: "Noto Sans SC".to_owned(),
        path: font_path.to_string_lossy().into_owned(),
        sha256: ContentHash::from_bytes(&font_bytes),
    };
    let production_plan = match service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id: ProjectId::new("project-golden-a")?,
            revision_id: Some(revision_id.clone()),
            fps: Fps::new(30, 1)?,
            fonts: vec![font.clone()],
            video_codec: None,
        },
    )) {
        HostResponse::Plan(plan) => plan,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected production plan response: {other:?}").into()),
    };
    let narration_spec = production_plan
        .contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::MediaCompose { spec } => Some(spec),
            _ => None,
        })
        .ok_or("production plan must contain a media compose node")?;
    if narration_spec
        .audio_input
        .as_ref()
        .map(|audio| &audio.content_hash)
        != Some(&narration_report.content_hash)
    {
        return Err("production plan must bind the imported narration content hash".into());
    }
    let timing = narration_spec
        .mux_timing
        .as_ref()
        .ok_or("production narration must carry mux timing")?;
    if timing.sample_rate != 22_050
        || timing.audio_timing.presentation.first_sample != 0
        || timing.audio_timing.presentation.end_sample_exclusive > 126_623
    {
        return Err(format!("unexpected production mux timing: {timing:?}").into());
    }
    if narration_spec.frame_count != 172 {
        return Err(format!(
            "cue-driven timeline must resolve to 172 frames, got {}",
            narration_spec.frame_count
        )
        .into());
    }
    if narration_spec.video_clips.len() != 1
        || narration_spec.video_clips[0].content_hash != video_report.content_hash
        || narration_spec.video_clips[0].start_frame != 60
        || narration_spec.video_clips[0].frame_count != 60
    {
        return Err(format!(
            "golden A plan must include the imported video SourceClip: {:?}",
            narration_spec.video_clips
        )
        .into());
    }
    if production_plan
        .contract
        .input_asset_hashes
        .get("audio:narration")
        != Some(&narration_report.content_hash)
    {
        return Err("production plan input hashes must include the imported narration".into());
    }
    if !matches!(production_plan.contract.body, PlanBody::Production(_)) {
        return Err("expected a Production plan body".into());
    }

    let production_job = match service.handle(HostRequest::StartProduction(StartJobRequest {
        plan_id: production_plan.plan_id.clone(),
        actor: "golden-a".to_owned(),
        idempotency_key: "golden-a-production".to_owned(),
        grant_ids: Vec::new(),
    })) {
        HostResponse::JobStarted(started) => started.job,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected production start response: {other:?}").into()),
    };
    let production_job = wait_for_job(&service, &production_job.job_id)?;
    if production_job.state != JobState::Succeeded {
        return Err(format!(
            "golden A production job failed: state={:?} reason={:?}",
            production_job.state, production_job.terminal_reason
        )
        .into());
    }
    let production_result = job_result(&service, &production_job.job_id)?;
    let production_view = production_result
        .artifacts
        .first()
        .ok_or("production job produced no artifact")?;
    if production_view.artifact.media_type != "video/mp4"
        || production_view.artifact.byte_len == 0
        || !Path::new(&production_view.path).is_file()
    {
        return Err("production job must produce a real MP4 artifact".into());
    }
    let production_probe = probe_video(&service, &production_view.path, "production")?;
    if !production_probe.has_video
        || !production_probe.has_audio
        || production_probe.width != Some(1280)
        || production_probe.height != Some(720)
        || production_probe.audio_codec.as_deref() != Some("aac")
        || production_probe.sample_rate != Some(22_050)
    {
        return Err(format!(
            "production MP4 must be 16:9 H.264/AAC with imported narration: {production_probe:?}"
        )
        .into());
    }
    if production_probe.duration_ms < 5_600 || production_probe.duration_ms > 5_850 {
        return Err(format!(
            "production MP4 duration must stay within the narration budget: {}ms",
            production_probe.duration_ms
        )
        .into());
    }

    let production_acceptance = acceptance_for(&service, &production_job.job_id)?;
    if production_acceptance.technical_status != TechnicalStatus::Passed
        || production_acceptance.project_id.as_ref() != Some(&project_id)
        || production_acceptance.revision_id.as_ref() != Some(&revision_id)
        || production_acceptance.goal.is_none()
        || production_acceptance.review_status != ReviewStatus::Pending
        || production_acceptance.delivery_status != DeliveryStatus::ReadyForReview
        || production_acceptance.required_outputs.is_empty()
        || production_acceptance
            .required_outputs
            .iter()
            .any(|output| !output.satisfied)
    {
        return Err(format!(
            "production acceptance is not a complete real technical report: {production_acceptance:?}"
        )
        .into());
    }

    let preview = match service.handle(HostRequest::PreviewFrame(PreviewFrameRequest {
        project_id: ProjectId::new("project-golden-a")?,
        revision_id: revision_id.clone(),
        frame_index: 70,
        fps: Fps::new(30, 1)?,
        fonts: vec![font.clone()],
        actor_id: "golden-a".to_owned(),
        request_key: "golden-a-preview-frame-70".to_owned(),
    })) {
        HostResponse::PreviewFrameStarted(started) => started,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected preview response: {other:?}").into()),
    };
    let preview_job = wait_for_job(&service, &preview.job.job_id)?;
    if preview_job.state != JobState::Succeeded {
        return Err(format!(
            "golden A preview failed: state={:?} reason={:?}",
            preview_job.state, preview_job.terminal_reason
        )
        .into());
    }
    let preview_result = job_result(&service, &preview.job.job_id)?;
    let preview_view = preview_result
        .artifacts
        .first()
        .ok_or("preview job produced no frame")?;
    let preview_bytes = std::fs::read(&preview_view.path)?;
    if &preview_bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("preview artifact must be a real PNG".into());
    }
    match service.handle(HostRequest::ProjectGet {
        project_id: project_id.clone(),
    }) {
        HostResponse::Project(Some(project)) if project.head_revision_id == revision_id => {}
        other => return Err(format!("preview must not change the project head: {other:?}").into()),
    }
    let transition_preview = match service.handle(HostRequest::PreviewFrame(PreviewFrameRequest {
        project_id: project_id.clone(),
        revision_id: revision_id.clone(),
        frame_index: 57,
        fps: Fps::new(30, 1)?,
        fonts: vec![font.clone()],
        actor_id: "golden-a".to_owned(),
        request_key: "golden-a-preview-transition-57".to_owned(),
    })) {
        HostResponse::PreviewFrameStarted(started) => started,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected transition preview response: {other:?}").into()),
    };
    let transition_job = wait_for_job(&service, &transition_preview.job.job_id)?;
    if transition_job.state != JobState::Succeeded {
        return Err(format!(
            "golden A transition preview failed: state={:?} reason={:?}",
            transition_job.state, transition_job.terminal_reason
        )
        .into());
    }
    let transition_result = job_result(&service, &transition_job.job_id)?;
    let transition_view = transition_result
        .artifacts
        .first()
        .ok_or("transition preview produced no frame")?;
    let transition_bytes = std::fs::read(&transition_view.path)?;
    if &transition_bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("transition preview must be a real PNG".into());
    }

    let subtitle_cues = transcript
        .cues
        .iter()
        .map(|cue| MediaSubtitleCue {
            start_ms: cue.range.start_ms,
            end_ms: cue.range.end_ms,
            text: cue.text.clone(),
        })
        .collect::<Vec<_>>();
    let subtitled_path = workspace.path.join("golden-a-subtitled.mp4");
    let subtitle_plan =
        match service.handle(HostRequest::CreateMediaOpPlan(CreateMediaOpPlanRequest {
            request: MediaOpRequest::Subtitle {
                request: MediaSubtitleRequest {
                    source: FileSource {
                        path: production_view.path.clone(),
                        content_hash: production_view.artifact.content_hash.clone(),
                        byte_len: production_view.artifact.byte_len,
                    },
                    output_path: subtitled_path.to_string_lossy().into_owned(),
                    fps: Fps::new(30, 1)?,
                    video_codec: "libopenh264".to_owned(),
                    font_path: font_path.to_string_lossy().into_owned(),
                    font_size_px: 38,
                    safe_bottom_margin_px: 48,
                    cues: subtitle_cues,
                    preserve_audio: true,
                },
            },
        })) {
            HostResponse::Plan(plan) => plan,
            HostResponse::Error(error) => return Err(Box::new(error)),
            other => return Err(format!("unexpected subtitle plan response: {other:?}").into()),
        };
    let subtitle_job = start_and_wait(&service, &subtitle_plan.plan_id, "golden-a-subtitle")?;
    let subtitle_result = job_result(&service, &subtitle_job.job_id)?;
    let subtitle_view = subtitle_result
        .artifacts
        .first()
        .ok_or("subtitle job produced no artifact")?;
    let subtitled_bytes = std::fs::read(&subtitle_view.path)?;
    if subtitled_bytes.is_empty() || &subtitled_bytes[4..8] != b"ftyp" {
        return Err("subtitle job must produce a real MP4".into());
    }
    let subtitle_probe = probe_video(&service, &subtitle_view.path, "subtitle")?;
    if !subtitle_probe.has_audio
        || subtitle_probe.width != Some(1280)
        || subtitle_probe.height != Some(720)
    {
        return Err(format!(
            "subtitled 16:9 MP4 must preserve the imported narration audio: {subtitle_probe:?}"
        )
        .into());
    }
    let subtitle_acceptance = acceptance_for(&service, &subtitle_job.job_id)?;
    if subtitle_acceptance.technical_status != TechnicalStatus::Passed
        || subtitle_acceptance.project_id.is_some()
        || subtitle_acceptance.required_outputs.is_empty()
        || subtitle_acceptance
            .required_outputs
            .iter()
            .any(|output| !output.satisfied)
    {
        return Err(format!(
            "subtitle acceptance must pass for the real MediaOp output: {subtitle_acceptance:?}"
        )
        .into());
    }

    let profile = DeliveryProfile {
        profile_id: "golden-a-profile".to_owned(),
        version: "1.0.0".to_owned(),
        width: 1280,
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
        HostResponse::DeliveryProfile(Some(saved)) if saved == profile => {}
        other => return Err(format!("unexpected delivery profile response: {other:?}").into()),
    }
    let delivery_revision = match service.handle(HostRequest::CreateDeliveryRevision(
        CreateDeliveryRevisionRequest {
            delivery_revision_id: "golden-a-delivery-landscape".to_owned(),
            project_id: project_id.clone(),
            revision_id: revision_id.clone(),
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
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected delivery revision response: {other:?}").into()),
    };
    let cover = std::fs::read(&image)?;
    let generated_at_ms = now_ms();
    let metadata = PublishMetadata {
        schema_version: PUBLISH_KIT_SCHEMA_VERSION,
        title: "黄金 A：文档页、导入旁白与作者 Cue".to_owned(),
        description: "PPTX/PDF 内容导入、图片页面、导入旁白与作者字幕的 Base 16:9 成片".to_owned(),
        tags: vec!["golden-a".to_owned(), "narration".to_owned()],
        locale: Some("zh".to_owned()),
    };
    let provenance = PublishProvenance {
        schema_version: PUBLISH_KIT_SCHEMA_VERSION,
        project_id: project_id.clone(),
        revision_id: revision_id.clone(),
        delivery_revision_id: delivery_revision.delivery_revision_id.clone(),
        profile_id: delivery_revision.profile_id.clone(),
        profile_version: delivery_revision.profile_version.clone(),
        profile_hash: delivery_revision.profile_hash.clone(),
        source_artifacts: vec![
            ArtifactRef {
                artifact_id: production_view.artifact.artifact_id.clone(),
                content_hash: production_view.artifact.content_hash.clone(),
            },
            ArtifactRef {
                artifact_id: subtitle_view.artifact.artifact_id.clone(),
                content_hash: subtitle_view.artifact.content_hash.clone(),
            },
        ],
        generated_at_ms,
    };
    let publish_root = workspace.path.join("golden-a-publish");
    let manifest = write_publish_kit(
        &publish_root,
        &PublishKitWriteRequest {
            delivery_revision: &delivery_revision,
            metadata: &metadata,
            provenance: &provenance,
            acceptance: &subtitle_acceptance,
            video: &subtitled_bytes,
            subtitle: Some(srt.as_bytes()),
            cover: Some(&cover),
            kit_version: 1,
            generated_at_ms,
        },
    )?;
    verify_publish_kit_directory(&publish_root.join("v0001"))?;
    if manifest.kit_version != 1
        || std::fs::read(publish_root.join("v0001").join("video.mp4"))? != subtitled_bytes
        || std::fs::read(publish_root.join("v0001").join("subtitles.srt"))? != srt.as_bytes()
    {
        return Err(
            "publish kit must retain the real subtitled video and authored subtitles".into(),
        );
    }
    let provenance_json =
        std::fs::read_to_string(publish_root.join("v0001").join("provenance.json"))?;
    if !provenance_json.contains(subtitle_view.artifact.content_hash.as_str())
        || !provenance_json.contains(production_view.artifact.artifact_id.as_str())
    {
        return Err("publish provenance must reference the real production artifacts".into());
    }

    // Proxy-only audio must never satisfy the formal Production contract even
    // though the bytes exist in the managed Blob store.
    let proxy_asset_id = AssetId::new("asset-golden-a-proxy-narration")?;
    let proxy_asset = Asset {
        asset_id: proxy_asset_id.clone(),
        content_hash: narration_report.content_hash.clone(),
        media_type: "audio/wav".to_owned(),
        byte_len: narration_report.byte_len,
        original_name: Some("narration-proxy.wav".to_owned()),
        rights: RightsRecord::default(),
        created_at_ms: now_ms(),
        kind: AssetKind::SourceAsset,
    };
    let proxy_representation = Representation {
        representation_id: "golden-a-proxy-representation".to_owned(),
        asset_id: proxy_asset_id.clone(),
        artifact_id: None,
        content_hash: narration_report.content_hash.clone(),
        purpose: "preview_proxy".to_owned(),
        media_type: "audio/wav".to_owned(),
        created_at_ms: now_ms(),
        representation_kind: RepresentationKind::Proxy,
    };
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        uow.transaction(&mut |repositories| {
            repositories.content().insert_asset(&proxy_asset)?;
            repositories
                .content()
                .insert_representation(&proxy_representation)
        })?;
    }
    let proxy_composition = golden_a_composition(
        &image_asset,
        &AssetRef {
            asset_id: proxy_asset_id.clone(),
            content_hash: narration_report.content_hash.clone(),
        },
        cue_starts_ms,
        cue_end_ms,
        &pptx_title,
        &pptx_body,
        &pdf_body,
    )?;
    let proxy_project_id = ProjectId::new("project-golden-a-proxy")?;
    let proxy_revision_id =
        match service.handle(HostRequest::ProjectCreate(Box::new(CreateProjectRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: Some(proxy_project_id.clone()),
            name: "黄金 A Proxy 负例".to_owned(),
            goal: VideoGoalSpec::new("仅使用 Proxy 旁白不能进入正式生产"),
            initial_composition: Some(proxy_composition),
            actor: "golden-a".to_owned(),
        }))) {
            HostResponse::ProjectCreated(created) => created.initial_revision.revision_id.clone(),
            HostResponse::Error(error) => return Err(Box::new(error)),
            other => return Err(format!("unexpected proxy project response: {other:?}").into()),
        };
    match service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id: proxy_project_id,
            revision_id: Some(proxy_revision_id),
            fps: Fps::new(30, 1)?,
            fonts: vec![font],
            video_codec: None,
        },
    )) {
        HostResponse::Error(error)
            if error.code == autov_contracts::error::ErrorCode::ValidationFailed
                && error.message.contains("Original or Mezzanine") => {}
        other => {
            return Err(format!(
                "proxy-only narration must be rejected by formal production, got {other:?}"
            )
            .into())
        }
    }
    Ok(())
}

#[test]
fn golden_a_video_source_clip_compiles_and_composites_with_narration(
) -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os("AUTOV_FFMPEG").is_none() || std::env::var_os("AUTOV_FFPROBE").is_none() {
        eprintln!("not_run: golden A video path requires AUTOV_FFMPEG/AUTOV_FFPROBE");
        return Ok(());
    }
    let font_path = PathBuf::from("C:/Windows/Fonts/NotoSansSC-VF.ttf");
    if !font_path.is_file() {
        eprintln!("not_run: Noto Sans SC font is missing");
        return Ok(());
    }
    let workspace = TestDir::new("golden-a-video")?;
    std::env::set_var("AUTOV_WORKER", env!("CARGO_BIN_EXE_autov-worker"));
    let heartbeats = Arc::new(WorkerHeartbeatRegistry::new());
    let worker =
        Arc::new(WorkerProcessClient::from_env()?.with_heartbeat_registry(Arc::clone(&heartbeats)));
    let mut providers = worker_providers_with_image_resolver(
        worker,
        Some(Arc::new(BlobImageResolver::new(
            workspace.path.join(".autov"),
        ))),
    );
    providers.local_import = Some(Arc::new(LocalFileImportProvider::from_env()));
    let providers = Arc::new(providers);
    let service = HostService::new_with_worker_heartbeats(
        workspace.path.clone(),
        WorkspaceId::default_workspace()?,
        1,
        providers,
        heartbeats,
    )
    .with_trusted_approver(Some(std::env::current_exe()?));
    service.recover_on_start()?;
    let trusted = std::env::current_exe()?;
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let image = repo.join("apps/autov-app/tests/fixtures/frame_720p.png");
    let narration = repo.join("experiments/reports/evidence/G05-2027-01-01-harness-narration.wav");
    let video = repo.join("examples/golden-a/insert-720p.mp4");
    let image_report = import_file(&service, &trusted, &image, "video-page-image")?;
    let narration_report = import_file(&service, &trusted, &narration, "video-narration")?;
    let video_report = import_file(&service, &trusted, &video, "source-clip")?;
    if video_report.media_type != "video/mp4" {
        return Err(format!("video import type mismatch: {}", video_report.media_type).into());
    }
    let image_asset = AssetRef {
        asset_id: image_report.asset_id.clone(),
        content_hash: image_report.content_hash.clone(),
    };
    let narration_asset = AssetRef {
        asset_id: narration_report.asset_id.clone(),
        content_hash: narration_report.content_hash.clone(),
    };
    let video_asset = AssetRef {
        asset_id: video_report.asset_id.clone(),
        content_hash: video_report.content_hash.clone(),
    };
    let mut composition = golden_a_composition(
        &image_asset,
        &narration_asset,
        [0, 1867, 3733],
        5733,
        "导入视频片段",
        "视频 SourceClip 以帧对齐方式进入 Production 时间轴。",
        "导入视频与文档页共用同一成片时间轴。",
    )?;
    composition.tracks.push(Track {
        id: TrackId::new("golden-a-video-track")?,
        kind: TrackKind::Overlay,
        z_order: 1,
        muted: false,
        locked: false,
        items: vec![TrackItem {
            id: TrackItemId::new("golden-a-video-clip")?,
            source: TrackItemSource::Asset {
                asset: video_asset.clone(),
            },
            start: RationalTime::new(60, 1, 30)?,
            duration: RationalTime::new(60, 1, 30)?,
            source_range: Some(TimeInterval::new(
                RationalTime::zero(),
                RationalTime::new(60, 1, 30)?,
            )?),
            speed: Default::default(),
        }],
    });
    composition.validate()?;
    let project_id = ProjectId::new("project-golden-a-video")?;
    let (project_id, revision_id) =
        match service.handle(HostRequest::ProjectCreate(Box::new(CreateProjectRequest {
            workspace_id: WorkspaceId::default_workspace()?,
            project_id: Some(project_id.clone()),
            name: "黄金 A 视频片段".to_owned(),
            goal: VideoGoalSpec::new("导入视频片段与旁白在 Production 合成为 16:9 成片"),
            initial_composition: Some(composition),
            actor: "golden-a".to_owned(),
        }))) {
            HostResponse::ProjectCreated(created) => (
                created.project.project_id.clone(),
                created.initial_revision.revision_id.clone(),
            ),
            HostResponse::Error(error) => return Err(Box::new(error)),
            other => return Err(format!("unexpected video project response: {other:?}").into()),
        };
    let font = FontResource {
        family: "Noto Sans SC".to_owned(),
        path: font_path.to_string_lossy().into_owned(),
        sha256: ContentHash::from_bytes(&std::fs::read(&font_path)?),
    };
    let production_plan = match service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id: project_id.clone(),
            revision_id: Some(revision_id.clone()),
            fps: Fps::new(30, 1)?,
            fonts: vec![font.clone()],
            video_codec: None,
        },
    )) {
        HostResponse::Plan(plan) => plan,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => {
            return Err(format!("unexpected video production plan response: {other:?}").into())
        }
    };
    let spec = production_plan
        .contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::MediaCompose { spec } => Some(spec),
            _ => None,
        })
        .ok_or("video production plan must contain a media compose node")?;
    if spec.video_clips.len() != 1 {
        return Err(format!(
            "production plan must compile one video SourceClip, got {}",
            spec.video_clips.len()
        )
        .into());
    }
    let clip = &spec.video_clips[0];
    if clip.content_hash != video_report.content_hash
        || clip.start_frame != 60
        || clip.frame_count != 60
        || clip.source_start_frame != 0
    {
        return Err(format!("unexpected compiled video SourceClip: {clip:?}").into());
    }
    if production_plan
        .contract
        .input_asset_hashes
        .get("video:source-0")
        != Some(&video_report.content_hash)
    {
        return Err("production plan input hashes must include the video SourceClip".into());
    }
    if spec.audio_input.as_ref().map(|audio| &audio.content_hash)
        != Some(&narration_report.content_hash)
    {
        return Err("video production plan must keep the imported narration input".into());
    }
    let started = match service.handle(HostRequest::StartProduction(StartJobRequest {
        plan_id: production_plan.plan_id.clone(),
        actor: "golden-a".to_owned(),
        idempotency_key: "golden-a-video-production".to_owned(),
        grant_ids: Vec::new(),
    })) {
        HostResponse::JobStarted(started) => started.job,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected video production start: {other:?}").into()),
    };
    let job = wait_for_job(&service, &started.job_id)?;
    if job.state != JobState::Succeeded {
        return Err(format!(
            "golden A video production failed: state={:?} reason={:?}",
            job.state, job.terminal_reason
        )
        .into());
    }
    let result = job_result(&service, &job.job_id)?;
    let view = result
        .artifacts
        .first()
        .ok_or("video production produced no artifact")?;
    let probe = probe_video(&service, &view.path, "video-production")?;
    if !probe.has_audio
        || probe.width != Some(1280)
        || probe.height != Some(720)
        || probe.sample_rate != Some(22_050)
    {
        return Err(format!("video production output mismatch: {probe:?}").into());
    }
    let acceptance = acceptance_for(&service, &job.job_id)?;
    if acceptance.technical_status != TechnicalStatus::Passed
        || acceptance.project_id.as_ref() != Some(&project_id)
        || acceptance.revision_id.as_ref() != Some(&revision_id)
    {
        return Err(format!("video production acceptance failed: {acceptance:?}").into());
    }
    let outside_preview = match service.handle(HostRequest::PreviewFrame(PreviewFrameRequest {
        project_id: project_id.clone(),
        revision_id: revision_id.clone(),
        frame_index: 10,
        fps: Fps::new(30, 1)?,
        fonts: vec![font.clone()],
        actor_id: "golden-a".to_owned(),
        request_key: "golden-a-video-preview-outside".to_owned(),
    })) {
        HostResponse::PreviewFrameStarted(started) => started,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected outside-clip preview response: {other:?}").into()),
    };
    let outside_job = wait_for_job(&service, &outside_preview.job.job_id)?;
    if outside_job.state != JobState::Succeeded {
        return Err(format!(
            "preview outside a video SourceClip must still work: state={:?} reason={:?}",
            outside_job.state, outside_job.terminal_reason
        )
        .into());
    }
    let outside_result = job_result(&service, &outside_job.job_id)?;
    let outside_view = outside_result
        .artifacts
        .first()
        .ok_or("outside-clip preview produced no frame")?;
    if &std::fs::read(&outside_view.path)?[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("outside-clip preview must be a real PNG".into());
    }
    let covered_preview = match service.handle(HostRequest::PreviewFrame(PreviewFrameRequest {
        project_id,
        revision_id,
        frame_index: 70,
        fps: Fps::new(30, 1)?,
        fonts: vec![font],
        actor_id: "golden-a".to_owned(),
        request_key: "golden-a-video-preview".to_owned(),
    })) {
        HostResponse::PreviewFrameStarted(started) => started,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected covered preview response: {other:?}").into()),
    };
    let covered_job = wait_for_job(&service, &covered_preview.job.job_id)?;
    if covered_job.state != JobState::Succeeded {
        return Err(format!(
            "preview of a video SourceClip frame must succeed: state={:?} reason={:?}",
            covered_job.state, covered_job.terminal_reason
        )
        .into());
    }
    let covered_result = job_result(&service, &covered_job.job_id)?;
    let covered_view = covered_result
        .artifacts
        .first()
        .ok_or("covered preview produced no frame")?;
    let covered_bytes = std::fs::read(&covered_view.path)?;
    if &covered_bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("covered preview must be a real PNG".into());
    }
    let covered_width = u32::from_be_bytes([
        covered_bytes[16],
        covered_bytes[17],
        covered_bytes[18],
        covered_bytes[19],
    ]);
    let covered_height = u32::from_be_bytes([
        covered_bytes[20],
        covered_bytes[21],
        covered_bytes[22],
        covered_bytes[23],
    ]);
    if (covered_width, covered_height) != (1280, 720) {
        return Err(format!(
            "covered preview must be 1280x720, got {covered_width}x{covered_height}"
        )
        .into());
    }
    if covered_bytes == std::fs::read(&outside_view.path)? {
        return Err("covered video preview must not equal a scene-only preview".into());
    }
    match service.handle(HostRequest::GetPlan {
        plan_id: covered_preview.plan_id.clone(),
    }) {
        HostResponse::Plan(plan) => {
            if plan.contract.purpose != PlanPurpose::Preview
                || !matches!(
                    plan.contract.graph.nodes.as_slice(),
                    [node] if matches!(
                        &node.parameters,
                        NodeParameters::MediaOp {
                            request: MediaOpRequest::Decode { .. }
                        }
                    )
                )
                || plan.contract.input_asset_hashes.get("video:preview-source")
                    != Some(&video_report.content_hash)
            {
                return Err(format!(
                    "covered video preview plan must be a Preview decode of the SourceClip: {}",
                    plan.plan_id
                )
                .into());
            }
        }
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected preview plan response: {other:?}").into()),
    }
    Ok(())
}

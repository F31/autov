use autov_app::service::HostService;
use autov_contracts::api::{HostRequest, HostResponse};
use autov_contracts::capability::{
    FontResource, MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult,
    RenderSpec, RenderedFrames,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{JobId, LeaseId, NodeId, ProjectId, WorkspaceId};
use autov_contracts::job::{AttemptState, Job, JobNodeAttempt, JobState, Lease};
use autov_contracts::plan::ResourceLimits;
use autov_contracts::ports::{
    AttemptContext, CancelToken, MediaComposeProvider, MediaProbeProvider, Providers,
    Scene2DRenderer,
};
use autov_contracts::project::{
    ApplyCommandsRequest, CompositionCommand, CreateProjectRequest, VideoGoalSpec,
};
use autov_contracts::time::Fps;
use autov_core::clock::{Clock, ManualClock};
use autov_core::compiler::ProductionCompileInput;
use autov_core::job::{load_job, recover_expired_leases, run_job, ATTEMPT_LEASE_DURATION_MS};
use autov_core::plan::{create_production_plan, start_job};
use autov_core::project::{apply_commands, create_project};
use autov_core::transaction::within_transaction;
use autov_infra::{FileBlobStore, SqliteUnitOfWork};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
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

struct SuccessRenderer;
impl Scene2DRenderer for SuccessRenderer {
    fn render_frames(
        &self,
        spec: &RenderSpec,
        output_dir: &Path,
        _cancel: &CancelToken,
    ) -> CoreResult<RenderedFrames> {
        Ok(RenderedFrames {
            output_dir: output_dir.to_string_lossy().into_owned(),
            frame_pattern: "frame-%06d.png".to_owned(),
            first_frame: spec.frame_range.first_frame,
            frame_count: spec.frame_range.frame_count,
            width: spec.width,
            height: spec.height,
        })
    }
}

struct BlockingRenderer {
    started: Arc<(Mutex<bool>, Condvar)>,
    release: Arc<(Mutex<bool>, Condvar)>,
}

impl Scene2DRenderer for BlockingRenderer {
    fn render_frames(
        &self,
        spec: &RenderSpec,
        output_dir: &Path,
        _cancel: &CancelToken,
    ) -> CoreResult<RenderedFrames> {
        let (started_lock, started_signal) = &*self.started;
        let mut started = started_lock.lock().expect("started mutex");
        *started = true;
        started_signal.notify_all();
        drop(started);
        let (release_lock, release_signal) = &*self.release;
        let mut released = release_lock.lock().expect("release mutex");
        while !*released {
            released = release_signal.wait(released).expect("release wait");
        }
        Ok(RenderedFrames {
            output_dir: output_dir.to_string_lossy().into_owned(),
            frame_pattern: "frame-%06d.png".to_owned(),
            first_frame: spec.frame_range.first_frame,
            frame_count: spec.frame_range.frame_count,
            width: spec.width,
            height: spec.height,
        })
    }
}

struct SuccessComposer {
    limits: Arc<Mutex<Option<ResourceLimits>>>,
    context: Arc<Mutex<Option<AttemptContext>>>,
}
impl MediaComposeProvider for SuccessComposer {
    fn compose_frames(
        &self,
        request: &MediaComposeRequest,
        _cancel: &CancelToken,
    ) -> CoreResult<MediaComposeResult> {
        std::fs::write(&request.output_path, b"stub mp4 bytes").map_err(|error| {
            CoreError::new(ErrorCode::Io, format!("could not write stub mp4: {error}"))
        })?;
        Ok(MediaComposeResult {
            output_path: request.output_path.clone(),
            media_type: "video/mp4".to_owned(),
            frame_count: request.frame_count,
            width: request.width,
            height: request.height,
            audio_timing: None,
        })
    }

    fn compose_frames_with_limits(
        &self,
        request: &MediaComposeRequest,
        cancel: &CancelToken,
        limits: &ResourceLimits,
        context: &AttemptContext,
    ) -> CoreResult<MediaComposeResult> {
        *self.limits.lock().expect("limits lock") = Some(limits.clone());
        *self.context.lock().expect("context lock") = Some(context.clone());
        self.compose_frames(request, cancel)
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
            "probe is not used by the lease recovery production fixture",
        ))
    }
}

fn providers(
    composer_limits: Arc<Mutex<Option<ResourceLimits>>>,
    composer_context: Arc<Mutex<Option<AttemptContext>>>,
) -> Arc<Providers> {
    Arc::new(Providers {
        renderer: Arc::new(SuccessRenderer),
        media_probe: Arc::new(UnusedProbe),
        media_compose: Arc::new(SuccessComposer {
            limits: composer_limits,
            context: composer_context,
        }),
        source_fetch: None,
        local_import: None,
        media_ops: None,
    })
}

fn workspace_id() -> WorkspaceId {
    WorkspaceId::new("default").expect("workspace id")
}

fn project_id() -> ProjectId {
    ProjectId::new("project-recovery").expect("project id")
}

fn wait_for_success(service: &HostService, job_id: &JobId) -> Job {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let response = service.handle(HostRequest::GetJob {
            job_id: job_id.clone(),
        });
        if let HostResponse::Job(Some(job)) = response {
            if job.state == JobState::Succeeded {
                return job;
            }
            assert!(
                !job.state.is_terminal(),
                "recovered job reached unexpected terminal state {:?}: {}",
                job.state,
                job.terminal_reason.clone().unwrap_or_default()
            );
        }
        assert!(
            Instant::now() < deadline,
            "recovered job did not succeed in time"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn startup_recovery_requeues_after_partial_progress_and_replays_the_same_plan() {
    let dir = TestDir::new("lease-recovery").expect("temp dir");
    let plan_hash;
    let plan_limits;
    let job_id;
    {
        let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
        let created = create_project(
            &mut uow,
            &CreateProjectRequest {
                workspace_id: workspace_id(),
                project_id: Some(project_id()),
                name: "Lease recovery".to_owned(),
                goal: VideoGoalSpec::new("lease recovery"),
                initial_composition: None,
                actor: "test".to_owned(),
            },
            1_000,
        )
        .expect("project");
        let commands: Vec<CompositionCommand> =
            serde_json::from_str(include_str!("../../../examples/m0-demo-commands.json"))
                .expect("demo commands");
        apply_commands(
            &mut uow,
            &ApplyCommandsRequest {
                project_id: project_id(),
                base_revision_id: created.initial_revision.revision_id.clone(),
                idempotency_key: "demo".to_owned(),
                commands,
                actor: "test".to_owned(),
            },
            1_100,
        )
        .expect("apply commands");
        let blobs = FileBlobStore::open(dir.path.join(".autov")).expect("blobs");
        let plan = create_production_plan(
            &mut uow,
            &blobs,
            &project_id(),
            None,
            &ProductionCompileInput {
                fps: Fps::new(30, 1).expect("fps"),
                fonts: vec![FontResource {
                    family: "Test Sans".to_owned(),
                    path: "C:/fixtures/TestSans.ttf".to_owned(),
                    sha256: ContentHash::from_bytes(b"test-font"),
                }],
                video_codec: None,

                audio_sample_rate: None,
            },
        )
        .expect("production plan");
        plan_hash = plan.canonical_plan_hash.clone();
        plan_limits = plan.contract.resource_limits.clone();
        let started = start_job(
            &mut uow,
            &plan.plan_id,
            "test",
            "lease-recovery",
            &[],
            2_000,
        )
        .expect("start");
        job_id = started.job.job_id.clone();

        // Persist the state a crashed in-process runner would leave behind:
        // render node succeeded, encode node running with an expired lease.
        let mut job = load_job(&mut uow, &job_id).expect("job");
        let expected = job.aggregate_version;
        job.transition(JobState::Running).expect("running");
        job.progress.completed_nodes = 1;
        job.updated_at_ms = 3_000;
        let updated = within_transaction(&mut uow, |repositories| {
            repositories.jobs().update_job_cas(&job, expected)
        })
        .expect("job cas");
        assert!(updated);
        let render_node = NodeId::new("n1-render").expect("render node");
        let encode_node = NodeId::new("n2-encode").expect("encode node");
        within_transaction(&mut uow, |repositories| {
            repositories.jobs().insert_attempt(&JobNodeAttempt {
                job_id: job_id.clone(),
                plan_node_id: render_node.clone(),
                attempt_no: 1,
                state: AttemptState::Succeeded,
                lease_epoch: 1,
                lease_ref: Some(LeaseId::new("lease-render-1").expect("id")),
                checkpoint_ref: None,
                result_refs: Vec::new(),
                error: None,
                started_at_ms: Some(2_100),
                ended_at_ms: Some(2_900),
            })?;
            repositories.jobs().insert_attempt(&JobNodeAttempt {
                job_id: job_id.clone(),
                plan_node_id: encode_node.clone(),
                attempt_no: 1,
                state: AttemptState::Running,
                lease_epoch: 1,
                lease_ref: Some(LeaseId::new("lease-encode-1").expect("id")),
                checkpoint_ref: None,
                result_refs: Vec::new(),
                error: None,
                started_at_ms: Some(3_000),
                ended_at_ms: None,
            })?;
            repositories.jobs().insert_lease(&Lease {
                lease_id: LeaseId::new("lease-encode-1").expect("id"),
                job_id: job_id.clone(),
                plan_node_id: encode_node,
                attempt_no: 1,
                lease_epoch: 1,
                expires_at_ms: 4_000,
            })?;
            Ok(())
        })
        .expect("crash fixture");
    }

    let composer_limits = Arc::new(Mutex::new(None));
    let composer_context = Arc::new(Mutex::new(None));
    let service = HostService::new(
        dir.path.clone(),
        workspace_id(),
        1,
        providers(Arc::clone(&composer_limits), Arc::clone(&composer_context)),
    );
    let report = service.recover_on_start().expect("recovery");
    assert!(report.expired_leases >= 1);
    assert!(report.requeued_job_ids.contains(&job_id));

    let job = wait_for_success(&service, &job_id);
    assert_eq!(job.state, JobState::Succeeded);
    assert_eq!(job.plan_hash, plan_hash);
    assert_eq!(job.progress.completed_nodes, 2);
    assert_eq!(
        composer_limits
            .lock()
            .expect("limits lock")
            .as_ref()
            .expect("composer limits were observed"),
        &plan_limits
    );

    let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
    let encode_old = within_transaction(&mut uow, |repositories| {
        repositories
            .jobs()
            .get_attempt(&job_id, &NodeId::new("n2-encode").expect("encode node"), 1)
    })
    .expect("attempt read")
    .expect("old encode attempt");
    assert_eq!(encode_old.state, AttemptState::Failed);
    assert_eq!(
        encode_old.error.as_ref().map(|error| error.code),
        Some(ErrorCode::LeaseExpired)
    );
    let render_latest = within_transaction(&mut uow, |repositories| {
        repositories
            .jobs()
            .latest_attempt(&job_id, &NodeId::new("n1-render").expect("render node"))
    })
    .expect("attempt read")
    .expect("latest render attempt");
    assert_eq!(render_latest.state, AttemptState::Succeeded);
    assert!(render_latest.attempt_no >= 2);
    let encode_latest = within_transaction(&mut uow, |repositories| {
        repositories
            .jobs()
            .latest_attempt(&job_id, &NodeId::new("n2-encode").expect("encode node"))
    })
    .expect("attempt read")
    .expect("latest encode attempt");
    assert_eq!(encode_latest.state, AttemptState::Succeeded);

    let encode_node = NodeId::new("n2-encode").expect("encode node");
    let encode_lease = within_transaction(&mut uow, |repositories| {
        repositories.jobs().latest_lease(&job_id, &encode_node)
    })
    .expect("lease read")
    .expect("encode lease");
    let observed_context = composer_context
        .lock()
        .expect("context lock")
        .clone()
        .expect("composer context was observed");
    assert_eq!(observed_context.job_id, job_id);
    assert_eq!(observed_context.node_id, encode_node);
    assert_eq!(observed_context.attempt_no, encode_lease.attempt_no);
    assert_eq!(observed_context.lease_epoch, encode_lease.lease_epoch);
    assert_eq!(observed_context.lease_id, encode_lease.lease_id);
}

#[test]
fn late_render_result_is_fenced_after_an_expired_lease_is_recovered() {
    let dir = TestDir::new("late-result").expect("temp dir");
    let job_id;
    {
        let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
        let created = create_project(
            &mut uow,
            &CreateProjectRequest {
                workspace_id: workspace_id(),
                project_id: Some(project_id()),
                name: "Late result".to_owned(),
                goal: VideoGoalSpec::new("late result"),
                initial_composition: None,
                actor: "test".to_owned(),
            },
            1_000,
        )
        .expect("project");
        let commands: Vec<CompositionCommand> =
            serde_json::from_str(include_str!("../../../examples/m0-demo-commands.json"))
                .expect("demo commands");
        apply_commands(
            &mut uow,
            &ApplyCommandsRequest {
                project_id: project_id(),
                base_revision_id: created.initial_revision.revision_id.clone(),
                idempotency_key: "late-result".to_owned(),
                commands,
                actor: "test".to_owned(),
            },
            1_100,
        )
        .expect("apply commands");
        let blobs = FileBlobStore::open(dir.path.join(".autov")).expect("blobs");
        let plan = create_production_plan(
            &mut uow,
            &blobs,
            &project_id(),
            None,
            &ProductionCompileInput {
                fps: Fps::new(30, 1).expect("fps"),
                fonts: vec![FontResource {
                    family: "Test Sans".to_owned(),
                    path: "C:/fixtures/TestSans.ttf".to_owned(),
                    sha256: ContentHash::from_bytes(b"late-result-font"),
                }],
                video_codec: None,

                audio_sample_rate: None,
            },
        )
        .expect("production plan");
        let started =
            start_job(&mut uow, &plan.plan_id, "test", "late-result", &[], 2_000).expect("start");
        job_id = started.job.job_id.clone();
    }

    let clock = Arc::new(ManualClock::new(2_000));
    let renderer_started = Arc::new((Mutex::new(false), Condvar::new()));
    let renderer_release = Arc::new((Mutex::new(false), Condvar::new()));
    let providers = Arc::new(Providers {
        renderer: Arc::new(BlockingRenderer {
            started: Arc::clone(&renderer_started),
            release: Arc::clone(&renderer_release),
        }),
        media_probe: Arc::new(UnusedProbe),
        media_compose: Arc::new(SuccessComposer {
            limits: Arc::new(Mutex::new(None)),
            context: Arc::new(Mutex::new(None)),
        }),
        source_fetch: None,
        local_import: None,
        media_ops: None,
    });
    let thread_job = job_id.clone();
    let thread_clock = Arc::clone(&clock);
    let thread_providers = Arc::clone(&providers);
    let database = dir.database();
    let workspace = dir.path.clone();
    let runner = std::thread::spawn(move || -> CoreResult<Job> {
        let mut uow = SqliteUnitOfWork::open(database)?;
        let mut blobs = FileBlobStore::open(workspace.join(".autov"))?;
        run_job(
            &mut uow,
            &thread_providers,
            &mut blobs,
            thread_clock.as_ref(),
            &thread_job,
            &CancelToken::new(),
        )
    });

    let (started_lock, started_signal) = &*renderer_started;
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut started = started_lock.lock().expect("started mutex");
    while !*started {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "renderer did not start in time");
        let (guard, _) = started_signal
            .wait_timeout(started, remaining)
            .expect("started wait");
        started = guard;
    }
    drop(started);

    clock.set(2_000 + ATTEMPT_LEASE_DURATION_MS + 1);
    let mut recovery = SqliteUnitOfWork::open(dir.database()).expect("recovery sqlite");
    let report = recover_expired_leases(&mut recovery, clock.now_ms()).expect("recovery");
    assert!(report.expired_leases >= 1);
    assert!(report.requeued_job_ids.contains(&job_id));

    let (release_lock, release_signal) = &*renderer_release;
    *release_lock.lock().expect("release mutex") = true;
    release_signal.notify_all();

    let error = runner
        .join()
        .expect("runner thread")
        .expect_err("a late render result must be fenced");
    assert_eq!(error.code, ErrorCode::LeaseExpired);

    let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
    let render_node = NodeId::new("n1-render").expect("render node");
    let attempt = within_transaction(&mut uow, |repositories| {
        repositories.jobs().latest_attempt(&job_id, &render_node)
    })
    .expect("attempt read")
    .expect("render attempt");
    assert_eq!(attempt.state, AttemptState::Failed);
    assert_eq!(
        attempt.error.as_ref().map(|error| error.code),
        Some(ErrorCode::LeaseExpired)
    );
    assert_eq!(
        load_job(&mut uow, &job_id).expect("job").state,
        JobState::Queued
    );
}

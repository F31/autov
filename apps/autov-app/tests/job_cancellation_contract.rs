use autov_app::clock::SystemClock;
use autov_app::service::HostService;
use autov_app::worker_heartbeat::WorkerHeartbeatRegistry;
use autov_contracts::api::{HostRequest, HostResponse, StartJobRequest};
use autov_contracts::capability::{
    FileSource, MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult,
    RenderSpec, RenderedFrames,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{JobId, NodeId, WorkspaceId};
use autov_contracts::job::{AttemptState, CancelOutcome, Job, JobState};
use autov_contracts::ports::{
    AttemptContext, CancelToken, MediaComposeProvider, MediaProbeProvider, Providers,
    Scene2DRenderer,
};
use autov_core::clock::Clock;
use autov_core::compiler::compile_probe;
use autov_core::job::{cancel_job, run_job};
use autov_core::plan::{create_plan, start_job};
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

#[derive(Clone, Copy)]
enum ProbeAfterCancel {
    ReturnCancelled,
    ReturnSuccess,
}

struct BlockingProbe {
    started: Arc<(Mutex<bool>, Condvar)>,
    after_cancel: ProbeAfterCancel,
}

impl MediaProbeProvider for BlockingProbe {
    fn probe(
        &self,
        _request: &MediaProbeRequest,
        cancel: &CancelToken,
    ) -> CoreResult<MediaProbeResult> {
        let (lock, condition) = &*self.started;
        *lock.lock().expect("started lock") = true;
        condition.notify_all();
        let deadline = Instant::now() + Duration::from_secs(20);
        while !cancel.is_cancelled() {
            if Instant::now() >= deadline {
                return Err(CoreError::new(
                    ErrorCode::WorkerFailed,
                    "test probe timed out waiting for cancellation",
                ));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        match self.after_cancel {
            ProbeAfterCancel::ReturnCancelled => Err(CoreError::new(
                ErrorCode::Cancelled,
                "test probe was cancelled",
            )),
            ProbeAfterCancel::ReturnSuccess => Ok(MediaProbeResult {
                has_video: false,
                has_audio: false,
                duration_ms: 0,
                width: None,
                height: None,
                frame_rate: None,
                video_codec: None,
                audio_codec: None,
                sample_rate: None,
                avg_frame_rate: None,
                video_time_base: None,
                audio_time_base: None,
                video_keyframe_pts: Vec::new(),
                video_keyframe_pts_truncated: false,
                video_pts: Vec::new(),
                video_pts_truncated: false,
                nominal_frame_rate: None,
                frame_rate_is_variable: false,
            }),
        }
    }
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
            "renderer not used by this probe test",
        ))
    }
}

struct ImmediateProbe;
impl MediaProbeProvider for ImmediateProbe {
    fn probe(
        &self,
        _request: &MediaProbeRequest,
        _cancel: &CancelToken,
    ) -> CoreResult<MediaProbeResult> {
        Ok(MediaProbeResult {
            has_video: false,
            has_audio: false,
            duration_ms: 0,
            width: None,
            height: None,
            frame_rate: None,
            video_codec: None,
            audio_codec: None,
            sample_rate: None,
            avg_frame_rate: None,
            video_time_base: None,
            audio_time_base: None,
            video_keyframe_pts: Vec::new(),
            video_keyframe_pts_truncated: false,
            video_pts: Vec::new(),
            video_pts_truncated: false,
            nominal_frame_rate: None,
            frame_rate_is_variable: false,
        })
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
            "composer not used by this probe test",
        ))
    }
}

fn providers(started: Arc<(Mutex<bool>, Condvar)>, after_cancel: ProbeAfterCancel) -> Providers {
    Providers {
        renderer: Arc::new(UnusedRenderer),
        media_probe: Arc::new(BlockingProbe {
            started,
            after_cancel,
        }),
        media_compose: Arc::new(UnusedComposer),
        media_ops: None,
        source_fetch: None,
        local_import: None,
    }
}

fn workspace_id() -> WorkspaceId {
    WorkspaceId::new("default").expect("workspace id")
}

fn source() -> FileSource {
    FileSource {
        path: "source.mp4".to_owned(),
        content_hash: ContentHash::from_bytes(b"source"),
        byte_len: 6,
    }
}

fn wait_until_started(started: &Arc<(Mutex<bool>, Condvar)>) -> bool {
    let (lock, condition) = &**started;
    let guard = lock.lock().expect("started lock");
    let (guard, _) = condition
        .wait_timeout_while(guard, Duration::from_secs(10), |started| !*started)
        .expect("wait for provider start");
    *guard
}

fn wait_until_cancelled(service: &HostService, job_id: &JobId) -> Job {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let response = service.handle(HostRequest::GetJob {
            job_id: job_id.clone(),
        });
        if let HostResponse::Job(Some(job)) = response {
            if job.state == JobState::Cancelled {
                return job;
            }
        }
        assert!(
            Instant::now() < deadline,
            "job {job_id} did not reach cancelled in time"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn run_job_honors_provider_cancellation_and_records_cancelled_attempt() {
    let dir = TestDir::new("cancel-direct").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
    let plan = create_plan(
        &mut uow,
        compile_probe(&workspace_id(), &source()).expect("probe plan"),
    )
    .expect("plan");
    let started =
        start_job(&mut uow, &plan.plan_id, "test", "cancel-direct", &[], 1_000).expect("start job");
    let job_id = started.job.job_id.clone();
    let job_started = Arc::new((Mutex::new(false), Condvar::new()));
    let providers = providers(job_started.clone(), ProbeAfterCancel::ReturnCancelled);
    let cancel = CancelToken::new();
    let cancel_thread = cancel.clone();
    let root = dir.path.clone();
    let job_id_thread = job_id.clone();
    let handle = std::thread::spawn(move || -> CoreResult<Job> {
        let mut thread_uow = SqliteUnitOfWork::open(root.join(".autov").join("autov.db"))?;
        let mut blobs = FileBlobStore::open(root.join(".autov"))?;
        run_job(
            &mut thread_uow,
            &providers,
            &mut blobs,
            &SystemClock,
            &job_id_thread,
            &cancel_thread,
        )
    });
    assert!(wait_until_started(&job_started), "probe did not start");
    assert_eq!(
        cancel_job(&mut uow, &job_id, SystemClock.now_ms()).expect("cancel"),
        CancelOutcome::Requested
    );
    cancel.cancel();
    let job = handle.join().expect("job thread").expect("job result");
    assert_eq!(job.state, JobState::Cancelled);
    assert!(job.cancel_requested);
    let attempt = within_transaction(&mut uow, |repositories| {
        repositories
            .jobs()
            .latest_attempt(&job_id, &NodeId::new("probe-1").expect("node id"))
    })
    .expect("attempt read")
    .expect("attempt");
    assert_eq!(attempt.state, AttemptState::Cancelled);
    assert!(attempt.result_refs.is_empty());
}

#[test]
fn service_cancel_signal_prevents_final_commit_race() {
    let dir = TestDir::new("cancel-service").expect("temp dir");
    {
        let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
        create_plan(
            &mut uow,
            compile_probe(&workspace_id(), &source()).expect("probe plan"),
        )
        .expect("plan");
    }
    let plan = {
        let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
        create_plan(
            &mut uow,
            compile_probe(&workspace_id(), &source()).expect("probe contract"),
        )
        .expect("plan")
    };

    let job_started = Arc::new((Mutex::new(false), Condvar::new()));
    let worker_heartbeats = Arc::new(WorkerHeartbeatRegistry::new());
    let service = HostService::new_with_worker_heartbeats(
        dir.path.clone(),
        workspace_id(),
        1,
        Arc::new(providers(
            job_started.clone(),
            ProbeAfterCancel::ReturnSuccess,
        )),
        Arc::clone(&worker_heartbeats),
    );
    let response = service.handle(HostRequest::StartJob(StartJobRequest {
        plan_id: plan.plan_id.clone(),
        actor: "test".to_owned(),
        idempotency_key: "cancel-service".to_owned(),
        grant_ids: Vec::new(),
    }));
    let HostResponse::JobStarted(started) = response else {
        panic!("unexpected start response: {response:?}");
    };
    assert!(wait_until_started(&job_started), "probe did not start");
    let cancel_response = service.handle(HostRequest::CancelJob {
        job_id: started.job.job_id.clone(),
    });
    assert!(matches!(
        cancel_response,
        HostResponse::Cancel(CancelOutcome::Requested)
    ));
    let job = wait_until_cancelled(&service, &started.job.job_id);
    assert_eq!(job.state, JobState::Cancelled);
    let result = service.handle(HostRequest::GetJobResult {
        job_id: started.job.job_id.clone(),
    });
    let HostResponse::JobResult(result) = result else {
        panic!("unexpected result response: {result:?}");
    };
    assert!(result.artifacts.is_empty());
    let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
    let attempt = within_transaction(&mut uow, |repositories| {
        repositories.jobs().latest_attempt(
            &started.job.job_id,
            &NodeId::new("probe-1").expect("node id"),
        )
    })
    .expect("attempt read")
    .expect("attempt");
    assert_eq!(attempt.state, AttemptState::Cancelled);
}

#[test]
fn committed_job_is_terminal_and_late_cancel_is_already_terminal() {
    let dir = TestDir::new("cancel-after-commit").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
    let plan = create_plan(
        &mut uow,
        compile_probe(&workspace_id(), &source()).expect("probe plan"),
    )
    .expect("plan");
    let started = start_job(
        &mut uow,
        &plan.plan_id,
        "test",
        "success-before-cancel",
        &[],
        1_000,
    )
    .expect("start");
    let job_id = started.job.job_id.clone();
    let immediate_providers = Providers {
        renderer: Arc::new(UnusedRenderer),
        media_probe: Arc::new(ImmediateProbe),
        media_compose: Arc::new(UnusedComposer),
        media_ops: None,
        source_fetch: None,
        local_import: None,
    };
    let cancel = CancelToken::new();
    let mut blobs = FileBlobStore::open(dir.path.join(".autov")).expect("blobs");
    let job = run_job(
        &mut uow,
        &immediate_providers,
        &mut blobs,
        &SystemClock,
        &job_id,
        &cancel,
    )
    .expect("job");
    assert_eq!(job.state, JobState::Succeeded);
    assert_eq!(
        cancel_job(&mut uow, &job_id, SystemClock.now_ms()).expect("late cancel"),
        CancelOutcome::AlreadyTerminal
    );
    let after = autov_core::job::get_job(&mut uow, &job_id)
        .expect("read")
        .expect("job");
    assert_eq!(after.state, JobState::Succeeded);
}

#[test]
fn heartbeat_renews_only_the_active_owned_attempt_lease() {
    let dir = TestDir::new("heartbeat").expect("temp dir");
    let plan = {
        let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
        create_plan(
            &mut uow,
            compile_probe(&workspace_id(), &source()).expect("probe plan"),
        )
        .expect("plan")
    };
    let job_started = Arc::new((Mutex::new(false), Condvar::new()));
    let worker_heartbeats = Arc::new(WorkerHeartbeatRegistry::new());
    let service = HostService::new_with_worker_heartbeats(
        dir.path.clone(),
        workspace_id(),
        1,
        Arc::new(providers(
            job_started.clone(),
            ProbeAfterCancel::ReturnSuccess,
        )),
        Arc::clone(&worker_heartbeats),
    );
    let response = service.handle(HostRequest::StartJob(StartJobRequest {
        plan_id: plan.plan_id,
        actor: "test".to_owned(),
        idempotency_key: "heartbeat".to_owned(),
        grant_ids: Vec::new(),
    }));
    let HostResponse::JobStarted(started) = response else {
        panic!("unexpected start response: {response:?}");
    };
    assert!(wait_until_started(&job_started), "probe did not start");
    let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
    let node_id = NodeId::new("probe-1").expect("node id");
    let before = within_transaction(&mut uow, |repositories| {
        repositories
            .jobs()
            .latest_lease(&started.job.job_id, &node_id)
    })
    .expect("lease read")
    .expect("active lease");
    std::thread::sleep(Duration::from_millis(50));
    assert!(service.heartbeat_active_leases().expect("heartbeat") >= 1);
    let after = within_transaction(&mut uow, |repositories| {
        repositories
            .jobs()
            .latest_lease(&started.job.job_id, &node_id)
    })
    .expect("lease read")
    .expect("renewed lease");
    assert_eq!(after.lease_id, before.lease_id);
    assert_eq!(after.lease_epoch, before.lease_epoch);
    assert!(after.expires_at_ms > before.expires_at_ms);

    let lease_context = AttemptContext {
        job_id: started.job.job_id.clone(),
        node_id: node_id.clone(),
        attempt_no: after.attempt_no,
        lease_epoch: after.lease_epoch,
        lease_id: after.lease_id.clone(),
    };
    worker_heartbeats.record_heartbeat_at(&lease_context, Instant::now() - Duration::from_secs(30));
    assert_eq!(
        service
            .heartbeat_active_leases()
            .expect("stale heartbeat must not renew"),
        0
    );
    let stale = within_transaction(&mut uow, |repositories| {
        repositories
            .jobs()
            .latest_lease(&started.job.job_id, &node_id)
    })
    .expect("lease read")
    .expect("stale lease");
    assert_eq!(stale.expires_at_ms, after.expires_at_ms);

    worker_heartbeats.record_heartbeat(&lease_context);
    std::thread::sleep(Duration::from_millis(10));
    assert!(service.heartbeat_active_leases().expect("fresh heartbeat") >= 1);
    let fresh = within_transaction(&mut uow, |repositories| {
        repositories
            .jobs()
            .latest_lease(&started.job.job_id, &node_id)
    })
    .expect("lease read")
    .expect("fresh lease");
    assert!(fresh.expires_at_ms > stale.expires_at_ms);

    let cancel_response = service.handle(HostRequest::CancelJob {
        job_id: started.job.job_id.clone(),
    });
    assert!(matches!(
        cancel_response,
        HostResponse::Cancel(CancelOutcome::Requested)
    ));
    let cancelled = wait_until_cancelled(&service, &started.job.job_id);
    assert_eq!(cancelled.state, JobState::Cancelled);
}

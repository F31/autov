use autov_app::service::{HostService, JOB_QUEUED_CONSUMER};
use autov_contracts::api::{HostRequest, HostResponse, ReadEventsRequest};
use autov_contracts::capability::{
    FileSource, MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult,
    RenderSpec, RenderedFrames,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::events::{EventCursor, EventEnvelope};
use autov_contracts::ids::{JobId, WorkspaceId};
use autov_contracts::job::{Job, JobState};
use autov_contracts::ports::{
    CancelToken, MediaComposeProvider, MediaProbeProvider, Providers, Scene2DRenderer,
};
use autov_core::compiler::compile_probe;
use autov_core::job::get_job;
use autov_core::plan::{create_plan, start_job};
use autov_core::transaction::within_transaction;
use autov_infra::SqliteUnitOfWork;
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
            "renderer not used by outbox test",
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
            "composer not used by outbox test",
        ))
    }
}

fn providers() -> Arc<Providers> {
    Arc::new(Providers {
        renderer: Arc::new(UnusedRenderer),
        media_probe: Arc::new(ImmediateProbe),
        media_compose: Arc::new(UnusedComposer),
        media_ops: None,
        source_fetch: None,
        local_import: None,
    })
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

fn pending_event_ids(uow: &mut SqliteUnitOfWork) -> CoreResult<Vec<String>> {
    within_transaction(uow, |repositories| {
        Ok(repositories
            .outbox()
            .list_pending_events(16)?
            .into_iter()
            .map(|event| event.event_id)
            .collect())
    })
}

fn pending_events(uow: &mut SqliteUnitOfWork) -> CoreResult<Vec<EventEnvelope>> {
    within_transaction(uow, |repositories| {
        repositories.outbox().list_pending_events(16)
    })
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
                "job reached unexpected terminal state {:?}",
                job.state
            );
        }
        assert!(
            Instant::now() < deadline,
            "outbox-delivered job did not succeed in time"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn outbox_delivery_spawns_once_and_skips_consumed_event_ids() {
    let dir = TestDir::new("outbox-delivery").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
    let plan = create_plan(
        &mut uow,
        compile_probe(&workspace_id(), &source()).expect("probe plan"),
    )
    .expect("plan");
    let dedupe_job = start_job(
        &mut uow,
        &plan.plan_id,
        "test",
        "dedupe-consumer",
        &[],
        1_000,
    )
    .expect("dedupe job")
    .job;
    let dedupe_events = pending_event_ids(&mut uow).expect("events");
    assert_eq!(dedupe_events.len(), 1);
    let consumed = within_transaction(&mut uow, |repositories| {
        repositories
            .outbox()
            .record_event_consumed(&dedupe_events[0], JOB_QUEUED_CONSUMER, 1_100)
    })
    .expect("record delivery");
    assert!(consumed);

    let service = HostService::new(dir.path.clone(), workspace_id(), 1, providers());
    assert_eq!(service.dispatch_pending_events(16).expect("dispatch"), 1);
    assert_eq!(
        get_job(&mut uow, &dedupe_job.job_id)
            .expect("read")
            .expect("job")
            .state,
        JobState::Queued,
        "a consumed event must not spawn the job again"
    );
    assert!(pending_event_ids(&mut uow).expect("events").is_empty());

    let delivered_job = start_job(&mut uow, &plan.plan_id, "test", "deliver-me", &[], 1_200)
        .expect("delivery job")
        .job;
    let delivered_events = pending_event_ids(&mut uow).expect("events");
    assert_eq!(delivered_events.len(), 1);
    assert_eq!(service.dispatch_pending_events(16).expect("dispatch"), 1);
    let succeeded = wait_for_success(&service, &delivered_job.job_id);
    assert_eq!(succeeded.state, JobState::Succeeded);
    assert!(within_transaction(&mut uow, |repositories| {
        repositories
            .outbox()
            .was_event_consumed(&delivered_events[0], JOB_QUEUED_CONSUMER)
    })
    .expect("delivery read"));
    assert!(pending_event_ids(&mut uow).expect("events").is_empty());
    assert_eq!(
        get_job(&mut uow, &dedupe_job.job_id)
            .expect("read")
            .expect("job")
            .state,
        JobState::Queued,
        "the earlier deduplicated job must remain independent"
    );
}

#[test]
fn event_reads_page_by_cursor_and_fall_back_to_a_full_snapshot(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("event-cursor")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let plan = create_plan(
        &mut uow,
        compile_probe(&workspace_id(), &source()).expect("probe plan"),
    )?;
    for index in 1..=3_u64 {
        start_job(
            &mut uow,
            &plan.plan_id,
            "test",
            &format!("cursor-job-{index}"),
            &[],
            i64::try_from(index * 1_000)?,
        )?;
    }
    let events = pending_events(&mut uow)?;
    assert_eq!(events.len(), 3);
    let first = EventCursor {
        occurred_at_ms: events[0].occurred_at_ms,
        event_id: events[0].event_id.clone(),
    };
    let second = EventCursor {
        occurred_at_ms: events[1].occurred_at_ms,
        event_id: events[1].event_id.clone(),
    };
    let latest = EventCursor {
        occurred_at_ms: events[2].occurred_at_ms,
        event_id: events[2].event_id.clone(),
    };
    let service = HostService::new(dir.path.clone(), workspace_id(), 1, providers());

    let snapshot = match service.handle(HostRequest::ReadEvents(ReadEventsRequest {
        cursor: None,
        limit: Some(2),
    })) {
        HostResponse::EventPage(page) => page,
        other => panic!("unexpected event page response: {other:?}"),
    };
    assert!(snapshot.snapshot_required);
    assert!(snapshot.events.is_empty());
    assert!(snapshot.snapshot_reason.is_some());
    assert_eq!(snapshot.next_cursor, Some(latest.clone()));

    let first_page = match service.handle(HostRequest::ReadEvents(ReadEventsRequest {
        cursor: Some(first.clone()),
        limit: Some(1),
    })) {
        HostResponse::EventPage(page) => page,
        other => panic!("unexpected event page response: {other:?}"),
    };
    assert!(!first_page.snapshot_required);
    assert_eq!(first_page.events.len(), 1);
    assert_eq!(first_page.events[0].event_id, events[1].event_id);
    assert_eq!(first_page.next_cursor, Some(second.clone()));

    let second_page = match service.handle(HostRequest::ReadEvents(ReadEventsRequest {
        cursor: Some(second.clone()),
        limit: Some(2),
    })) {
        HostResponse::EventPage(page) => page,
        other => panic!("unexpected event page response: {other:?}"),
    };
    assert!(!second_page.snapshot_required);
    assert_eq!(second_page.events.len(), 1);
    assert_eq!(second_page.events[0].event_id, events[2].event_id);
    assert_eq!(second_page.next_cursor, Some(latest.clone()));

    let tail = match service.handle(HostRequest::ReadEvents(ReadEventsRequest {
        cursor: Some(latest.clone()),
        limit: None,
    })) {
        HostResponse::EventPage(page) => page,
        other => panic!("unexpected event page response: {other:?}"),
    };
    assert!(!tail.snapshot_required);
    assert!(tail.events.is_empty());
    assert_eq!(tail.next_cursor, Some(latest.clone()));

    let mismatched = EventCursor {
        occurred_at_ms: first.occurred_at_ms + 1,
        event_id: first.event_id.clone(),
    };
    let mismatch = match service.handle(HostRequest::ReadEvents(ReadEventsRequest {
        cursor: Some(mismatched),
        limit: None,
    })) {
        HostResponse::EventPage(page) => page,
        other => panic!("unexpected event page response: {other:?}"),
    };
    assert!(mismatch.snapshot_required);
    assert_eq!(mismatch.next_cursor, Some(latest.clone()));

    drop(uow);
    let connection = rusqlite::Connection::open(dir.database())?;
    connection.execute(
        "DELETE FROM event_outbox WHERE event_id = ?1",
        rusqlite::params![first.event_id.as_str()],
    )?;
    let expired = match service.handle(HostRequest::ReadEvents(ReadEventsRequest {
        cursor: Some(first),
        limit: None,
    })) {
        HostResponse::EventPage(page) => page,
        other => panic!("unexpected event page response: {other:?}"),
    };
    assert!(expired.snapshot_required);
    assert!(expired.events.is_empty());
    assert!(expired.snapshot_reason.is_some());
    assert_eq!(expired.next_cursor, Some(latest));
    Ok(())
}

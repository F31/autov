use autov_app::worker_heartbeat::WorkerHeartbeatRegistry;
use autov_app::worker_proxy::{worker_providers, WorkerProcessClient};
use autov_contracts::capability::{FileSource, MediaComposeRequest, MediaProbeRequest};
use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{JobId, LeaseId, NodeId};
use autov_contracts::media_concat::MediaConcatRequest;
use autov_contracts::media_cut::{MediaCutMode, MediaCutRequest};
use autov_contracts::media_decode::MediaDecodeRequest;
use autov_contracts::media_ops::{MediaOpRequest, MediaOpResult};
use autov_contracts::media_overlay::MediaOverlayRequest;
use autov_contracts::media_subtitle::{MediaSubtitleCue, MediaSubtitleRequest};
use autov_contracts::media_transition::{MediaTransitionKind, MediaTransitionRequest};
use autov_contracts::plan::ResourceLimits;
use autov_contracts::ports::{AttemptContext, CancelToken};
use autov_contracts::time::{Fps, RationalTime, TimeInterval};
use autov_kernel::{process_is_running, wait_for_process_exit};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path =
            std::env::temp_dir().join(format!("autov-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&path)?;
        Ok(Self { path })
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn probe_request() -> MediaProbeRequest {
    MediaProbeRequest {
        source: FileSource {
            path: "fixture.mp4".to_owned(),
            content_hash: ContentHash::from_bytes(b"worker fixture"),
            byte_len: 14,
        },
    }
}

fn compose_request() -> MediaComposeRequest {
    MediaComposeRequest {
        frames_dir: "staging/frames".to_owned(),
        frame_pattern: "frame_%06d.png".to_owned(),
        first_frame: 0,
        frame_count: 1,
        fps: Fps::new(30, 1).expect("fps"),
        width: 64,
        height: 64,
        output_path: "staging/output.mp4".to_owned(),
        video_codec: "libopenh264".to_owned(),

        mux_timing: None,

        audio_input_path: None,

        audio_gain_db: None,

        audio_mix_inputs: Vec::new(),

        audio_fade_in_samples: None,

        audio_fade_out_samples: None,

        audio_loudness_target_lufs: None,

        audio_true_peak_db: None,

        audio_lra_lu: None,
        video_inputs: Vec::new(),
    }
}

fn ffmpeg_configured() -> bool {
    std::env::var_os("AUTOV_FFMPEG").is_some() && std::env::var_os("AUTOV_FFPROBE").is_some()
}

fn prepare_frames(frames_dir: &Path, frame_count: u64) -> PathBuf {
    std::fs::create_dir_all(frames_dir).expect("frames dir");
    let template = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frame_720p.png");
    for index in 0..frame_count {
        std::fs::copy(&template, frames_dir.join(format!("frame_{index:06}.png")))
            .expect("copy frame");
    }
    frames_dir.to_path_buf()
}

fn compose_720p_request(
    frames_dir: &Path,
    staging_dir: &Path,
    frame_count: u64,
) -> MediaComposeRequest {
    std::fs::create_dir_all(staging_dir).expect("staging dir");
    MediaComposeRequest {
        frames_dir: frames_dir.to_string_lossy().into_owned(),
        frame_pattern: "frame_%06d.png".to_owned(),
        first_frame: 0,
        frame_count,
        fps: Fps::new(30, 1).expect("fps"),
        width: 1280,
        height: 720,
        output_path: staging_dir
            .join("output.mp4")
            .to_string_lossy()
            .into_owned(),
        video_codec: "libopenh264".to_owned(),

        mux_timing: None,

        audio_input_path: None,

        audio_gain_db: None,

        audio_mix_inputs: Vec::new(),

        audio_fade_in_samples: None,

        audio_fade_out_samples: None,

        audio_loudness_target_lufs: None,

        audio_true_peak_db: None,

        audio_lra_lu: None,
        video_inputs: Vec::new(),
    }
}

fn tree_test_limits() -> ResourceLimits {
    ResourceLimits {
        max_workers: 8,
        ..ResourceLimits::default()
    }
}

fn attempt_context() -> AttemptContext {
    AttemptContext {
        job_id: JobId::new("job-worker-test").expect("job id"),
        node_id: NodeId::new("node-worker-test").expect("node id"),
        attempt_no: 1,
        lease_epoch: 1,
        lease_id: LeaseId::new("lease-worker-test").expect("lease id"),
    }
}

fn tree_client(pid_dir: &Path, timeout: Duration) -> WorkerProcessClient {
    WorkerProcessClient::with_command(
        fixture_binary().to_path_buf(),
        vec![
            "root".to_owned(),
            pid_dir.to_string_lossy().into_owned(),
            "60000".to_owned(),
        ],
        timeout,
    )
}

fn fixture_binary() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/worker_fixture.rs");
        let output_dir = std::env::temp_dir().join(format!(
            "autov-worker-fixture-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(&output_dir).expect("fixture output directory");
        let output = output_dir.join(if cfg!(windows) {
            "worker_fixture.exe"
        } else {
            "worker_fixture"
        });
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let status = Command::new(rustc)
            .arg("--edition=2021")
            .arg(&source)
            .arg("-o")
            .arg(&output)
            .status()
            .expect("compile worker fixture");
        assert!(status.success(), "worker fixture rustc compilation failed");
        output
    })
    .as_path()
}

fn wait_for_pid_dir(pid_dir: &Path) -> [u32; 3] {
    wait_for_file(&pid_dir.join("root.pid"), Duration::from_secs(5));
    wait_for_file(&pid_dir.join("child.pid"), Duration::from_secs(5));
    wait_for_file(&pid_dir.join("grandchild.pid"), Duration::from_secs(5));
    ["root", "child", "grandchild"].map(|role| {
        std::fs::read_to_string(pid_dir.join(format!("{role}.pid")))
            .expect("pid file")
            .trim()
            .parse::<u32>()
            .expect("pid")
    })
}

fn wait_for_file(path: &Path, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while !path.is_file() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {}",
            path.display()
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn assert_terminated(pids: [u32; 3]) {
    for pid in pids {
        assert!(
            wait_for_process_exit(pid, Duration::from_secs(5)).expect("wait for exit"),
            "process {pid} is still running"
        );
        assert!(
            !process_is_running(pid).expect("process liveness"),
            "process {pid} is still alive"
        );
    }
}

#[test]
fn worker_cancel_terminates_real_child_and_grandchild_tree() {
    let dir = TestDir::new("worker-cancel-tree").expect("temp dir");
    let pid_dir = dir.path.join("pids");
    let client = tree_client(&pid_dir, Duration::from_secs(30));
    let client_probe = client.clone();
    let providers = Arc::new(worker_providers(Arc::new(client)));
    let cancel = CancelToken::new();
    let cancel_thread = cancel.clone();
    let handle = thread::spawn(move || {
        providers.media_probe.probe_with_limits(
            &probe_request(),
            &cancel_thread,
            &tree_test_limits(),
            &attempt_context(),
        )
    });
    let pids = wait_for_pid_dir(&pid_dir);
    cancel.cancel();
    let error = handle
        .join()
        .expect("worker thread")
        .expect_err("cancelled worker must fail");
    assert_eq!(error.code, ErrorCode::Cancelled);
    assert_eq!(client_probe.idle_worker_count(), 0);
    assert_eq!(client_probe.worker_spawn_count(), 1);
    assert_terminated(pids);
}

#[test]
fn worker_timeout_terminates_real_child_and_grandchild_tree() {
    let dir = TestDir::new("worker-timeout-tree").expect("temp dir");
    let pid_dir = dir.path.join("pids");
    let client = tree_client(&pid_dir, Duration::from_secs(2));
    let client_probe = client.clone();
    let providers = Arc::new(worker_providers(Arc::new(client)));
    let cancel = CancelToken::new();
    let handle = thread::spawn(move || {
        providers.media_probe.probe_with_limits(
            &probe_request(),
            &cancel,
            &tree_test_limits(),
            &attempt_context(),
        )
    });
    let pids = wait_for_pid_dir(&pid_dir);
    let error = handle
        .join()
        .expect("worker thread")
        .expect_err("timed-out worker must fail");
    assert_eq!(error.code, ErrorCode::WorkerFailed);
    assert!(error.message.contains("timed out"));
    assert_eq!(client_probe.idle_worker_count(), 0);
    assert_eq!(client_probe.worker_spawn_count(), 1);
    assert_terminated(pids);
}

#[test]
fn worker_exit_invalid_json_and_forged_output_paths_are_rejected() {
    let fixture = fixture_binary().to_path_buf();
    let crash = Arc::new(worker_providers(Arc::new(
        WorkerProcessClient::with_command(
            fixture.clone(),
            vec!["crash".to_owned()],
            Duration::from_secs(5),
        ),
    )));
    let error = crash
        .media_probe
        .probe(&probe_request(), &CancelToken::new())
        .expect_err("worker crash must fail");
    assert_eq!(error.code, ErrorCode::WorkerFailed);

    let invalid = Arc::new(worker_providers(Arc::new(
        WorkerProcessClient::with_command(
            fixture.clone(),
            vec!["bad-json".to_owned()],
            Duration::from_secs(5),
        ),
    )));
    let error = invalid
        .media_probe
        .probe(&probe_request(), &CancelToken::new())
        .expect_err("invalid worker JSON must fail");
    assert_eq!(error.code, ErrorCode::WorkerFailed);

    let forged = Arc::new(worker_providers(Arc::new(
        WorkerProcessClient::with_command(
            fixture.clone(),
            vec!["bad-compose-path".to_owned()],
            Duration::from_secs(5),
        ),
    )));
    let error = forged
        .media_compose
        .compose_frames(&compose_request(), &CancelToken::new())
        .expect_err("forged worker output path must fail");
    assert_eq!(error.code, ErrorCode::WorkerFailed);
}

#[test]
fn worker_process_limit_quota_is_enforced() {
    let dir = TestDir::new("worker-process-limit").expect("temp dir");
    let marker = dir.path.join("process-limit.marker");
    let client = Arc::new(WorkerProcessClient::with_command(
        fixture_binary().to_path_buf(),
        vec![
            "process-limit".to_owned(),
            marker.to_string_lossy().into_owned(),
        ],
        Duration::from_secs(5),
    ));
    let providers = Arc::new(worker_providers(client));
    let limits = ResourceLimits {
        cpu_cores: 1,
        memory_mb: 256,
        disk_mb: 16,
        max_workers: 1,
    };
    let error = providers
        .media_probe
        .probe_with_limits(
            &probe_request(),
            &CancelToken::new(),
            &limits,
            &attempt_context(),
        )
        .expect_err("the third process in the job must be rejected");
    assert_eq!(error.code, ErrorCode::WorkerFailed);
    assert_eq!(
        std::fs::read_to_string(&marker)
            .expect("process limit marker")
            .trim(),
        "limit-hit"
    );
}

#[test]
fn worker_disk_quota_is_enforced_during_execution() {
    let dir = TestDir::new("worker-disk-quota").expect("temp dir");
    let staging = dir.path.join("staging");
    std::fs::create_dir_all(&staging).expect("staging");
    let big_file = staging.join("big.bin");
    let client = Arc::new(WorkerProcessClient::with_command(
        fixture_binary().to_path_buf(),
        vec![
            "write-big".to_owned(),
            big_file.to_string_lossy().into_owned(),
            "4".to_owned(),
        ],
        Duration::from_secs(10),
    ));
    let providers = Arc::new(worker_providers(client));
    let request = MediaComposeRequest {
        output_path: staging.join("output.mp4").to_string_lossy().into_owned(),
        ..compose_request()
    };
    let limits = ResourceLimits {
        cpu_cores: 1,
        memory_mb: 256,
        disk_mb: 1,
        max_workers: 1,
    };
    let error = providers
        .media_compose
        .compose_frames_with_limits(&request, &CancelToken::new(), &limits, &attempt_context())
        .expect_err("the staging disk quota must stop the worker");
    assert_eq!(error.code, ErrorCode::WorkerFailed);
    assert!(
        error.message.contains("disk quota"),
        "unexpected worker error: {}",
        error.message
    );
}

#[test]
fn worker_low_disk_watermark_rejects_before_spawning() {
    let dir = TestDir::new("worker-disk-watermark").expect("temp dir");
    let staging = dir.path.join("staging");
    std::fs::create_dir_all(&staging).expect("staging");
    let frames_dir = prepare_frames(&staging.join("frames"), 1);
    let client = Arc::new(WorkerProcessClient::with_command(
        fixture_binary().to_path_buf(),
        Vec::new(),
        Duration::from_secs(5),
    ));
    let providers = Arc::new(worker_providers(Arc::clone(&client)));
    let request = MediaComposeRequest {
        frames_dir: frames_dir.to_string_lossy().into_owned(),
        output_path: staging.join("output.mp4").to_string_lossy().into_owned(),
        ..compose_request()
    };
    let limits = ResourceLimits {
        cpu_cores: 1,
        memory_mb: 256,
        disk_mb: u64::MAX / (2 * 1024 * 1024),
        max_workers: 1,
    };
    let error = providers
        .media_compose
        .compose_frames_with_limits(&request, &CancelToken::new(), &limits, &attempt_context())
        .expect_err("low disk watermark must reject before spawning a worker");
    assert_eq!(error.code, ErrorCode::Io);
    assert!(
        error.message.contains("worker disk watermark reached"),
        "unexpected worker error: {}",
        error.message
    );
    assert_eq!(client.worker_spawn_count(), 0);
}

#[test]
fn worker_memory_quota_is_enforced() {
    let dir = TestDir::new("worker-memory-quota").expect("temp dir");
    let marker = dir.path.join("memory.marker");
    let client = Arc::new(WorkerProcessClient::with_command(
        fixture_binary().to_path_buf(),
        vec![
            "allocate".to_owned(),
            "128".to_owned(),
            marker.to_string_lossy().into_owned(),
        ],
        Duration::from_secs(5),
    ));
    let providers = Arc::new(worker_providers(client));
    let limits = ResourceLimits {
        cpu_cores: 1,
        memory_mb: 64,
        disk_mb: 16,
        max_workers: 1,
    };
    let started = Instant::now();
    let error = providers
        .media_probe
        .probe_with_limits(
            &probe_request(),
            &CancelToken::new(),
            &limits,
            &attempt_context(),
        )
        .expect_err("memory quota must stop the allocation");
    assert_eq!(error.code, ErrorCode::WorkerFailed);
    assert!(
        !error.message.contains("timed out"),
        "memory quota was not enforced: {}",
        error.message
    );
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "memory quota enforcement took too long"
    );
    assert_ne!(
        std::fs::read_to_string(&marker).unwrap_or_default().trim(),
        "allocated"
    );
}

#[test]
fn worker_oversized_response_is_rejected() {
    let client = Arc::new(WorkerProcessClient::with_command(
        fixture_binary().to_path_buf(),
        vec!["huge-output".to_owned()],
        Duration::from_secs(10),
    ));
    let providers = Arc::new(worker_providers(client));
    let error = providers
        .media_probe
        .probe(&probe_request(), &CancelToken::new())
        .expect_err("oversized worker response must fail");
    assert_eq!(error.code, ErrorCode::WorkerFailed);
    assert!(
        error.message.contains("response exceeded"),
        "unexpected worker error: {}",
        error.message
    );
}

#[test]
fn worker_large_stderr_is_drained_without_deadlock() {
    let client = Arc::new(WorkerProcessClient::with_command(
        fixture_binary().to_path_buf(),
        vec!["stderr-flood".to_owned()],
        Duration::from_secs(10),
    ));
    let providers = Arc::new(worker_providers(client));
    let error = providers
        .media_probe
        .probe(&probe_request(), &CancelToken::new())
        .expect_err("fixture returns a structured failure");
    assert_eq!(error.code, ErrorCode::WorkerFailed);
    assert_eq!(error.message, "stderr flood handled");
}

#[test]
fn worker_heartbeat_lines_reach_host_registry_and_are_cleared() {
    let registry = Arc::new(WorkerHeartbeatRegistry::new());
    let client = Arc::new(
        WorkerProcessClient::with_command(
            fixture_binary().to_path_buf(),
            vec!["heartbeat-delayed".to_owned()],
            Duration::from_secs(5),
        )
        .with_heartbeat_registry(Arc::clone(&registry)),
    );
    let providers = Arc::new(worker_providers(client));
    let context = attempt_context();
    let context_for_thread = context.clone();
    let handle = thread::spawn(move || {
        providers.media_probe.probe_with_limits(
            &probe_request(),
            &CancelToken::new(),
            &ResourceLimits::default(),
            &context_for_thread,
        )
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while registry.heartbeat_count(&context).unwrap_or(0) == 0 {
        assert!(
            Instant::now() < deadline,
            "worker heartbeat was not observed"
        );
        thread::sleep(Duration::from_millis(10));
    }
    let error = handle
        .join()
        .expect("worker thread")
        .expect_err("heartbeat fixture returns a structured failure");
    assert_eq!(error.code, ErrorCode::WorkerFailed);
    assert_eq!(error.message, "heartbeat fixture complete");
    assert_eq!(registry.heartbeat_count(&context), None);
}

#[test]
fn real_worker_emits_heartbeat_while_ffmpeg_composes() {
    if !ffmpeg_configured() {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE are not set");
        return;
    }
    let dir = TestDir::new("worker-real-heartbeat").expect("temp dir");
    let frames = prepare_frames(&dir.path.join("frames"), 300);
    let request = compose_720p_request(&frames, &dir.path.join("staging"), 300);
    let registry = Arc::new(WorkerHeartbeatRegistry::new());
    let client = Arc::new(
        WorkerProcessClient::with_command(
            env!("CARGO_BIN_EXE_autov-worker"),
            Vec::new(),
            Duration::from_secs(60),
        )
        .with_env("AUTOV_WORKER_HEARTBEAT_INTERVAL_MS", "100")
        .with_heartbeat_registry(Arc::clone(&registry)),
    );
    let providers = Arc::new(worker_providers(client));
    let context = attempt_context();
    let context_for_thread = context.clone();
    let handle = thread::spawn(move || {
        providers.media_compose.compose_frames_with_limits(
            &request,
            &CancelToken::new(),
            &ResourceLimits::default(),
            &context_for_thread,
        )
    });
    let deadline = Instant::now() + Duration::from_secs(20);
    while registry.heartbeat_count(&context).unwrap_or(0) == 0 {
        assert!(
            !handle.is_finished(),
            "worker finished before emitting a heartbeat"
        );
        assert!(
            Instant::now() < deadline,
            "real worker heartbeat was not observed"
        );
        thread::sleep(Duration::from_millis(20));
    }
    let result = handle
        .join()
        .expect("worker thread")
        .expect("compose should succeed");
    assert_eq!(result.frame_count, 300);
    assert_eq!(result.width, 1280);
    assert_eq!(result.height, 720);
    assert_eq!(registry.heartbeat_count(&context), None);
}

#[test]
fn worker_session_pool_reuses_same_limits_and_separates_other_limits() {
    if !ffmpeg_configured() {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE are not set");
        return;
    }
    let dir = TestDir::new("worker-pool-reuse").expect("temp dir");
    let frames = prepare_frames(&dir.path.join("frames"), 60);
    let first_request = compose_720p_request(&frames, &dir.path.join("staging-1"), 60);
    let second_request = compose_720p_request(&frames, &dir.path.join("staging-2"), 60);
    let third_request = compose_720p_request(&frames, &dir.path.join("staging-3"), 60);
    let context = attempt_context();
    let client = WorkerProcessClient::with_command(
        env!("CARGO_BIN_EXE_autov-worker"),
        Vec::new(),
        Duration::from_secs(60),
    );
    let client_probe = client.clone();
    let providers = Arc::new(worker_providers(Arc::new(client)));
    let limits = ResourceLimits::default();
    providers
        .media_compose
        .compose_frames_with_limits(&first_request, &CancelToken::new(), &limits, &context)
        .expect("first compose");
    assert_eq!(client_probe.worker_spawn_count(), 1);
    assert_eq!(client_probe.idle_worker_count(), 1);
    let first_pids = client_probe.idle_worker_pids();
    assert_eq!(first_pids.len(), 1);
    let first_pid = first_pids[0];
    providers
        .media_compose
        .compose_frames_with_limits(&second_request, &CancelToken::new(), &limits, &context)
        .expect("second compose");
    assert_eq!(client_probe.worker_spawn_count(), 1);
    assert_eq!(client_probe.idle_worker_count(), 1);
    assert_eq!(client_probe.idle_worker_pids(), first_pids);

    let other_limits = ResourceLimits {
        max_workers: 2,
        ..limits
    };
    providers
        .media_compose
        .compose_frames_with_limits(&third_request, &CancelToken::new(), &other_limits, &context)
        .expect("third compose");
    assert_eq!(client_probe.worker_spawn_count(), 2);
    assert_eq!(client_probe.idle_worker_count(), 2);
    let pids = client_probe.idle_worker_pids();
    assert_eq!(pids.len(), 2);
    assert!(pids.contains(&first_pid));

    assert_eq!(client_probe.unload_idle_workers(), 2);
    assert_eq!(client_probe.idle_worker_count(), 0);
    for pid in &pids {
        assert!(
            wait_for_process_exit(*pid, Duration::from_secs(5)).expect("wait for unloaded worker"),
            "idle worker {pid} did not stop after explicit unload"
        );
        assert!(
            !process_is_running(*pid).expect("unloaded worker liveness"),
            "idle worker {pid} is still running after explicit unload"
        );
    }

    drop(providers);
    drop(client_probe);
    for pid in pids {
        assert!(
            wait_for_process_exit(pid, Duration::from_secs(5)).expect("wait for idle worker"),
            "idle worker {pid} did not stop with the pool"
        );
        assert!(
            !process_is_running(pid).expect("idle worker liveness"),
            "idle worker {pid} is still running"
        );
    }
}

#[test]
fn real_worker_executes_media_op_cut_with_file_handles() {
    if !ffmpeg_configured() {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE are not set");
        return;
    }
    let dir = TestDir::new("worker-media-op-cut").expect("temp dir");
    let frames = prepare_frames(&dir.path.join("frames"), 6);
    let source_request = compose_720p_request(&frames, &dir.path.join("source-stage"), 6);
    let client = Arc::new(WorkerProcessClient::with_command(
        env!("CARGO_BIN_EXE_autov-worker"),
        Vec::new(),
        Duration::from_secs(60),
    ));
    let providers = worker_providers(client);
    let composed = providers
        .media_compose
        .compose_frames(&source_request, &CancelToken::new())
        .expect("worker compose media op source");
    let bytes = std::fs::read(&composed.output_path).expect("read composed source");
    let source = FileSource {
        path: composed.output_path.clone(),
        content_hash: ContentHash::from_bytes(&bytes),
        byte_len: bytes.len() as u64,
    };
    let output_dir = dir.path.join("cut-stage");
    std::fs::create_dir_all(&output_dir).expect("cut output dir");
    let output_path = output_dir.join("cut.mp4");
    let cut_request = MediaCutRequest {
        source: source.clone(),
        output_path: output_path.to_string_lossy().into_owned(),
        interval: TimeInterval::new(
            RationalTime::zero(),
            RationalTime::new(1, 1, 10).expect("end"),
        )
        .expect("cut interval"),
        fps: Fps::new(30, 1).expect("fps"),
        video_codec: "libopenh264".to_owned(),
        mode: MediaCutMode::ReencodeExact,
        preserve_audio: false,
    };
    let result = providers
        .media_ops
        .as_ref()
        .expect("worker media.ops must be wired")
        .execute(
            &MediaOpRequest::Cut {
                request: cut_request,
            },
            &CancelToken::new(),
        )
        .expect("worker media op cut");
    match result {
        MediaOpResult::Cut { result } => {
            assert_eq!(result.output_path, output_path.to_string_lossy());
            assert_eq!(result.boundary.mode, MediaCutMode::ReencodeExact);
        }
        other => panic!("unexpected media op result: {other:?}"),
    }
    assert!(output_path.is_file(), "worker cut output must exist");
    let output_bytes = std::fs::read(&output_path).expect("read cut output");
    let probed = providers
        .media_probe
        .probe(
            &MediaProbeRequest {
                source: FileSource {
                    path: output_path.to_string_lossy().into_owned(),
                    content_hash: ContentHash::from_bytes(&output_bytes),
                    byte_len: output_bytes.len() as u64,
                },
            },
            &CancelToken::new(),
        )
        .expect("probe worker media op output");
    assert!(probed.has_video);
    assert_eq!(probed.width, Some(1280));
    assert_eq!(probed.height, Some(720));
    let font_path = "C:/Windows/Fonts/arial.ttf";
    if Path::new(font_path).is_file() {
        let subtitle_path = output_dir.join("subtitled.mp4");
        let subtitle_result = providers
            .media_ops
            .as_ref()
            .expect("worker media.ops must be wired")
            .execute(
                &MediaOpRequest::Subtitle {
                    request: MediaSubtitleRequest {
                        source: source.clone(),
                        output_path: subtitle_path.to_string_lossy().into_owned(),
                        fps: Fps::new(30, 1).expect("fps"),
                        video_codec: "libopenh264".to_owned(),
                        font_path: font_path.to_owned(),
                        font_size_px: 16,
                        safe_bottom_margin_px: 4,
                        cues: vec![MediaSubtitleCue {
                            start_ms: 0,
                            end_ms: 100,
                            text: "Worker subtitle OK".to_owned(),
                        }],
                        preserve_audio: false,
                    },
                },
                &CancelToken::new(),
            )
            .expect("worker media op subtitle");
        match subtitle_result {
            MediaOpResult::Subtitle { result } => {
                assert_eq!(result.output_path, subtitle_path.to_string_lossy());
                assert_eq!(result.cue_count, 1);
            }
            other => panic!("unexpected media op result: {other:?}"),
        }
        assert!(subtitle_path.is_file());
    } else {
        eprintln!("not_run: Arial font is unavailable for worker subtitle test");
    }
    let overlay_fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frame_720p.png");
    let overlay_bytes = std::fs::read(&overlay_fixture).expect("read overlay fixture");
    let overlay_path = output_dir.join("overlaid.mp4");
    let overlay_result = providers
        .media_ops
        .as_ref()
        .expect("worker media.ops must be wired")
        .execute(
            &MediaOpRequest::Overlay {
                request: MediaOverlayRequest {
                    source: source.clone(),
                    overlay: FileSource {
                        path: overlay_fixture.to_string_lossy().into_owned(),
                        content_hash: ContentHash::from_bytes(&overlay_bytes),
                        byte_len: overlay_bytes.len() as u64,
                    },
                    output_path: overlay_path.to_string_lossy().into_owned(),
                    fps: Fps::new(30, 1).expect("fps"),
                    video_codec: "libopenh264".to_owned(),
                    overlay_width_px: 160,
                    x_px: 0,
                    y_px: 0,
                    preserve_audio: false,
                    start_ms: None,
                    end_ms: None,
                    opacity_percent: None,
                },
            },
            &CancelToken::new(),
        )
        .expect("worker media op overlay");
    match overlay_result {
        MediaOpResult::Overlay { result } => {
            assert_eq!(result.output_path, overlay_path.to_string_lossy());
            assert_eq!(result.overlay_width_px, 160);
        }
        other => panic!("unexpected media op result: {other:?}"),
    }
    assert!(overlay_path.is_file());
    let concat_path = output_dir.join("concat.mp4");
    let concat_result = providers
        .media_ops
        .as_ref()
        .expect("worker media.ops must be wired")
        .execute(
            &MediaOpRequest::Concat {
                request: MediaConcatRequest {
                    sources: vec![source.clone(), source.clone()],
                    output_path: concat_path.to_string_lossy().into_owned(),
                    fps: Fps::new(30, 1).expect("fps"),
                    video_codec: "libopenh264".to_owned(),
                    preserve_audio: false,
                },
            },
            &CancelToken::new(),
        )
        .expect("worker media op concat");
    match concat_result {
        MediaOpResult::Concat { result } => {
            assert_eq!(result.output_path, concat_path.to_string_lossy());
            assert_eq!(result.input_count, 2);
        }
        other => panic!("unexpected media op result: {other:?}"),
    }
    assert!(concat_path.is_file());
    let transition_path = output_dir.join("transition.mp4");
    let transition_result = providers
        .media_ops
        .as_ref()
        .expect("worker media.ops must be wired")
        .execute(
            &MediaOpRequest::Transition {
                request: MediaTransitionRequest {
                    first: source.clone(),
                    second: source.clone(),
                    kind: MediaTransitionKind::Dissolve,
                    duration: RationalTime::new(1, 1, 10).expect("transition duration"),
                    fps: Fps::new(30, 1).expect("fps"),
                    video_codec: "libopenh264".to_owned(),
                    output_path: transition_path.to_string_lossy().into_owned(),
                    preserve_audio: false,
                },
            },
            &CancelToken::new(),
        )
        .expect("worker media op transition");
    match transition_result {
        MediaOpResult::Transition { result } => {
            assert_eq!(result.output_path, transition_path.to_string_lossy());
            assert_eq!(result.kind, MediaTransitionKind::Dissolve);
        }
        other => panic!("unexpected media op result: {other:?}"),
    }
    assert!(transition_path.is_file());
    let decoded_dir = output_dir.join("decoded");
    let decode_result = providers
        .media_ops
        .as_ref()
        .expect("worker media.ops must be wired")
        .execute(
            &MediaOpRequest::Decode {
                request: MediaDecodeRequest {
                    source: source.clone(),
                    output_dir: decoded_dir.to_string_lossy().into_owned(),
                    fps: Fps::new(30, 1).expect("fps"),
                    width: None,
                    height: None,
                    start_ms: None,
                    end_ms: None,
                },
            },
            &CancelToken::new(),
        )
        .expect("worker media op decode");
    match decode_result {
        MediaOpResult::Decode { result } => {
            assert_eq!(result.output_dir, decoded_dir.to_string_lossy());
            assert_eq!(result.frame_count, 6);
        }
        other => panic!("unexpected media op result: {other:?}"),
    }
    assert!(decoded_dir.join("frame_000000.png").is_file());
    let encoder_result = providers
        .media_ops
        .as_ref()
        .expect("worker media.ops must be wired")
        .execute(&MediaOpRequest::ProbeEncoders, &CancelToken::new())
        .expect("worker media op probe encoders");
    match encoder_result {
        MediaOpResult::ProbeEncoders { report } => {
            assert_eq!(report.software_default, "libopenh264");
            assert!(report.software_listed);
            assert!(report.software_probe_ok);
        }
        other => panic!("unexpected media op result: {other:?}"),
    }
}

use autov_app::worker_proxy::{worker_providers, WorkerProcessClient};
use autov_contracts::capability::{FileSource, MediaComposeRequest, MediaProbeRequest};
use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::plan::ResourceLimits;
use autov_contracts::ports::CancelToken;
use autov_contracts::time::Fps;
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
    let client = Arc::new(tree_client(&pid_dir, Duration::from_secs(30)));
    let providers = Arc::new(worker_providers(client));
    let cancel = CancelToken::new();
    let cancel_thread = cancel.clone();
    let handle = thread::spawn(move || {
        providers
            .media_probe
            .probe(&probe_request(), &cancel_thread)
    });
    let pids = wait_for_pid_dir(&pid_dir);
    cancel.cancel();
    let error = handle
        .join()
        .expect("worker thread")
        .expect_err("cancelled worker must fail");
    assert_eq!(error.code, ErrorCode::Cancelled);
    assert_terminated(pids);
}

#[test]
fn worker_timeout_terminates_real_child_and_grandchild_tree() {
    let dir = TestDir::new("worker-timeout-tree").expect("temp dir");
    let pid_dir = dir.path.join("pids");
    let client = Arc::new(tree_client(&pid_dir, Duration::from_secs(2)));
    let providers = Arc::new(worker_providers(client));
    let cancel = CancelToken::new();
    let handle = thread::spawn(move || providers.media_probe.probe(&probe_request(), &cancel));
    let pids = wait_for_pid_dir(&pid_dir);
    let error = handle
        .join()
        .expect("worker thread")
        .expect_err("timed-out worker must fail");
    assert_eq!(error.code, ErrorCode::WorkerFailed);
    assert!(error.message.contains("timed out"));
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
        .probe_with_limits(&probe_request(), &CancelToken::new(), &limits)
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
        .compose_frames_with_limits(&request, &CancelToken::new(), &limits)
        .expect_err("the staging disk quota must stop the worker");
    assert_eq!(error.code, ErrorCode::WorkerFailed);
    assert!(
        error.message.contains("disk quota"),
        "unexpected worker error: {}",
        error.message
    );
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
        .probe_with_limits(&probe_request(), &CancelToken::new(), &limits)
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

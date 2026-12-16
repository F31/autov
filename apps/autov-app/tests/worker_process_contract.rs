use autov_app::worker_proxy::{worker_providers, WorkerProcessClient};
use autov_contracts::capability::{FileSource, MediaComposeRequest, MediaProbeRequest};
use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ports::CancelToken;
use autov_contracts::time::Fps;
use autov_kernel::{process_is_running, wait_for_process_exit};
use std::path::{Path, PathBuf};
use std::sync::Arc;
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
        env!("CARGO_BIN_EXE_autov-worker-fixture"),
        vec![
            "root".to_owned(),
            pid_dir.to_string_lossy().into_owned(),
            "60000".to_owned(),
        ],
        timeout,
    )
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
    let fixture = env!("CARGO_BIN_EXE_autov-worker-fixture");
    let crash = Arc::new(worker_providers(Arc::new(
        WorkerProcessClient::with_command(
            fixture,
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
            fixture,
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
            fixture,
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

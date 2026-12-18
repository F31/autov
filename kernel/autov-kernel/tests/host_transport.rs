#![cfg(windows)]

use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use autov_contracts::api::{
    HostHandshakeRequest, HostHandshakeResponse, HostInfo, HostRequest, HostResponse,
    HOST_PROTOCOL_VERSION,
};
use autov_contracts::error::{CoreError, ErrorCode};
use autov_contracts::ids::{JobId, WorkspaceId};
use autov_kernel::{
    current_user_sid, workspace_pipe_name, ClientConfig, HostClient, HostError, HostServer,
    HostSession, ServerConfig, ShutdownHandle, TransportError, DEFAULT_MAX_FRAME_BYTES,
    INSTANCE_EPOCH_FILE_NAME,
};

const TEST_WORKSPACE_ID: &str = "workspace-test";
const TEST_HOST_VERSION: &str = "test-host";
const CHILD_MODE_ENV: &str = "AUTOV_KERNEL_TEST_CHILD_MODE";
const CHILD_WORKSPACE_ENV: &str = "AUTOV_KERNEL_TEST_CHILD_WORKSPACE";
const CHILD_READY_ENV: &str = "AUTOV_KERNEL_TEST_CHILD_READY";
const CHILD_GATE_ENV: &str = "AUTOV_KERNEL_TEST_CHILD_GATE";
const CHILD_WATCHDOG_ENV: &str = "AUTOV_KERNEL_TEST_CHILD_WATCHDOG_MS";

static NEXT_WORKSPACE_ID: AtomicU64 = AtomicU64::new(0);
const CHILD_WATCHDOG_DEFAULT_MS: u64 = 30_000;

struct TempWorkspace {
    path: PathBuf,
}

impl TempWorkspace {
    fn new(test_name: &str) -> Self {
        let id = NEXT_WORKSPACE_ID.fetch_add(1, Ordering::Relaxed);
        let mut path = std::env::temp_dir();
        path.push(format!(
            "autov-kernel-host-{test_name}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp workspace");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

struct ChildGuard {
    child: Child,
}

impl ChildGuard {
    fn new(child: Child) -> Self {
        Self { child }
    }

    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn wait_with_timeout(&mut self, timeout: Duration) -> ExitStatus {
        let deadline = Instant::now() + timeout;
        loop {
            match self.child.try_wait().expect("poll child process") {
                Some(status) => return status,
                None => {
                    if Instant::now() >= deadline {
                        let _ = self.child.kill();
                        let _ = self.child.wait();
                        panic!("child process did not exit within {timeout:?}");
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            }
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn test_workspace_id() -> WorkspaceId {
    WorkspaceId::new(TEST_WORKSPACE_ID).expect("test workspace id")
}

fn handshake_request(
    workspace_id: &WorkspaceId,
    protocol_version: u32,
    expected_instance_epoch: Option<u64>,
) -> HostHandshakeRequest {
    HostHandshakeRequest {
        workspace_id: workspace_id.clone(),
        protocol_version,
        expected_instance_epoch,
    }
}

fn wait_for_file(path: &Path, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if path.is_file() {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    path.is_file()
}

fn read_ready(path: &Path) -> String {
    fs::read_to_string(path)
        .expect("read child ready file")
        .trim()
        .to_string()
}

fn write_ready(path: &Path, content: &str) {
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, content).expect("write ready temporary file");
    fs::rename(&temporary, path).expect("publish ready file");
}

fn ready_field(ready: &str, name: &str) -> String {
    ready
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{name}=")))
        .unwrap_or_else(|| panic!("missing {name} in ready file: {ready}"))
        .to_string()
}

fn spawn_child(
    entry: &str,
    mode: &str,
    workspace: &Path,
    ready: Option<&Path>,
    gate: Option<&Path>,
    watchdog_ms: u64,
) -> ChildGuard {
    let executable = std::env::current_exe().expect("current test executable");
    let mut command = Command::new(executable);
    command
        .arg("--exact")
        .arg(entry)
        .arg("--nocapture")
        .env(CHILD_MODE_ENV, mode)
        .env(CHILD_WORKSPACE_ENV, workspace)
        .env(CHILD_WATCHDOG_ENV, watchdog_ms.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match ready {
        Some(path) => {
            command.env(CHILD_READY_ENV, path);
        }
        None => {
            command.env_remove(CHILD_READY_ENV);
        }
    }
    match gate {
        Some(path) => {
            command.env(CHILD_GATE_ENV, path);
        }
        None => {
            command.env_remove(CHILD_GATE_ENV);
        }
    }
    ChildGuard::new(command.spawn().expect("spawn child test process"))
}

fn env_path(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("missing {name}")))
}

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(default)
}

fn info_response(workspace_id: &WorkspaceId, epoch: u64, host_version: &str) -> HostResponse {
    HostResponse::Info(HostInfo {
        workspace_id: workspace_id.clone(),
        protocol_version: HOST_PROTOCOL_VERSION,
        instance_epoch: epoch,
        host_version: host_version.to_string(),
    })
}

fn default_handler(
    request: HostRequest,
    workspace_id: &WorkspaceId,
    epoch: u64,
    host_version: &str,
) -> HostResponse {
    match request {
        HostRequest::Info => info_response(workspace_id, epoch, host_version),
        other => HostResponse::Error(
            CoreError::new(
                ErrorCode::UnsupportedOperation,
                format!("unexpected test request: {other:?}"),
            )
            .with_stage("test.handler"),
        ),
    }
}

type TestHandler = Box<dyn Fn(HostRequest) -> HostResponse + Send + Sync>;

struct RunningServer {
    pipe_name: String,
    epoch: u64,
    security_sddl: String,
    shutdown: ShutdownHandle,
    join: Option<thread::JoinHandle<()>>,
    result: mpsc::Receiver<Result<(), TransportError>>,
}

impl RunningServer {
    fn stop(mut self) {
        self.shutdown.shutdown().expect("signal server shutdown");
        let result = self
            .result
            .recv_timeout(Duration::from_secs(5))
            .expect("server did not stop within timeout");
        result.expect("server returned an error");
        if let Some(join) = self.join.take() {
            join.join().expect("server thread panicked");
        }
    }
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        let _ = self.shutdown.shutdown();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn start_server<F>(
    workspace: &Path,
    workspace_id: WorkspaceId,
    host_version: &str,
    config: ServerConfig,
    make_handler: F,
) -> RunningServer
where
    F: FnOnce(WorkspaceId, u64, String) -> TestHandler,
{
    let session = HostSession::acquire(workspace).expect("acquire workspace session");
    let server =
        HostServer::bind(session, workspace_id.clone(), host_version, config).expect("bind server");
    let pipe_name = server.pipe_name().to_string();
    let epoch = server.epoch();
    let security_sddl = server
        .security_sddl()
        .expect("query pipe security descriptor");
    let shutdown = server.shutdown_handle();
    let handler = make_handler(workspace_id, epoch, host_version.to_string());
    let (sender, receiver) = mpsc::channel();
    let join = thread::spawn(move || {
        let result = server.serve(handler);
        let _ = sender.send(result);
    });
    RunningServer {
        pipe_name,
        epoch,
        security_sddl,
        shutdown,
        join: Some(join),
        result: receiver,
    }
}

fn start_default_server(workspace: &Path) -> RunningServer {
    start_server(
        workspace,
        test_workspace_id(),
        TEST_HOST_VERSION,
        ServerConfig::default(),
        |workspace_id, epoch, host_version| {
            Box::new(move |request| default_handler(request, &workspace_id, epoch, &host_version))
        },
    )
}

fn client_config(connect_timeout: Duration, request_timeout: Duration) -> ClientConfig {
    ClientConfig {
        connect_timeout,
        handshake_timeout: Duration::from_secs(5),
        request_timeout,
        max_frame_bytes: DEFAULT_MAX_FRAME_BYTES,
    }
}

fn expect_info(response: HostResponse, epoch: u64) -> HostInfo {
    match response {
        HostResponse::Info(info) => {
            assert_eq!(info.workspace_id, test_workspace_id());
            assert_eq!(info.protocol_version, HOST_PROTOCOL_VERSION);
            assert_eq!(info.instance_epoch, epoch);
            assert_eq!(info.host_version, TEST_HOST_VERSION);
            info
        }
        other => panic!("expected info response, got {other:?}"),
    }
}

fn connect_workspace_client(
    workspace: &Path,
    expected_epoch: Option<u64>,
    config: ClientConfig,
) -> HostClient {
    let request = handshake_request(&test_workspace_id(), HOST_PROTOCOL_VERSION, expected_epoch);
    HostClient::connect(workspace, &request, config).expect("connect and handshake")
}

#[test]
fn child_lock_holder_entry() {
    if std::env::var(CHILD_MODE_ENV).as_deref() != Ok("lock-holder") {
        return;
    }
    let workspace = env_path(CHILD_WORKSPACE_ENV);
    let ready = env_path(CHILD_READY_ENV);
    let gate = std::env::var_os(CHILD_GATE_ENV).map(PathBuf::from);
    let watchdog_ms = env_u64(CHILD_WATCHDOG_ENV, CHILD_WATCHDOG_DEFAULT_MS);
    let _watchdog = thread::spawn(move || {
        thread::sleep(Duration::from_millis(watchdog_ms));
        std::process::exit(0);
    });
    if let Some(gate) = gate {
        while !gate.exists() {
            thread::sleep(Duration::from_millis(5));
        }
    }
    match HostSession::acquire(&workspace) {
        Ok(session) => {
            let epoch = session.epoch();
            write_ready(&ready, &format!("acquired {epoch}\n"));
            loop {
                thread::sleep(Duration::from_millis(50));
            }
        }
        Err(HostError::AlreadyRunning { .. }) => {
            write_ready(&ready, "locked\n");
        }
        Err(error) => panic!("child host acquisition failed: {error}"),
    }
}

#[test]
fn child_server_entry() {
    if std::env::var(CHILD_MODE_ENV).as_deref() != Ok("server") {
        return;
    }
    let workspace = env_path(CHILD_WORKSPACE_ENV);
    let ready = env_path(CHILD_READY_ENV);
    let watchdog_ms = env_u64(CHILD_WATCHDOG_ENV, CHILD_WATCHDOG_DEFAULT_MS);
    let workspace_id = test_workspace_id();
    let session = HostSession::acquire(&workspace).expect("child acquire workspace");
    let server = HostServer::bind(
        session,
        workspace_id.clone(),
        TEST_HOST_VERSION,
        ServerConfig::default(),
    )
    .expect("child bind server");
    let epoch = server.epoch();
    let pipe_name = server.pipe_name().to_string();
    let shutdown = server.shutdown_handle();
    write_ready(&ready, &format!("pipe={pipe_name}\nepoch={epoch}\n"));
    let watchdog_shutdown = shutdown.clone();
    let _watchdog = thread::spawn(move || {
        thread::sleep(Duration::from_millis(watchdog_ms));
        if watchdog_shutdown.shutdown().is_err() {
            std::process::exit(1);
        }
    });
    let handler_workspace = workspace_id;
    let result = server.serve(move |request| {
        default_handler(request, &handler_workspace, epoch, TEST_HOST_VERSION)
    });
    assert!(result.is_ok(), "child server failed: {result:?}");
}

#[test]
fn stale_lock_file_is_recovered_and_epoch_advances() {
    let workspace = TempWorkspace::new("stale-lock");
    let state_dir = workspace.path().join(".autov");
    fs::create_dir_all(&state_dir).expect("create state directory");
    let stale_lock = state_dir.join("host.lock");
    fs::write(&stale_lock, b"stale content that is not ownership proof")
        .expect("write stale lock file");

    let first = HostSession::acquire(workspace.path()).expect("recover stale lock file");
    assert_eq!(first.epoch(), 1);
    assert_eq!(
        first.lock_path().file_name().and_then(|name| name.to_str()),
        Some("host.lock")
    );
    assert_eq!(
        fs::read_to_string(first.epoch_path()).expect("read epoch file"),
        "1\n"
    );
    assert!(
        stale_lock.is_file(),
        "lock file is intentionally left in place"
    );
    drop(first);

    let second = HostSession::acquire(workspace.path()).expect("reacquire free workspace");
    assert_eq!(second.epoch(), 2);
    assert_eq!(
        fs::read_to_string(second.epoch_path()).expect("read advanced epoch file"),
        "2\n"
    );
    drop(second);
}

#[test]
fn second_live_host_is_rejected_without_advancing_epoch() {
    let workspace = TempWorkspace::new("second-host");
    let first = HostSession::acquire(workspace.path()).expect("first host acquires workspace");
    assert_eq!(first.epoch(), 1);
    let epoch_path = first.epoch_path().to_path_buf();

    let error = HostSession::acquire(workspace.path()).expect_err("second host must be rejected");
    assert!(matches!(error, HostError::AlreadyRunning { .. }));
    assert_eq!(error.code(), ErrorCode::HostAlreadyRunning);
    assert_eq!(error.to_core_error().code, ErrorCode::HostAlreadyRunning);
    assert_eq!(
        fs::read_to_string(&epoch_path).expect("read epoch after rejected host"),
        "1\n",
        "a rejected host must not advance the epoch"
    );
    drop(first);

    let third = HostSession::acquire(workspace.path()).expect("workspace is free after drop");
    assert_eq!(third.epoch(), 2);
    drop(third);
}

#[test]
fn workspaces_have_isolated_locks_epochs_and_pipes() {
    let first_workspace = TempWorkspace::new("isolation-first");
    let second_workspace = TempWorkspace::new("isolation-second");
    let first =
        HostSession::acquire(first_workspace.path()).expect("first workspace acquires its lock");
    let second =
        HostSession::acquire(second_workspace.path()).expect("second workspace acquires its lock");

    assert_eq!(first.epoch(), 1);
    assert_eq!(second.epoch(), 1);
    assert_ne!(first.workspace_dir(), second.workspace_dir());
    assert_ne!(first.lock_path(), second.lock_path());
    assert_ne!(first.epoch_path(), second.epoch_path());
    assert_ne!(
        workspace_pipe_name(first.workspace_dir()).expect("first workspace pipe"),
        workspace_pipe_name(second.workspace_dir()).expect("second workspace pipe")
    );
    drop(second);
    drop(first);
}

#[test]
fn canonical_workspace_alias_contends_for_the_same_lock() {
    let workspace = TempWorkspace::new("canonical-alias");
    fs::create_dir_all(workspace.path().join("child")).expect("create alias child");
    let alias = workspace.path().join("child").join("..");

    let first = HostSession::acquire(workspace.path()).expect("canonical workspace acquires lock");
    let error =
        HostSession::acquire(&alias).expect_err("canonical alias must contend for the same lock");
    assert!(matches!(error, HostError::AlreadyRunning { .. }));
    assert_eq!(
        workspace_pipe_name(workspace.path()).expect("canonical workspace pipe"),
        workspace_pipe_name(&alias).expect("alias workspace pipe")
    );
    drop(first);

    let second = HostSession::acquire(&alias).expect("alias acquires the released workspace");
    assert_eq!(second.epoch(), 2);
    assert_eq!(
        second.workspace_dir(),
        fs::canonicalize(workspace.path()).expect("canonical workspace path")
    );
}

#[test]
fn state_directory_junction_escaping_workspace_is_rejected() {
    let root = TempWorkspace::new("state-escape");
    let workspace = root.path().join("workspace");
    let outside = root.path().join("outside");
    fs::create_dir_all(&workspace).expect("create workspace");
    fs::create_dir_all(&outside).expect("create outside directory");
    let link = workspace.join(".autov");
    let output = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&link)
        .arg(&outside)
        .output()
        .expect("run mklink /J");
    assert!(
        output.status.success(),
        "mklink /J failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let error = HostSession::acquire(&workspace)
        .expect_err("a state-directory junction outside the workspace must fail closed");
    assert!(
        matches!(error, HostError::InvalidWorkspace(_)),
        "unexpected error: {error:?}"
    );
    assert!(!outside.join("host.lock").exists());
    assert!(!outside.join(INSTANCE_EPOCH_FILE_NAME).exists());
    let _ = fs::remove_dir(&link);
}

#[test]
fn corrupt_epoch_fails_closed_and_releases_lock() {
    let workspace = TempWorkspace::new("corrupt-epoch");
    let state_dir = workspace.path().join(".autov");
    fs::create_dir_all(&state_dir).expect("create state directory");
    let epoch_path = state_dir.join(INSTANCE_EPOCH_FILE_NAME);
    fs::write(&epoch_path, b"not-a-number\n").expect("write corrupt epoch");

    let error = HostSession::acquire(workspace.path()).expect_err("corrupt epoch must fail closed");
    assert!(matches!(error, HostError::CorruptEpoch { .. }));
    assert_eq!(error.code(), ErrorCode::Io);

    fs::write(&epoch_path, b"7\n").expect("repair epoch file");
    let session = HostSession::acquire(workspace.path())
        .expect("lock must be released after a failed acquisition");
    assert_eq!(session.epoch(), 8);
    drop(session);
}

#[test]
fn killed_holder_process_releases_lock_and_next_epoch_advances() {
    let workspace = TempWorkspace::new("killed-holder");
    let ready = workspace.path().join("ready");
    let mut holder = spawn_child(
        "child_lock_holder_entry",
        "lock-holder",
        workspace.path(),
        Some(&ready),
        None,
        30_000,
    );
    assert!(
        wait_for_file(&ready, Duration::from_secs(10)),
        "child lock holder did not become ready"
    );
    assert_eq!(read_ready(&ready), "acquired 1");

    let error = HostSession::acquire(workspace.path())
        .expect_err("parent must be excluded while the child holds the OS lock");
    assert!(matches!(error, HostError::AlreadyRunning { .. }));

    holder.kill();
    let session = HostSession::acquire(workspace.path())
        .expect("the OS releases the lock when the owning process is killed");
    assert_eq!(session.epoch(), 2);
    drop(session);
}

#[test]
fn two_contending_processes_have_exactly_one_host() {
    let workspace = TempWorkspace::new("contention");
    let gate = workspace.path().join("gate");
    let ready_a = workspace.path().join("ready-a");
    let ready_b = workspace.path().join("ready-b");
    let mut first = spawn_child(
        "child_lock_holder_entry",
        "lock-holder",
        workspace.path(),
        Some(&ready_a),
        Some(&gate),
        30_000,
    );
    let mut second = spawn_child(
        "child_lock_holder_entry",
        "lock-holder",
        workspace.path(),
        Some(&ready_b),
        Some(&gate),
        30_000,
    );
    fs::write(&gate, b"go").expect("open start gate");
    assert!(
        wait_for_file(&ready_a, Duration::from_secs(10)),
        "first contender did not report"
    );
    assert!(
        wait_for_file(&ready_b, Duration::from_secs(10)),
        "second contender did not report"
    );
    let results = [read_ready(&ready_a), read_ready(&ready_b)];
    let acquired = results
        .iter()
        .filter(|result| result.starts_with("acquired "))
        .count();
    let locked = results
        .iter()
        .filter(|result| result.as_str() == "locked")
        .count();
    assert_eq!(acquired, 1, "results: {results:?}");
    assert_eq!(locked, 1, "results: {results:?}");
    assert!(
        results.iter().any(|result| result == "acquired 1"),
        "the winner must start at epoch 1: {results:?}"
    );

    first.kill();
    second.kill();
    let session =
        HostSession::acquire(workspace.path()).expect("workspace is free after killing contenders");
    assert_eq!(session.epoch(), 2);
    drop(session);
}

#[test]
fn handshake_and_json_round_trip_over_named_pipe() {
    let workspace = TempWorkspace::new("round-trip");
    let server = start_default_server(workspace.path());
    assert!(server.pipe_name.starts_with(r"\\.\pipe\autov-host-"));
    assert_eq!(server.epoch, 1);

    let mut client = connect_workspace_client(
        workspace.path(),
        Some(server.epoch),
        client_config(Duration::from_secs(5), Duration::from_secs(5)),
    );
    assert_eq!(client.instance_epoch(), server.epoch);
    assert_eq!(client.pipe_name(), server.pipe_name);

    let info = expect_info(
        client.request(&HostRequest::Info).expect("info request"),
        server.epoch,
    );
    assert_eq!(info.workspace_id, test_workspace_id());

    let structured = client
        .request(&HostRequest::GetJob {
            job_id: JobId::new("job-missing").expect("job id"),
        })
        .expect("structured error request");
    match structured {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::UnsupportedOperation),
        other => panic!("expected structured error response, got {other:?}"),
    }
    drop(client);

    // The sequential accept loop must serve another client after the first closes.
    let mut second = connect_workspace_client(
        workspace.path(),
        None,
        client_config(Duration::from_secs(5), Duration::from_secs(5)),
    );
    assert_eq!(second.instance_epoch(), server.epoch);
    expect_info(
        second
            .request(&HostRequest::Info)
            .expect("second client info"),
        server.epoch,
    );
    drop(second);

    server.stop();
    let session = HostSession::acquire(workspace.path()).expect("workspace released by shutdown");
    assert_eq!(session.epoch(), 2);
    drop(session);
}

fn assert_handshake_rejected(
    workspace: &Path,
    request: &HostHandshakeRequest,
    expected: ErrorCode,
) {
    let config = client_config(Duration::from_secs(5), Duration::from_secs(5));
    let error = HostClient::connect(workspace, request, config)
        .err()
        .expect("handshake must be rejected");
    let response = error
        .handshake_response()
        .unwrap_or_else(|| panic!("expected handshake rejection, got: {error}"));
    assert!(!response.accepted);
    let core = response
        .error
        .as_ref()
        .expect("rejection must carry a structured error");
    assert_eq!(core.code, expected);
    assert_eq!(core.code.as_str(), expected.as_str());
}

#[test]
fn handshake_rejects_workspace_protocol_and_stale_epoch() {
    let workspace = TempWorkspace::new("rejections");
    let server = start_default_server(workspace.path());
    let workspace_id = test_workspace_id();
    let epoch = server.epoch;

    assert_handshake_rejected(
        workspace.path(),
        &handshake_request(
            &WorkspaceId::new("other-workspace").expect("other workspace id"),
            HOST_PROTOCOL_VERSION,
            None,
        ),
        ErrorCode::WorkspaceMismatch,
    );
    assert_handshake_rejected(
        workspace.path(),
        &handshake_request(&workspace_id, HOST_PROTOCOL_VERSION + 1, None),
        ErrorCode::ProtocolMismatch,
    );
    assert_handshake_rejected(
        workspace.path(),
        &handshake_request(&workspace_id, HOST_PROTOCOL_VERSION - 1, None),
        ErrorCode::ProtocolMismatch,
    );
    assert_handshake_rejected(
        workspace.path(),
        &handshake_request(&workspace_id, HOST_PROTOCOL_VERSION, Some(epoch - 1)),
        ErrorCode::StaleEpoch,
    );

    // The server must still accept a valid handshake from the same workspace.
    let mut client = connect_workspace_client(
        workspace.path(),
        Some(epoch),
        client_config(Duration::from_secs(5), Duration::from_secs(5)),
    );
    expect_info(
        client
            .request(&HostRequest::Info)
            .expect("info after rejections"),
        epoch,
    );
    drop(client);
    server.stop();
}

#[test]
fn client_connect_timeout_without_server_is_bounded() {
    let workspace = TempWorkspace::new("no-server");
    let pipe_name = workspace_pipe_name(workspace.path()).expect("derive workspace pipe name");
    assert!(pipe_name.starts_with(r"\\.\pipe\autov-host-"));
    let request = handshake_request(&test_workspace_id(), HOST_PROTOCOL_VERSION, Some(1));
    let config = ClientConfig {
        connect_timeout: Duration::from_millis(300),
        handshake_timeout: Duration::from_millis(300),
        request_timeout: Duration::from_millis(300),
        max_frame_bytes: DEFAULT_MAX_FRAME_BYTES,
    };
    let started = Instant::now();
    let error = HostClient::connect(workspace.path(), &request, config)
        .err()
        .expect("connect must time out without a server");
    let elapsed = started.elapsed();
    assert!(
        matches!(error, TransportError::ConnectTimeout { .. }),
        "unexpected error: {error}"
    );
    assert!(
        elapsed < Duration::from_secs(5),
        "connect timeout was not bounded: {elapsed:?}"
    );
}

#[test]
fn client_request_timeout_is_bounded_when_handler_is_slow() {
    let workspace = TempWorkspace::new("request-timeout");
    let server = start_server(
        workspace.path(),
        test_workspace_id(),
        TEST_HOST_VERSION,
        ServerConfig::default(),
        |workspace_id, epoch, host_version| {
            Box::new(move |request| {
                if matches!(request, HostRequest::Info) {
                    thread::sleep(Duration::from_millis(700));
                }
                default_handler(request, &workspace_id, epoch, &host_version)
            })
        },
    );
    let mut client = connect_workspace_client(
        workspace.path(),
        Some(server.epoch),
        ClientConfig {
            connect_timeout: Duration::from_secs(5),
            handshake_timeout: Duration::from_secs(5),
            request_timeout: Duration::from_millis(120),
            max_frame_bytes: DEFAULT_MAX_FRAME_BYTES,
        },
    );
    let started = Instant::now();
    let error = client
        .request(&HostRequest::Info)
        .expect_err("slow handler must hit the client timeout");
    let elapsed = started.elapsed();
    assert!(
        matches!(error, TransportError::Timeout { .. }),
        "unexpected error: {error}"
    );
    assert!(
        elapsed < Duration::from_secs(2),
        "request timeout was not bounded: {elapsed:?}"
    );
    drop(client);
    server.stop();
}

fn raw_connect(pipe_name: &str) -> BufReader<File> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match OpenOptions::new().read(true).write(true).open(pipe_name) {
            Ok(file) => return BufReader::new(file),
            Err(error) => {
                if Instant::now() >= deadline {
                    panic!("open raw pipe {pipe_name}: {error}");
                }
                thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

fn write_raw_line(reader: &mut BufReader<File>, line: &str) {
    let file = reader.get_mut();
    file.write_all(line.as_bytes())
        .expect("write raw frame bytes");
    file.write_all(b"\n").expect("write raw frame newline");
    file.flush().expect("flush raw frame");
}

fn read_raw_line(reader: &mut BufReader<File>) -> String {
    let mut line = String::new();
    let read = reader.read_line(&mut line).expect("read raw frame line");
    assert!(read > 0, "raw pipe closed unexpectedly");
    line
}

fn raw_handshake(reader: &mut BufReader<File>, workspace_id: &WorkspaceId, epoch: u64) {
    let request = handshake_request(workspace_id, HOST_PROTOCOL_VERSION, Some(epoch));
    let encoded = serde_json::to_string(&request).expect("encode handshake");
    write_raw_line(reader, &encoded);
    let response: HostHandshakeResponse =
        serde_json::from_str(read_raw_line(reader).trim_end()).expect("decode handshake response");
    assert!(response.accepted, "raw handshake was rejected");
    assert_eq!(response.instance_epoch, epoch);
}

#[test]
fn malformed_and_oversized_frames_are_isolated_to_their_connection() {
    let workspace = TempWorkspace::new("malformed-frames");
    let server = start_server(
        workspace.path(),
        test_workspace_id(),
        TEST_HOST_VERSION,
        ServerConfig {
            handshake_timeout: Duration::from_secs(5),
            request_timeout: Duration::from_secs(5),
            max_frame_bytes: 512,
        },
        |workspace_id, epoch, host_version| {
            Box::new(move |request| default_handler(request, &workspace_id, epoch, &host_version))
        },
    );
    let workspace_id = test_workspace_id();

    // Malformed handshake: structured rejection, then the connection closes.
    let mut bad_handshake = raw_connect(&server.pipe_name);
    write_raw_line(&mut bad_handshake, "{ not json");
    let response: HostHandshakeResponse =
        serde_json::from_str(read_raw_line(&mut bad_handshake).trim_end())
            .expect("decode malformed handshake response");
    assert!(!response.accepted);
    assert_eq!(
        response.error.as_ref().map(|error| error.code),
        Some(ErrorCode::InvalidInput)
    );
    drop(bad_handshake);

    // A malformed request keeps the connection open and returns a structured error.
    let mut raw = raw_connect(&server.pipe_name);
    raw_handshake(&mut raw, &workspace_id, server.epoch);
    write_raw_line(&mut raw, "{ not json");
    let response: HostResponse =
        serde_json::from_str(read_raw_line(&mut raw).trim_end()).expect("decode error response");
    match response {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::InvalidInput),
        other => panic!("expected structured error, got {other:?}"),
    }
    write_raw_line(
        &mut raw,
        &serde_json::to_string(&HostRequest::Info).expect("encode info request"),
    );
    let response: HostResponse =
        serde_json::from_str(read_raw_line(&mut raw).trim_end()).expect("decode info response");
    expect_info(response, server.epoch);

    // Oversized frame: the server responds with an error and closes that connection.
    let oversized = format!(r#"{{"method":"info","padding":"{}"}}"#, "x".repeat(1_000));
    write_raw_line(&mut raw, &oversized);
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut line = String::new();
        let outcome = raw.read_line(&mut line).map(|read| (read, line));
        let _ = sender.send(outcome);
    });
    let outcome = receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("server did not answer oversized frame");
    let (read, line) = outcome.expect("read oversized frame response");
    assert!(
        read > 0,
        "server closed without a structured oversized-frame error"
    );
    let response: HostResponse =
        serde_json::from_str(line.trim_end()).expect("decode oversized-frame response");
    match response {
        HostResponse::Error(error) => assert_eq!(error.code, ErrorCode::InvalidInput),
        other => panic!("expected structured error, got {other:?}"),
    }

    // The accept loop must continue with a normal client after all three cases.
    let mut client = connect_workspace_client(
        workspace.path(),
        Some(server.epoch),
        client_config(Duration::from_secs(5), Duration::from_secs(5)),
    );
    expect_info(
        client
            .request(&HostRequest::Info)
            .expect("info after malformed traffic"),
        server.epoch,
    );
    drop(client);
    server.stop();
}

#[test]
fn client_disconnect_and_partial_frame_do_not_stop_the_server() {
    let workspace = TempWorkspace::new("disconnect");
    let server = start_default_server(workspace.path());

    // Disconnect before the handshake completes.
    drop(raw_connect(&server.pipe_name));

    // Disconnect in the middle of a request frame.
    let mut raw = raw_connect(&server.pipe_name);
    raw_handshake(&mut raw, &test_workspace_id(), server.epoch);
    write_raw_line(&mut raw, r#"{"method":"info""#);
    drop(raw);

    let mut client = connect_workspace_client(
        workspace.path(),
        Some(server.epoch),
        client_config(Duration::from_secs(5), Duration::from_secs(5)),
    );
    expect_info(
        client
            .request(&HostRequest::Info)
            .expect("info after client disconnects"),
        server.epoch,
    );
    drop(client);
    server.stop();
}

fn ace_trustees(sddl: &str) -> Vec<&str> {
    let mut trustees = Vec::new();
    let mut rest = sddl;
    while let Some(index) = rest.find(";;;") {
        let after = &rest[index + 3..];
        let end = after.find(')').unwrap_or(after.len());
        trustees.push(&after[..end]);
        rest = &after[end..];
    }
    trustees
}

#[test]
fn pipe_security_descriptor_is_owner_only() {
    // Cross-user access denial is not exercised here: this verifies the live
    // pipe's protected DACL and owner, not a second-user login attempt.
    let workspace = TempWorkspace::new("security");
    let server = start_default_server(workspace.path());
    let sid = current_user_sid().expect("current user SID");
    let sddl = &server.security_sddl;
    assert!(
        sddl.contains(&format!("O:{sid}")),
        "pipe owner is not the current user: {sddl}"
    );
    assert!(
        sddl.contains("D:P"),
        "pipe DACL is not a protected DACL: {sddl}"
    );
    let trustees = ace_trustees(sddl);
    assert!(
        !trustees.is_empty(),
        "pipe DACL has no access-allowed ACE: {sddl}"
    );
    assert!(
        trustees.iter().all(|trustee| *trustee == sid),
        "pipe DACL grants access to a non-owner SID: {sddl}"
    );
    for broad_ace in [";;;WD", ";;;BU", ";;;AU", ";;;AN", ";;;BG", ";;;SY"] {
        assert!(
            !sddl.contains(broad_ace),
            "pipe DACL contains broad ACE {broad_ace}: {sddl}"
        );
    }
    server.stop();
}

#[test]
fn server_process_stops_on_watchdog_and_releases_the_workspace_lock() {
    let workspace = TempWorkspace::new("watchdog");
    let ready = workspace.path().join("server-ready");
    let mut child = spawn_child(
        "child_server_entry",
        "server",
        workspace.path(),
        Some(&ready),
        None,
        2_000,
    );
    assert!(
        wait_for_file(&ready, Duration::from_secs(10)),
        "child server did not become ready"
    );
    let ready_text = read_ready(&ready);
    let pipe_name = ready_field(&ready_text, "pipe");
    let epoch = ready_field(&ready_text, "epoch")
        .parse::<u64>()
        .expect("parse child epoch");
    assert!(pipe_name.starts_with(r"\\.\pipe\autov-host-"));

    let request = handshake_request(&test_workspace_id(), HOST_PROTOCOL_VERSION, Some(epoch));
    let mut client = HostClient::connect(workspace.path(), &request, ClientConfig::default())
        .expect("connect to child server");
    expect_info(
        client
            .request(&HostRequest::Info)
            .expect("child server info"),
        epoch,
    );
    drop(client);

    let status = child.wait_with_timeout(Duration::from_secs(10));
    assert!(
        status.success(),
        "child server watchdog shutdown failed: {status:?}"
    );
    let session =
        HostSession::acquire(workspace.path()).expect("workspace released after watchdog shutdown");
    assert_eq!(session.epoch(), epoch + 1);
    drop(session);
}

#[test]
fn killed_server_process_releases_the_workspace_lock_without_orphan() {
    let workspace = TempWorkspace::new("killed-server");
    let ready = workspace.path().join("server-ready");
    let mut child = spawn_child(
        "child_server_entry",
        "server",
        workspace.path(),
        Some(&ready),
        None,
        60_000,
    );
    assert!(
        wait_for_file(&ready, Duration::from_secs(10)),
        "child server did not become ready"
    );
    let ready_text = read_ready(&ready);
    let epoch = ready_field(&ready_text, "epoch")
        .parse::<u64>()
        .expect("parse child epoch");

    let error = HostSession::acquire(workspace.path())
        .expect_err("parent host must be excluded while child server holds the lock");
    assert!(matches!(error, HostError::AlreadyRunning { .. }));

    child.kill();
    let session = HostSession::acquire(workspace.path())
        .expect("killed server process releases the workspace lock");
    assert_eq!(session.epoch(), epoch + 1);
    drop(session);
}

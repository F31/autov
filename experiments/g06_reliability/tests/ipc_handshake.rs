#![cfg(windows)]

use autov_g06_reliability::{workspace_pipe_name, WorkspaceHost, HANDSHAKE_PROTOCOL_VERSION};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

static NEXT_WORKSPACE_ID: AtomicU64 = AtomicU64::new(0);
const IPC_PROBE: &str = env!("CARGO_BIN_EXE_g06_ipc_probe");

struct TempWorkspace {
    path: PathBuf,
}

impl TempWorkspace {
    fn new(test_name: &str) -> Self {
        let id = NEXT_WORKSPACE_ID.fetch_add(1, Ordering::Relaxed);
        let mut path = std::env::temp_dir();
        path.push(format!(
            "autov-g06-ipc-{test_name}-{}-{id}",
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

    fn wait_with_timeout(&mut self, timeout: Duration) -> ExitStatus {
        let deadline = Instant::now() + timeout;
        loop {
            match self.child.try_wait().expect("poll child process") {
                Some(status) => return status,
                None => {
                    if Instant::now() >= deadline {
                        let _ = self.child.kill();
                        panic!("child process did not exit within {timeout:?}");
                    }
                    thread::sleep(Duration::from_millis(5));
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

#[derive(Debug, Clone)]
struct ServerInfo {
    pipe: String,
    epoch: u64,
    user_sid: String,
    sddl: String,
}

struct ServerHandle {
    guard: ChildGuard,
    info: ServerInfo,
}

impl ServerHandle {
    fn wait_success(&mut self) -> ExitStatus {
        let status = self.guard.wait_with_timeout(Duration::from_secs(10));
        assert!(status.success(), "server exited with {status:?}");
        status
    }
}

fn wait_for_file(path: &Path, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if path.is_file() {
            return true;
        }
        thread::sleep(Duration::from_millis(5));
    }
    path.is_file()
}

fn parse_ready(text: &str) -> ServerInfo {
    let field = |name: &str| -> String {
        text.lines()
            .find_map(|line| line.strip_prefix(&format!("{name}=")).map(str::to_string))
            .unwrap_or_else(|| panic!("missing {name} in ready file: {text}"))
    };
    let sddl_error = field("sddl_error");
    assert!(
        sddl_error.is_empty(),
        "server could not query pipe security descriptor: {sddl_error}"
    );
    let epoch = field("epoch").parse::<u64>().expect("parse server epoch");
    ServerInfo {
        pipe: field("pipe"),
        epoch,
        user_sid: field("user_sid"),
        sddl: field("sddl"),
    }
}

fn start_server(workspace: &Path, workspace_id: &str, ready_name: &str) -> ServerHandle {
    let ready = workspace.join(ready_name);
    let _ = fs::remove_file(&ready);
    let child = Command::new(IPC_PROBE)
        .arg("server")
        .arg(workspace)
        .arg(workspace_id)
        .arg(&ready)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn IPC server");
    let guard = ChildGuard::new(child);
    assert!(
        wait_for_file(&ready, Duration::from_secs(10)),
        "IPC server did not become ready"
    );
    let text = fs::read_to_string(&ready).expect("read server ready file");
    let info = parse_ready(&text);
    ServerHandle { guard, info }
}

fn run_client(
    pipe_name: &str,
    workspace_id: &str,
    protocol_version: u16,
    host_epoch: u64,
    connect_timeout_ms: u64,
    result_file: &Path,
) -> (ExitStatus, String) {
    let _ = fs::remove_file(result_file);
    let child = Command::new(IPC_PROBE)
        .arg("client")
        .arg(pipe_name)
        .arg(workspace_id)
        .arg(protocol_version.to_string())
        .arg(host_epoch.to_string())
        .arg(connect_timeout_ms.to_string())
        .arg(result_file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn IPC client");
    let mut guard = ChildGuard::new(child);
    assert!(
        wait_for_file(result_file, Duration::from_secs(10)),
        "IPC client did not write a result"
    );
    let result = fs::read_to_string(result_file)
        .expect("read client result")
        .trim()
        .to_string();
    let status = guard.wait_with_timeout(Duration::from_secs(10));
    (status, result)
}

#[test]
fn handshake_accepts_matching_workspace_protocol_and_epoch() {
    let workspace = TempWorkspace::new("success");
    let mut server = start_server(workspace.path(), "workspace-alpha", "ready-success");
    let info = server.info.clone();
    assert_eq!(info.epoch, 1);
    assert!(info.pipe.starts_with(r"\\.\pipe\autov-g06-"));
    assert!(
        info.sddl.contains(&format!(";;;{}", info.user_sid)),
        "pipe SDDL does not grant the current user SID: {}",
        info.sddl
    );
    for broad_ace in [";;;WD", ";;;BU", ";;;AU", ";;;AN", ";;;BG"] {
        assert!(
            !info.sddl.contains(broad_ace),
            "pipe SDDL contains a broad ACE {broad_ace}: {}",
            info.sddl
        );
    }

    let result_file = workspace.path().join("client-success");
    let (status, result) = run_client(
        &info.pipe,
        "workspace-alpha",
        HANDSHAKE_PROTOCOL_VERSION,
        info.epoch,
        5_000,
        &result_file,
    );
    assert!(status.success(), "client failed: {status:?}");
    assert_eq!(
        result,
        format!(
            "accepted protocol={} epoch={}",
            HANDSHAKE_PROTOCOL_VERSION, info.epoch
        )
    );
    let server_status = server.wait_success();
    println!(
        "ipc success: pipe={} epoch={} user_sid={} sddl={} result={} server_exit={:?}",
        info.pipe,
        info.epoch,
        info.user_sid,
        info.sddl,
        result,
        server_status.code()
    );

    let host = WorkspaceHost::open(workspace.path())
        .expect("server should release workspace host lock after close");
    assert_eq!(host.epoch(), 2);
}

#[test]
fn handshake_rejects_wrong_workspace() {
    let workspace = TempWorkspace::new("wrong-workspace");
    let mut server = start_server(workspace.path(), "workspace-alpha", "ready-wrong-workspace");
    let info = server.info.clone();
    let result_file = workspace.path().join("client-wrong-workspace");
    let (status, result) = run_client(
        &info.pipe,
        "workspace-beta",
        HANDSHAKE_PROTOCOL_VERSION,
        info.epoch,
        5_000,
        &result_file,
    );
    assert!(status.success(), "client failed: {status:?}");
    assert_eq!(result, "rejected workspace_mismatch");
    let _ = server.wait_success();
    println!("ipc wrong workspace: result={result}");
}

#[test]
fn handshake_rejects_unsupported_protocol() {
    let workspace = TempWorkspace::new("unsupported-protocol");
    let mut server = start_server(
        workspace.path(),
        "workspace-alpha",
        "ready-unsupported-protocol",
    );
    let info = server.info.clone();
    let result_file = workspace.path().join("client-unsupported-protocol");
    let (status, result) = run_client(
        &info.pipe,
        "workspace-alpha",
        HANDSHAKE_PROTOCOL_VERSION + 1,
        info.epoch,
        5_000,
        &result_file,
    );
    assert!(status.success(), "client failed: {status:?}");
    assert_eq!(result, "rejected unsupported_protocol");
    let _ = server.wait_success();
    println!("ipc unsupported protocol: result={result}");
}

#[test]
fn handshake_rejects_stale_epoch_after_host_rotation() {
    let workspace = TempWorkspace::new("stale-epoch");
    let stale_epoch = {
        let host = WorkspaceHost::open(workspace.path()).expect("advance workspace epoch");
        host.epoch()
    };
    assert_eq!(stale_epoch, 1);

    let mut server = start_server(workspace.path(), "workspace-alpha", "ready-stale-epoch");
    let info = server.info.clone();
    assert_eq!(info.epoch, 2);
    let result_file = workspace.path().join("client-stale-epoch");
    let (status, result) = run_client(
        &info.pipe,
        "workspace-alpha",
        HANDSHAKE_PROTOCOL_VERSION,
        stale_epoch,
        5_000,
        &result_file,
    );
    assert!(status.success(), "client failed: {status:?}");
    assert_eq!(result, "rejected stale_epoch");
    let _ = server.wait_success();
    println!(
        "ipc stale epoch: server_epoch={} stale_epoch={} result={result}",
        info.epoch, stale_epoch
    );
}

#[test]
fn client_times_out_without_server_and_leaves_no_orphan() {
    let workspace = TempWorkspace::new("no-server");
    let pipe_name = workspace_pipe_name(workspace.path()).expect("derive workspace pipe name");
    let result_file = workspace.path().join("client-timeout");
    let started = Instant::now();
    let (status, result) = run_client(
        &pipe_name,
        "workspace-alpha",
        HANDSHAKE_PROTOCOL_VERSION,
        1,
        300,
        &result_file,
    );
    let elapsed = started.elapsed();
    assert!(!status.success(), "client must fail without a server");
    assert_eq!(result, "error connect_timeout");
    assert!(
        elapsed < Duration::from_secs(5),
        "connect timeout was not bounded: {elapsed:?}"
    );
    println!(
        "ipc no-server timeout: result={result} exit={:?} elapsed_ms={}",
        status.code(),
        elapsed.as_millis()
    );
}

use autov_g06_reliability::{
    claim_node_attempt, create_job_with_node, open_workspace_connection, unix_time_ms, HostError,
    WorkspaceHost,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

static NEXT_WORKSPACE_ID: AtomicU64 = AtomicU64::new(0);
const PROBE_BINARY: &str = env!("CARGO_BIN_EXE_g06_host_probe");

struct TempWorkspace {
    path: PathBuf,
}

impl TempWorkspace {
    fn new(test_name: &str) -> Self {
        let id = NEXT_WORKSPACE_ID.fetch_add(1, Ordering::Relaxed);
        let mut path = std::env::temp_dir();
        path.push(format!(
            "autov-g06-host-{test_name}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp workspace");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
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
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        self.kill();
    }
}

fn spawn_hold(workspace: &Path, gate: &Path, ready: &Path) -> ChildGuard {
    let child = Command::new(PROBE_BINARY)
        .arg("hold")
        .arg(workspace)
        .arg(gate)
        .arg(ready)
        .arg("30000")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn host probe process");
    ChildGuard::new(child)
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

fn read_ready(path: &Path) -> String {
    fs::read_to_string(path)
        .expect("read ready file")
        .trim()
        .to_string()
}

#[test]
fn host_lock_excludes_second_owner_and_persists_epoch() {
    let workspace = TempWorkspace::new("exclusive");
    let first = WorkspaceHost::open(workspace.path()).expect("first host acquires workspace");
    assert_eq!(first.epoch(), 1);
    assert!(!first.instance_id().is_empty());
    let first_instance_id = first.instance_id().to_string();

    let lock_path = workspace.path().join(".autov").join("host.lock");
    assert!(lock_path.is_file(), "lock file should exist while held");

    let error = WorkspaceHost::open(workspace.path()).expect_err("second host must be locked out");
    assert!(matches!(error, HostError::WorkspaceLocked { .. }));

    let connection = open_workspace_connection(workspace.path()).expect("open workspace database");
    let epoch: i64 = connection
        .query_row(
            "SELECT epoch FROM workspace_host WHERE singleton = 1",
            [],
            |row| row.get(0),
        )
        .expect("read persisted host epoch");
    assert_eq!(epoch, 1, "a rejected host must not advance the epoch");
    drop(connection);

    drop(first);
    assert!(
        lock_path.is_file(),
        "the leftover lock file is not ownership proof"
    );
    let second = WorkspaceHost::open(workspace.path()).expect("workspace is free after drop");
    assert_eq!(second.epoch(), 2);
    assert_ne!(second.instance_id(), first_instance_id);
}

#[test]
fn child_process_holds_lock_until_killed() {
    let workspace = TempWorkspace::new("child-hold");
    let ready = workspace.join("ready");
    let mut holder = spawn_hold(workspace.path(), Path::new("-"), &ready);
    assert!(
        wait_for_file(&ready, Duration::from_secs(10)),
        "child host did not become ready"
    );
    assert_eq!(read_ready(&ready), "acquired 1");

    let error = WorkspaceHost::open(workspace.path())
        .expect_err("parent host must be excluded while child holds the lock");
    assert!(matches!(error, HostError::WorkspaceLocked { .. }));

    holder.kill();
    let host = WorkspaceHost::open(workspace.path())
        .expect("OS releases the lock when the owning process is killed");
    assert_eq!(host.epoch(), 2);
}

#[test]
fn two_processes_contending_for_workspace_have_exactly_one_host() {
    let workspace = TempWorkspace::new("contend");
    let gate = workspace.join("gate");
    let ready_a = workspace.join("ready-a");
    let ready_b = workspace.join("ready-b");
    let mut children = vec![
        spawn_hold(workspace.path(), &gate, &ready_a),
        spawn_hold(workspace.path(), &gate, &ready_b),
    ];

    fs::write(&gate, "go").expect("open start gate");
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

    for child in &mut children {
        child.kill();
    }
    let host =
        WorkspaceHost::open(workspace.path()).expect("workspace is free after killing contenders");
    assert_eq!(host.epoch(), 2);
}

#[test]
fn old_host_epoch_is_rejected_across_processes() {
    let workspace = TempWorkspace::new("stale-epoch");
    let (old_token, job_id, node_id) = {
        let host = WorkspaceHost::open(workspace.path()).expect("first host");
        assert_eq!(host.epoch(), 1);
        let mut connection =
            open_workspace_connection(workspace.path()).expect("open workspace database");
        create_job_with_node(&mut connection, host.epoch(), "job-1", "node-1").expect("seed job");
        let now = unix_time_ms();
        let lease = claim_node_attempt(
            &mut connection,
            host.epoch(),
            "job-1",
            "node-1",
            now,
            60_000,
        )
        .expect("claim initial lease");
        assert_eq!(lease.token.host_epoch, 1);
        assert_eq!(lease.token.attempt_no, 1);
        assert_eq!(lease.token.lease_epoch, 1);
        (lease.token, "job-1".to_string(), "node-1".to_string())
    };

    let new_host = WorkspaceHost::open(workspace.path()).expect("second host");
    assert_eq!(new_host.epoch(), 2);

    let stale_result = workspace.join("stale-result");
    run_submit(
        workspace.path(),
        &stale_result,
        &old_token,
        "sha256:stale-result",
    );
    assert_eq!(read_ready(&stale_result), "error old_host_epoch");

    let connection = open_workspace_connection(workspace.path()).expect("open workspace database");
    let job_state: String = connection
        .query_row(
            "SELECT state FROM jobs WHERE job_id = ?1",
            [&job_id],
            |row| row.get(0),
        )
        .expect("read job state");
    let attempt_state: String = connection
        .query_row(
            "SELECT state FROM job_attempts
             WHERE job_id = ?1 AND plan_node_id = ?2 AND attempt_no = 1",
            [&job_id, &node_id],
            |row| row.get(0),
        )
        .expect("read attempt state");
    let result_hash: Option<String> = connection
        .query_row(
            "SELECT result_hash FROM job_attempts
             WHERE job_id = ?1 AND plan_node_id = ?2 AND attempt_no = 1",
            [&job_id, &node_id],
            |row| row.get(0),
        )
        .expect("read attempt result");
    assert_eq!(job_state, "running", "stale result must not change the job");
    assert_eq!(attempt_state, "running");
    assert_eq!(result_hash, None);
    drop(connection);

    let mut current_connection =
        open_workspace_connection(workspace.path()).expect("open workspace database");
    let current_lease = claim_node_attempt(
        &mut current_connection,
        new_host.epoch(),
        &job_id,
        &node_id,
        unix_time_ms(),
        60_000,
    )
    .expect("current host reclaims lease from previous host epoch");
    assert_eq!(current_lease.token.attempt_no, 2);
    assert_eq!(current_lease.token.lease_epoch, 2);
    assert_eq!(current_lease.token.host_epoch, 2);

    let current_result = workspace.join("current-result");
    run_submit(
        workspace.path(),
        &current_result,
        &current_lease.token,
        "sha256:current-result",
    );
    assert_eq!(read_ready(&current_result), "committed");

    let job_state: String = current_connection
        .query_row(
            "SELECT state FROM jobs WHERE job_id = ?1",
            [&job_id],
            |row| row.get(0),
        )
        .expect("read committed job state");
    let result_hash: Option<String> = current_connection
        .query_row(
            "SELECT result_hash FROM job_attempts
             WHERE job_id = ?1 AND plan_node_id = ?2 AND attempt_no = 2",
            [&job_id, &node_id],
            |row| row.get(0),
        )
        .expect("read committed result");
    assert_eq!(job_state, "succeeded");
    assert_eq!(result_hash.as_deref(), Some("sha256:current-result"));
}

fn run_submit(
    workspace: &Path,
    result_path: &Path,
    token: &autov_g06_reliability::LeaseToken,
    hash: &str,
) {
    let status = Command::new(PROBE_BINARY)
        .arg("submit")
        .arg(workspace)
        .arg(result_path)
        .arg(token.host_epoch.to_string())
        .arg(&token.job_id)
        .arg(&token.plan_node_id)
        .arg(token.attempt_no.to_string())
        .arg(token.lease_epoch.to_string())
        .arg(hash)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("run submit child process");
    assert!(status.success(), "submit helper failed");
}

#![cfg(windows)]

use autov_g06_reliability::{process_is_running, wait_for_process_exit, JobObject};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

static NEXT_WORKSPACE_ID: AtomicU64 = AtomicU64::new(0);
const WORKER_PROBE: &str = env!("CARGO_BIN_EXE_g06_worker_probe");

struct TempWorkspace {
    path: PathBuf,
}

impl TempWorkspace {
    fn new(test_name: &str) -> Self {
        let id = NEXT_WORKSPACE_ID.fetch_add(1, Ordering::Relaxed);
        let mut path = std::env::temp_dir();
        path.push(format!(
            "autov-g06-tree-{test_name}-{}-{id}",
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

struct ProcessTree {
    _workspace: TempWorkspace,
    job: Option<JobObject>,
    root: Option<Child>,
    root_pid: u32,
    child_pid: u32,
    grandchild_pid: u32,
}

impl ProcessTree {
    fn start(root_exits: bool) -> Self {
        let workspace = TempWorkspace::new(if root_exits { "partial" } else { "tree" });
        let pid_dir = workspace.path().join("pids");
        fs::create_dir_all(&pid_dir).expect("create pid directory");
        let gate = workspace.path().join("gate");
        let child = Command::new(WORKER_PROBE)
            .arg("root")
            .arg(&pid_dir)
            .arg(&gate)
            .arg(if root_exits { "1" } else { "0" })
            .arg("60000")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn worker root");
        let root_pid = read_pid_when_ready(&pid_dir.join("root.pid"), Duration::from_secs(10));

        let job = JobObject::new(true).expect("create kill-on-close job object");
        job.assign_process(&child)
            .expect("assign root process to job object");
        fs::write(&gate, "go").expect("open worker gate");

        let child_pid = read_pid_when_ready(&pid_dir.join("child.pid"), Duration::from_secs(10));
        let grandchild_pid =
            read_pid_when_ready(&pid_dir.join("grandchild.pid"), Duration::from_secs(10));
        Self {
            _workspace: workspace,
            job: Some(job),
            root: Some(child),
            root_pid,
            child_pid,
            grandchild_pid,
        }
    }

    fn job(&self) -> &JobObject {
        self.job.as_ref().expect("job object is present")
    }

    fn take_job(&mut self) -> JobObject {
        self.job.take().expect("job object is present")
    }

    fn wait_root(&mut self) -> ExitStatus {
        self.root
            .as_mut()
            .expect("root child is present")
            .wait()
            .expect("wait for root process")
    }

    fn pids(&self) -> [u32; 3] {
        [self.root_pid, self.child_pid, self.grandchild_pid]
    }
}

impl Drop for ProcessTree {
    fn drop(&mut self) {
        if let Some(job) = &self.job {
            let _ = job.terminate(1);
        }
        if let Some(child) = &mut self.root {
            let _ = child.kill();
            let _ = child.wait();
        }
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

fn read_pid_when_ready(path: &Path, timeout: Duration) -> u32 {
    assert!(
        wait_for_file(path, timeout),
        "timed out waiting for pid file {}",
        path.display()
    );
    let text = fs::read_to_string(path).expect("read pid file");
    text.trim().parse::<u32>().expect("parse pid")
}

fn assert_running(pid: u32) {
    assert!(
        process_is_running(pid).expect("query process liveness"),
        "process {pid} should still be running"
    );
}

fn wait_terminated(pid: u32) {
    assert!(
        wait_for_process_exit(pid, Duration::from_secs(10)).expect("wait for process exit"),
        "process {pid} should have terminated"
    );
    assert!(
        !process_is_running(pid).expect("query process liveness"),
        "process {pid} should not be running after termination"
    );
}

#[test]
fn job_object_terminates_real_child_and_grandchild_tree() {
    let mut tree = ProcessTree::start(false);
    for pid in tree.pids() {
        assert_running(pid);
    }
    println!(
        "terminate job tree: root={} child={} grandchild={}",
        tree.root_pid, tree.child_pid, tree.grandchild_pid
    );

    tree.job().terminate(0x1_234).expect("terminate job object");
    for pid in tree.pids() {
        wait_terminated(pid);
    }
    let status = tree.wait_root();
    assert_eq!(status.code(), Some(0x1_234));
    println!("terminated tree root exit code={:?}", status.code());
}

#[test]
fn job_object_kill_on_close_terminates_tree_without_explicit_terminate() {
    let mut tree = ProcessTree::start(false);
    for pid in tree.pids() {
        assert_running(pid);
    }

    let job = tree.take_job();
    drop(job);
    for pid in tree.pids() {
        wait_terminated(pid);
    }
    let _status = tree.wait_root();
    println!(
        "kill-on-close terminated root={} child={} grandchild={}",
        tree.root_pid, tree.child_pid, tree.grandchild_pid
    );
}

#[test]
fn timeout_detects_live_tree_then_kills_it() {
    let mut tree = ProcessTree::start(false);
    for pid in tree.pids() {
        assert_running(pid);
    }

    let exited_within_timeout = wait_for_process_exit(tree.root_pid, Duration::from_millis(150))
        .expect("wait with timeout");
    assert!(
        !exited_within_timeout,
        "root should still be running when the worker timeout expires"
    );
    assert_running(tree.child_pid);
    assert_running(tree.grandchild_pid);

    tree.job().terminate(124).expect("kill tree after timeout");
    for pid in tree.pids() {
        wait_terminated(pid);
    }
    let status = tree.wait_root();
    assert_eq!(status.code(), Some(124));
    println!(
        "timeout observed live root={}, then terminated tree with exit code={:?}",
        tree.root_pid,
        status.code()
    );
}

#[test]
fn partial_failure_root_exit_leaves_grandchild_killable() {
    let mut tree = ProcessTree::start(true);
    let status = tree.wait_root();
    assert!(status.success(), "root should exit cleanly: {status:?}");
    assert!(
        !process_is_running(tree.root_pid).expect("query root liveness"),
        "root should have exited"
    );
    assert_running(tree.child_pid);
    assert_running(tree.grandchild_pid);

    tree.job()
        .terminate(0x0BAD)
        .expect("terminate orphaned descendants");
    wait_terminated(tree.child_pid);
    wait_terminated(tree.grandchild_pid);
    println!(
        "partial tree: root exited, then job terminated child={} grandchild={}",
        tree.child_pid, tree.grandchild_pid
    );
}

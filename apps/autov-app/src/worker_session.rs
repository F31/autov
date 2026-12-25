//! Reusable Worker process sessions and the idle session cache.
//!
//! A session owns one Worker process, its Job Object and bidirectional pipes.
//! Worker stdout is framed as newline-delimited events; heartbeat events are
//! forwarded to the caller while a request is in flight. Sessions are reused
//! only for the same Host configuration and `ResourceLimits`.

use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::plan::ResourceLimits;
use autov_contracts::worker::{
    WorkerHeartbeat, MAX_WORKER_RESPONSE_BYTES, WORKER_PROTOCOL_VERSION,
};
use autov_kernel::ProcessJob;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

const WORKER_STAGE: &str = "worker";
const MAX_WORKER_STDERR_BYTES: usize = 64 * 1024;
const MAX_IDLE_SESSIONS: usize = 4;

#[derive(Debug, Clone)]
pub struct WorkerProcessConfig {
    pub worker_path: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

#[derive(Debug)]
pub enum WorkerSessionEvent {
    Heartbeat,
    Final(Vec<u8>),
    ProtocolError(CoreError),
    Closed,
}

#[derive(Debug, Default)]
struct StderrBuffer {
    bytes: Vec<u8>,
}

pub struct WorkerSession {
    child: Child,
    job: ProcessJob,
    stdin: Option<ChildStdin>,
    events: Receiver<WorkerSessionEvent>,
    alive: Arc<AtomicBool>,
    budget: Arc<AtomicUsize>,
    stderr: Arc<Mutex<StderrBuffer>>,
    stdout_reader: Option<JoinHandle<()>>,
    stderr_reader: Option<JoinHandle<()>>,
    limits: Option<ResourceLimits>,
    pid: u32,
}

impl WorkerSession {
    pub fn spawn(
        config: &WorkerProcessConfig,
        limits: Option<&ResourceLimits>,
    ) -> CoreResult<Self> {
        let job = ProcessJob::new()?;
        if let Some(limits) = limits {
            configure_job_limits(&job, limits)?;
        }
        let mut child = Command::new(&config.worker_path)
            .args(&config.args)
            .envs(config.env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| {
                CoreError::new(
                    ErrorCode::WorkerFailed,
                    format!(
                        "could not start worker {}: {error}",
                        config.worker_path.display()
                    ),
                )
                .with_stage(WORKER_STAGE)
            })?;
        if let Err(error) = job.assign(&child) {
            cleanup_child(&job, &mut child);
            return Err(error);
        }
        let Some(stdin) = child.stdin.take() else {
            cleanup_child(&job, &mut child);
            return Err(worker_error("worker stdin pipe is unavailable"));
        };
        let Some(stdout) = child.stdout.take() else {
            cleanup_child(&job, &mut child);
            return Err(worker_error("worker stdout pipe is unavailable"));
        };
        let Some(stderr) = child.stderr.take() else {
            cleanup_child(&job, &mut child);
            return Err(worker_error("worker stderr pipe is unavailable"));
        };
        let alive = Arc::new(AtomicBool::new(true));
        let budget = Arc::new(AtomicUsize::new(0));
        let stderr_buffer = Arc::new(Mutex::new(StderrBuffer::default()));
        let (event_sender, event_receiver) = mpsc::channel();
        let stdout_alive = Arc::clone(&alive);
        let stdout_budget = Arc::clone(&budget);
        let stdout_reader = thread::spawn(move || {
            read_stdout_loop(stdout, event_sender, stdout_alive, stdout_budget);
        });
        let stderr_reader_state = Arc::clone(&stderr_buffer);
        let stderr_reader = thread::spawn(move || {
            read_stderr_loop(stderr, stderr_reader_state);
        });
        let pid = child.id();
        Ok(Self {
            child,
            job,
            stdin: Some(stdin),
            events: event_receiver,
            alive,
            budget,
            stderr: stderr_buffer,
            stdout_reader: Some(stdout_reader),
            stderr_reader: Some(stderr_reader),
            limits: limits.cloned(),
            pid,
        })
    }

    pub fn prepare_for_task(&mut self) -> bool {
        if !self.alive.load(Ordering::Acquire) {
            return false;
        }
        if matches!(self.child.try_wait(), Ok(Some(_))) {
            self.alive.store(false, Ordering::Release);
            return false;
        }
        loop {
            match self.events.try_recv() {
                Ok(WorkerSessionEvent::Heartbeat) => continue,
                Ok(WorkerSessionEvent::Final(_))
                | Ok(WorkerSessionEvent::ProtocolError(_))
                | Ok(WorkerSessionEvent::Closed) => return false,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return false,
            }
        }
        if matches!(self.child.try_wait(), Ok(Some(_))) {
            self.alive.store(false, Ordering::Release);
            return false;
        }
        self.budget.store(0, Ordering::Release);
        true
    }

    pub fn write_request(&mut self, request: &[u8], close_stdin: bool) -> CoreResult<()> {
        let Some(stdin) = self.stdin.as_mut() else {
            return Err(worker_error("worker stdin is already closed"));
        };
        if let Err(error) = stdin
            .write_all(request)
            .and_then(|_| stdin.write_all(b"\n"))
            .and_then(|_| stdin.flush())
        {
            self.alive.store(false, Ordering::Release);
            return Err(worker_error(format!(
                "could not send worker request: {error}"
            )));
        }
        if close_stdin {
            self.stdin.take();
        }
        Ok(())
    }

    pub fn try_recv_event(&mut self) -> CoreResult<Option<WorkerSessionEvent>> {
        match self.events.try_recv() {
            Ok(event) => Ok(Some(event)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => {
                Err(worker_error("worker event channel disconnected"))
            }
        }
    }

    pub fn stderr_snapshot(&self) -> String {
        self.stderr
            .lock()
            .map(|buffer| String::from_utf8_lossy(&buffer.bytes).into_owned())
            .unwrap_or_default()
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn limits(&self) -> Option<&ResourceLimits> {
        self.limits.as_ref()
    }
}

impl Drop for WorkerSession {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Release);
        self.stdin.take();
        cleanup_child(&self.job, &mut self.child);
        if let Some(handle) = self.stdout_reader.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.stderr_reader.take() {
            let _ = handle.join();
        }
    }
}

pub struct WorkerSessionPool {
    idle: Mutex<VecDeque<WorkerSession>>,
    spawned: AtomicU64,
}

impl WorkerSessionPool {
    pub fn new() -> Self {
        Self {
            idle: Mutex::new(VecDeque::new()),
            spawned: AtomicU64::new(0),
        }
    }

    pub fn acquire(
        &self,
        config: &WorkerProcessConfig,
        limits: &ResourceLimits,
    ) -> CoreResult<WorkerSession> {
        loop {
            let candidate = match self.idle.lock() {
                Ok(mut idle) => idle
                    .iter()
                    .position(|session| session.limits() == Some(limits))
                    .and_then(|index| idle.remove(index)),
                Err(_) => return Err(worker_error("worker session pool lock is poisoned")),
            };
            let Some(mut session) = candidate else {
                break;
            };
            if session.prepare_for_task() {
                return Ok(session);
            }
            drop(session);
        }
        let session = Self::spawn_counted(config, Some(limits), &self.spawned)?;
        Ok(session)
    }

    pub fn acquire_oneshot(
        &self,
        config: &WorkerProcessConfig,
        limits: Option<&ResourceLimits>,
    ) -> CoreResult<WorkerSession> {
        Self::spawn_counted(config, limits, &self.spawned)
    }

    pub fn release(&self, mut session: WorkerSession) {
        if session.limits().is_none() || !session.prepare_for_task() {
            return;
        }
        let mut evicted = Vec::new();
        let Ok(mut idle) = self.idle.lock() else {
            return;
        };
        if let Some(index) = idle
            .iter()
            .position(|existing| existing.limits() == session.limits())
        {
            if let Some(existing) = idle.remove(index) {
                evicted.push(existing);
            }
        }
        while idle.len() >= MAX_IDLE_SESSIONS {
            let Some(existing) = idle.pop_front() else {
                break;
            };
            evicted.push(existing);
        }
        idle.push_back(session);
        drop(idle);
        drop(evicted);
    }

    pub fn spawned(&self) -> u64 {
        self.spawned.load(Ordering::Acquire)
    }

    pub fn idle_count(&self) -> usize {
        self.idle.lock().map(|idle| idle.len()).unwrap_or(0)
    }

    pub fn idle_pids(&self) -> Vec<u32> {
        self.idle
            .lock()
            .map(|idle| idle.iter().map(WorkerSession::pid).collect())
            .unwrap_or_default()
    }

    pub fn shutdown_idle(&self) -> usize {
        let idle = match self.idle.lock() {
            Ok(mut idle) => std::mem::take(&mut *idle),
            Err(_) => return 0,
        };
        let count = idle.len();
        drop(idle);
        count
    }

    fn spawn_counted(
        config: &WorkerProcessConfig,
        limits: Option<&ResourceLimits>,
        spawned: &AtomicU64,
    ) -> CoreResult<WorkerSession> {
        let session = WorkerSession::spawn(config, limits)?;
        spawned.fetch_add(1, Ordering::AcqRel);
        Ok(session)
    }
}

impl Default for WorkerSessionPool {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for WorkerSessionPool {
    fn drop(&mut self) {
        let idle = match self.idle.get_mut() {
            Ok(idle) => std::mem::take(&mut *idle),
            Err(_) => VecDeque::new(),
        };
        drop(idle);
    }
}

fn configure_job_limits(job: &ProcessJob, limits: &ResourceLimits) -> CoreResult<()> {
    let memory_bytes = limits
        .memory_mb
        .checked_mul(1024 * 1024)
        .and_then(|bytes| usize::try_from(bytes).ok())
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::InvalidInput,
                "worker memory limit does not fit this platform",
            )
            .with_stage(WORKER_STAGE)
        })?;
    let active_process_limit = limits.max_workers.saturating_add(1);
    let total_cpus = thread::available_parallelism()
        .map(|value| value.get() as u64)
        .unwrap_or(1);
    let allowed_cpus = u64::from(limits.cpu_cores).min(total_cpus).max(1);
    let cpu_rate = if allowed_cpus >= total_cpus {
        None
    } else {
        Some(((allowed_cpus * 10_000) / total_cpus).max(1) as u32)
    };
    job.set_resource_limits(memory_bytes, active_process_limit, cpu_rate)
}

fn read_stdout_loop(
    stdout: std::process::ChildStdout,
    events: Sender<WorkerSessionEvent>,
    alive: Arc<AtomicBool>,
    budget: Arc<AtomicUsize>,
) {
    let mut reader = BufReader::new(stdout);
    loop {
        match read_line_bounded(&mut reader, MAX_WORKER_RESPONSE_BYTES) {
            Ok(None) => {
                alive.store(false, Ordering::Release);
                let _ = events.send(WorkerSessionEvent::Closed);
                break;
            }
            Ok(Some(line)) => {
                let added = line.len().saturating_add(1);
                let previous = budget.fetch_add(added, Ordering::AcqRel);
                if previous.saturating_add(added) > MAX_WORKER_RESPONSE_BYTES {
                    alive.store(false, Ordering::Release);
                    let _ = events.send(WorkerSessionEvent::ProtocolError(worker_error(
                        "worker response exceeded the protocol size limit",
                    )));
                    break;
                }
                if line.is_empty() {
                    continue;
                }
                if let Ok(heartbeat) = serde_json::from_slice::<WorkerHeartbeat>(&line) {
                    if heartbeat.protocol_version != WORKER_PROTOCOL_VERSION {
                        alive.store(false, Ordering::Release);
                        let _ = events.send(WorkerSessionEvent::ProtocolError(CoreError::new(
                            ErrorCode::ProtocolMismatch,
                            "worker heartbeat protocol version does not match",
                        )));
                        break;
                    }
                    if !heartbeat.heartbeat {
                        alive.store(false, Ordering::Release);
                        let _ = events.send(WorkerSessionEvent::ProtocolError(worker_error(
                            "worker heartbeat flag must be true",
                        )));
                        break;
                    }
                    if events.send(WorkerSessionEvent::Heartbeat).is_err() {
                        alive.store(false, Ordering::Release);
                        break;
                    }
                    continue;
                }
                if events.send(WorkerSessionEvent::Final(line)).is_err() {
                    alive.store(false, Ordering::Release);
                    break;
                }
            }
            Err(error) => {
                alive.store(false, Ordering::Release);
                let _ = events.send(WorkerSessionEvent::ProtocolError(worker_error(format!(
                    "worker stdout read failed: {error}"
                ))));
                break;
            }
        }
    }
}

fn read_line_bounded<R: BufRead>(reader: &mut R, limit: usize) -> std::io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    loop {
        let buffer = reader.fill_buf()?;
        if buffer.is_empty() {
            return Ok(if line.is_empty() { None } else { Some(line) });
        }
        let newline = buffer.iter().position(|byte| *byte == b'\n');
        let chunk_end = newline.unwrap_or(buffer.len());
        if line.len().saturating_add(chunk_end) > limit {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "worker response exceeded the protocol size limit",
            ));
        }
        line.extend_from_slice(&buffer[..chunk_end]);
        if let Some(position) = newline {
            reader.consume(position + 1);
            return Ok(Some(line));
        }
        let consumed = buffer.len();
        reader.consume(consumed);
    }
}

fn read_stderr_loop(mut reader: impl Read, buffer: Arc<Mutex<StderrBuffer>>) {
    let mut chunk = [0_u8; 8192];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => {
                if let Ok(mut buffer) = buffer.lock() {
                    let remaining = MAX_WORKER_STDERR_BYTES.saturating_sub(buffer.bytes.len());
                    if remaining > 0 {
                        let take = read.min(remaining);
                        buffer.bytes.extend_from_slice(&chunk[..take]);
                    }
                }
            }
            Err(_) => break,
        }
    }
}

fn cleanup_child(job: &ProcessJob, child: &mut Child) {
    let _ = job.terminate(1);
    let _ = child.kill();
    let _ = child.wait();
}

fn worker_error(message: impl Into<String>) -> CoreError {
    CoreError::new(ErrorCode::WorkerFailed, message).with_stage(WORKER_STAGE)
}

//! Process-level helper for the G06 reliability spike.
//!
//! It runs real workspace hosts and fenced result submissions in separate OS
//! processes so integration tests can observe cross-process lock contention,
//! lock release on process exit, and old-epoch rejection.

use autov_g06_reliability::{
    open_workspace_connection, submit_attempt_result, unix_time_ms, HostError, LeaseToken,
    WorkspaceHost,
};
use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

fn main() {
    if let Err(message) = run() {
        eprintln!("g06_host_probe: {message}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("hold") => hold(&arguments),
        Some("submit") => submit(&arguments),
        _ => Err(
            "usage:\n  g06_host_probe hold <workspace> <gate|-> <ready> <hold_ms>\n  g06_host_probe submit <workspace> <result> <host_epoch> <job_id> <node_id> <attempt_no> <lease_epoch> <result_hash>"
                .to_string(),
        ),
    }
}

fn hold(arguments: &[String]) -> Result<(), String> {
    let workspace = argument(arguments, 1, "workspace")?;
    let gate = argument(arguments, 2, "gate")?;
    let ready = argument(arguments, 3, "ready")?;
    let hold_ms = parse_u64(argument(arguments, 4, "hold_ms")?, "hold_ms")?;

    if gate != "-" {
        wait_for_path(Path::new(gate), Duration::from_secs(10), "workspace gate")?;
    }

    match WorkspaceHost::open(Path::new(workspace)) {
        Ok(host) => {
            write_ready(Path::new(ready), &format!("acquired {}", host.epoch()))?;
            thread::sleep(Duration::from_millis(hold_ms));
            drop(host);
            Ok(())
        }
        Err(HostError::WorkspaceLocked { .. }) => write_ready(Path::new(ready), "locked"),
        Err(error) => {
            let _ = write_ready(Path::new(ready), &format!("error {error}"));
            Err(error.to_string())
        }
    }
}

fn submit(arguments: &[String]) -> Result<(), String> {
    let workspace = argument(arguments, 1, "workspace")?;
    let result_path = argument(arguments, 2, "result")?;
    let host_epoch = parse_u64(argument(arguments, 3, "host_epoch")?, "host_epoch")?;
    let job_id = argument(arguments, 4, "job_id")?;
    let plan_node_id = argument(arguments, 5, "node_id")?;
    let attempt_no = parse_u64(argument(arguments, 6, "attempt_no")?, "attempt_no")?;
    let lease_epoch = parse_u64(argument(arguments, 7, "lease_epoch")?, "lease_epoch")?;
    let result_hash = argument(arguments, 8, "result_hash")?;

    let token = LeaseToken {
        job_id: job_id.to_string(),
        plan_node_id: plan_node_id.to_string(),
        attempt_no,
        lease_epoch,
        host_epoch,
    };
    let mut connection =
        open_workspace_connection(Path::new(workspace)).map_err(|error| error.to_string())?;
    let line = match submit_attempt_result(&mut connection, &token, unix_time_ms(), result_hash) {
        Ok(_) => "committed".to_string(),
        Err(error) => format!("error {}", error.code()),
    };
    write_ready(Path::new(result_path), &line)
}

fn argument<'a>(
    arguments: &'a [String],
    index: usize,
    name: &'static str,
) -> Result<&'a str, String> {
    arguments
        .get(index)
        .map(String::as_str)
        .ok_or_else(|| format!("missing argument: {name}"))
}

fn parse_u64(value: &str, name: &'static str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .map_err(|_| format!("invalid {name}: {value}"))
}

fn wait_for_path(path: &Path, timeout: Duration, label: &str) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    while !path.exists() {
        if Instant::now() >= deadline {
            return Err(format!("timed out waiting for {label}: {}", path.display()));
        }
        thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}

fn write_ready(path: &Path, content: &str) -> Result<(), String> {
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, content)
        .map_err(|error| format!("write {}: {error}", temporary.display()))?;
    fs::rename(&temporary, path).map_err(|error| format!("rename {}: {error}", path.display()))
}

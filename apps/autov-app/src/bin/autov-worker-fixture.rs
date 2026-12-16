//! Test-only worker fixture used by production-crate integration tests.
//!
//! It deliberately ignores the real protocol for failure injection:
//! `root`/`child`/`grandchild` build a live process tree, `bad-json` emits an
//! invalid response, and `bad-compose-path` emits a forged output path. The
//! fixture is not referenced by the Core Host runtime.

use autov_contracts::capability::MediaComposeResult;
use autov_contracts::worker::{WorkerResponse, WorkerResult, WORKER_PROTOCOL_VERSION};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::thread;
use std::time::Duration;

fn main() {
    if let Err(message) = run() {
        eprintln!("autov-worker-fixture: {message}");
        process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("root") => tree_root(&arguments),
        Some("child") => tree_child(&arguments),
        Some("grandchild") => tree_grandchild(&arguments),
        Some("bad-json") => {
            read_request();
            std::io::stdout()
                .lock()
                .write_all(b"this is not a worker response")
                .map_err(|error| error.to_string())
        }
        Some("bad-compose-path") => {
            read_request();
            let response = WorkerResponse {
                protocol_version: WORKER_PROTOCOL_VERSION,
                result: WorkerResult::Composed {
                    result: MediaComposeResult {
                        output_path: "C:/outside-of-staging/output.mp4".to_owned(),
                        media_type: "video/mp4".to_owned(),
                        frame_count: 1,
                        width: 1,
                        height: 1,
                    },
                },
            };
            let bytes = serde_json::to_vec(&response).map_err(|error| error.to_string())?;
            std::io::stdout()
                .lock()
                .write_all(&bytes)
                .map_err(|error| error.to_string())
        }
        Some("crash") => {
            read_request();
            process::exit(7);
        }
        _ => Err(
            "usage: root <pid_dir> <keep_alive_ms> | child <pid_dir> <keep_alive_ms> | grandchild <pid_dir> <keep_alive_ms> | bad-json | bad-compose-path | crash"
                .to_owned(),
        ),
    }
}

fn tree_root(arguments: &[String]) -> Result<(), String> {
    let pid_dir = Path::new(argument(arguments, 1, "pid_dir")?);
    let keep_alive_ms = parse_u64(argument(arguments, 2, "keep_alive_ms")?);
    // Wait for the Host to assign this process to its Job Object before
    // spawning descendants. The Host only sends the request after assignment.
    read_request();
    fs::create_dir_all(pid_dir).map_err(|error| error.to_string())?;
    write_pid(pid_dir, "root")?;
    let mut child = Command::new(current_executable()?)
        .arg("child")
        .arg(pid_dir)
        .arg(keep_alive_ms.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("spawn child: {error}"))?;
    thread::sleep(Duration::from_millis(keep_alive_ms));
    let _ = child.wait();
    Ok(())
}

fn tree_child(arguments: &[String]) -> Result<(), String> {
    let pid_dir = Path::new(argument(arguments, 1, "pid_dir")?);
    let keep_alive_ms = parse_u64(argument(arguments, 2, "keep_alive_ms")?);
    write_pid(pid_dir, "child")?;
    let mut grandchild = Command::new(current_executable()?)
        .arg("grandchild")
        .arg(pid_dir)
        .arg(keep_alive_ms.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("spawn grandchild: {error}"))?;
    thread::sleep(Duration::from_millis(keep_alive_ms));
    let _ = grandchild.wait();
    Ok(())
}

fn tree_grandchild(arguments: &[String]) -> Result<(), String> {
    let pid_dir = Path::new(argument(arguments, 1, "pid_dir")?);
    let keep_alive_ms = parse_u64(argument(arguments, 2, "keep_alive_ms")?);
    write_pid(pid_dir, "grandchild")?;
    thread::sleep(Duration::from_millis(keep_alive_ms));
    Ok(())
}

fn read_request() {
    let mut ignored = Vec::new();
    let _ = std::io::stdin().lock().read_to_end(&mut ignored);
}

fn current_executable() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|error| format!("current executable: {error}"))
}

fn argument<'a>(arguments: &'a [String], index: usize, name: &str) -> Result<&'a str, String> {
    arguments
        .get(index)
        .map(String::as_str)
        .ok_or_else(|| format!("missing argument: {name}"))
}

fn parse_u64(value: &str) -> u64 {
    value.parse::<u64>().unwrap_or(60_000)
}

fn write_pid(pid_dir: &Path, role: &str) -> Result<(), String> {
    let path = pid_dir.join(format!("{role}.pid"));
    fs::write(&path, process::id().to_string())
        .map_err(|error| format!("write {}: {error}", path.display()))
}

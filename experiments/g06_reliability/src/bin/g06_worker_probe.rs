//! Real process-tree fixture for the G06 Windows Job Object slice.
//!
//! `root` waits for an external gate (the parent assigns it to a Job Object
//! before opening the gate), then spawns `child`, which spawns `grandchild`.
//! Each process writes its own pid file so the test can verify OS liveness and
//! cancellation without trusting an in-memory handle.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::thread;
use std::time::{Duration, Instant};

fn main() {
    if let Err(message) = run() {
        eprintln!("g06_worker_probe: {message}");
        process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("root") => root(&arguments),
        Some("child") => child(&arguments),
        Some("grandchild") => grandchild(&arguments),
        _ => Err(
            "usage:\n  g06_worker_probe root <pid_dir> <gate|-> <root-exits:0|1> <keep_alive_ms>\n  g06_worker_probe child <pid_dir> <keep_alive_ms>\n  g06_worker_probe grandchild <pid_dir> <keep_alive_ms>"
                .to_string(),
        ),
    }
}

fn root(arguments: &[String]) -> Result<(), String> {
    let pid_dir = Path::new(argument(arguments, 1, "pid_dir")?);
    let gate = argument(arguments, 2, "gate")?;
    let root_exits = argument(arguments, 3, "root_exits")? == "1";
    let keep_alive_ms = parse_u64(argument(arguments, 4, "keep_alive_ms")?, "keep_alive_ms")?;
    fs::create_dir_all(pid_dir).map_err(|error| error.to_string())?;
    write_pid(pid_dir, "root")?;
    if gate != "-" {
        wait_for_path(Path::new(gate), Duration::from_secs(10), "gate")?;
    }
    let child = Command::new(current_executable()?)
        .arg("child")
        .arg(pid_dir)
        .arg(keep_alive_ms.to_string())
        .spawn()
        .map_err(|error| format!("spawn child: {error}"))?;
    if root_exits {
        wait_for_path(
            &pid_dir.join("grandchild.pid"),
            Duration::from_secs(5),
            "grandchild pid",
        )
        .map_err(|error| format!("root waiting for grandchild: {error}"))?;
        drop(child);
        return Ok(());
    }
    let _child = child;
    thread::sleep(Duration::from_millis(keep_alive_ms));
    Ok(())
}

fn child(arguments: &[String]) -> Result<(), String> {
    let pid_dir = Path::new(argument(arguments, 1, "pid_dir")?);
    let keep_alive_ms = parse_u64(argument(arguments, 2, "keep_alive_ms")?, "keep_alive_ms")?;
    write_pid(pid_dir, "child")?;
    let _grandchild = Command::new(current_executable()?)
        .arg("grandchild")
        .arg(pid_dir)
        .arg(keep_alive_ms.to_string())
        .spawn()
        .map_err(|error| format!("spawn grandchild: {error}"))?;
    thread::sleep(Duration::from_millis(keep_alive_ms));
    Ok(())
}

fn grandchild(arguments: &[String]) -> Result<(), String> {
    let pid_dir = Path::new(argument(arguments, 1, "pid_dir")?);
    let keep_alive_ms = parse_u64(argument(arguments, 2, "keep_alive_ms")?, "keep_alive_ms")?;
    write_pid(pid_dir, "grandchild")?;
    thread::sleep(Duration::from_millis(keep_alive_ms));
    Ok(())
}

fn current_executable() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|error| format!("current executable: {error}"))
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

fn write_pid(pid_dir: &Path, role: &str) -> Result<(), String> {
    let temporary = pid_dir.join(format!("{role}.pid.tmp"));
    let target = pid_dir.join(format!("{role}.pid"));
    fs::write(&temporary, process::id().to_string())
        .map_err(|error| format!("write {}: {error}", temporary.display()))?;
    fs::rename(&temporary, &target).map_err(|error| format!("rename {}: {error}", target.display()))
}

fn wait_for_path(path: &Path, timeout: Duration, label: &str) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    while !path.exists() {
        if Instant::now() >= deadline {
            return Err(format!("timed out waiting for {label}: {}", path.display()));
        }
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

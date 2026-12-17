//! Test-only worker fixture compiled by integration tests with rustc.
//!
//! It intentionally does not depend on product crates. The Host runtime never
//! references this source or binary.

use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::thread;
use std::time::Duration;

fn main() {
    if let Err(message) = run() {
        eprintln!("worker_fixture: {message}");
        process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("root") => tree_root(&arguments),
        Some("child") => tree_child(&arguments),
        Some("grandchild") => tree_grandchild(&arguments),
        Some("sleeper") => {
            let milliseconds = parse_u64(argument(&arguments, 1, "milliseconds")?);
            thread::sleep(Duration::from_millis(milliseconds));
            Ok(())
        }
        Some("bad-json") => {
            read_request();
            io::stdout()
                .lock()
                .write_all(b"this is not a worker response")
                .map_err(|error| error.to_string())
        }
        Some("bad-compose-path") => {
            read_request();
            let response = r#"{"protocol_version":4,"result":{"result_type":"composed","result":{"output_path":"C:/outside-of-staging/output.mp4","media_type":"video/mp4","frame_count":1,"width":1,"height":1}}}"#;
            io::stdout()
                .lock()
                .write_all(response.as_bytes())
                .map_err(|error| error.to_string())
        }
        Some("crash") => {
            read_request();
            process::exit(7);
        }
        Some("write-big") => {
            let path = Path::new(argument(&arguments, 1, "path")?);
            let megabytes = parse_u64(argument(&arguments, 2, "megabytes")?);
            read_request();
            let mut file = fs::File::create(path).map_err(|error| error.to_string())?;
            let chunk = vec![0x5a_u8; 1024 * 1024];
            for _ in 0..megabytes {
                file.write_all(&chunk).map_err(|error| error.to_string())?;
                thread::sleep(Duration::from_millis(20));
            }
            file.flush().map_err(|error| error.to_string())?;
            thread::sleep(Duration::from_secs(60));
            Ok(())
        }
        Some("allocate") => {
            let megabytes = parse_u64(argument(&arguments, 1, "megabytes")?);
            let marker = Path::new(argument(&arguments, 2, "marker")?);
            read_request();
            let bytes = usize::try_from(megabytes.saturating_mul(1024 * 1024))
                .map_err(|_| "allocation size does not fit this platform".to_owned())?;
            let mut memory = Vec::new();
            if memory.try_reserve_exact(bytes).is_err() {
                fs::write(marker, "reserve-failed").map_err(|error| error.to_string())?;
                process::exit(7);
            }
            memory.resize(bytes, 0x5a);
            fs::write(marker, "allocated").map_err(|error| error.to_string())?;
            thread::sleep(Duration::from_secs(30));
            Ok(())
        }
        Some("huge-output") => {
            read_request();
            let chunk = vec![b'x'; 1024 * 1024];
            let mut stdout = io::stdout().lock();
            for _ in 0..17 {
                stdout
                    .write_all(&chunk)
                    .map_err(|error| error.to_string())?;
            }
            stdout.flush().map_err(|error| error.to_string())?;
            Ok(())
        }
        Some("stderr-flood") => {
            read_request();
            let chunk = vec![b'e'; 1024 * 1024];
            let mut stderr = io::stderr().lock();
            for _ in 0..2 {
                stderr
                    .write_all(&chunk)
                    .map_err(|error| error.to_string())?;
            }
            stderr.flush().map_err(|error| error.to_string())?;
            let response = r#"{"protocol_version":4,"result":{"result_type":"failed","error":{"code":"worker_failed","message":"stderr flood handled","retryable":false}}}"#;
            io::stdout()
                .lock()
                .write_all(response.as_bytes())
                .map_err(|error| error.to_string())
        }
        Some("heartbeat-delayed") => {
            read_request();
            let heartbeat = r#"{"protocol_version":4,"heartbeat":true}"#;
            let response = r#"{"protocol_version":4,"result":{"result_type":"failed","error":{"code":"worker_failed","message":"heartbeat fixture complete","retryable":false}}}"#;
            let mut stdout = io::stdout().lock();
            stdout
                .write_all(heartbeat.as_bytes())
                .and_then(|_| stdout.write_all(b"\n"))
                .map_err(|error| error.to_string())?;
            stdout.flush().map_err(|error| error.to_string())?;
            thread::sleep(Duration::from_millis(300));
            stdout
                .write_all(response.as_bytes())
                .map_err(|error| error.to_string())
        }
        Some("process-limit") => {
            let marker = Path::new(argument(&arguments, 1, "marker")?);
            read_request();
            let executable = current_executable()?;
            let spawn = || {
                Command::new(&executable)
                    .arg("sleeper")
                    .arg("60000")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
            };
            let first = spawn();
            if first.is_err() {
                fs::write(marker, "first-spawn-failed").map_err(|error| error.to_string())?;
                process::exit(7);
            }
            let second = spawn();
            if second.is_err() {
                fs::write(marker, "limit-hit").map_err(|error| error.to_string())?;
                process::exit(7);
            }
            fs::write(marker, "limit-not-hit").map_err(|error| error.to_string())?;
            Ok(())
        }
        _ => Err(
            "usage: root|child|grandchild <pid_dir> <keep_alive_ms> | sleeper <ms> | bad-json | bad-compose-path | crash | write-big <path> <mb> | process-limit <marker> | allocate <mb> <marker> | huge-output | stderr-flood | heartbeat-delayed"
                .to_owned(),
        ),
    }
}

fn tree_root(arguments: &[String]) -> Result<(), String> {
    let pid_dir = Path::new(argument(arguments, 1, "pid_dir")?);
    let keep_alive_ms = parse_u64(argument(arguments, 2, "keep_alive_ms")?);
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
    let mut ignored = String::new();
    let _ = io::stdin().lock().read_line(&mut ignored);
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

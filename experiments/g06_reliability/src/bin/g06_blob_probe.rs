//! Crash-point helper for the G06 Blob recovery slice.
//!
//! Each crash point exits the process hard after the named protocol step, so
//! the parent test can observe exactly what a killed host leaves on disk and
//! in SQLite. This binary is only an experiment fixture.

use autov_g06_reliability::{
    commit_blob_artifact, install_staged_blob, open_workspace_connection, record_blob_intent,
    stage_blob, unix_time_ms, WorkspaceHost,
};
use std::path::Path;

const CRASH_EXIT_CODE: i32 = 70;

fn main() {
    if let Err(message) = run() {
        eprintln!("g06_blob_probe: {message}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("crash") => crash(&arguments),
        _ => Err(
            "usage: g06_blob_probe crash <workspace> <artifact_id> <crash_point> <payload>\ncrash_point: after_staging | after_intent | after_rename | after_registration"
                .to_string(),
        ),
    }
}

fn crash(arguments: &[String]) -> Result<(), String> {
    let workspace = argument(arguments, 1, "workspace")?;
    let artifact_id = argument(arguments, 2, "artifact_id")?;
    let crash_point = argument(arguments, 3, "crash_point")?;
    let payload = argument(arguments, 4, "payload")?;

    let workspace_path = Path::new(workspace);
    let _host = WorkspaceHost::open(workspace_path).map_err(|error| error.to_string())?;
    let mut connection =
        open_workspace_connection(workspace_path).map_err(|error| error.to_string())?;
    let staged =
        stage_blob(workspace_path, payload.as_bytes()).map_err(|error| error.to_string())?;
    if crash_point == "after_staging" {
        std::process::exit(CRASH_EXIT_CODE);
    }
    record_blob_intent(&mut connection, &staged, artifact_id, unix_time_ms())
        .map_err(|error| error.to_string())?;
    if crash_point == "after_intent" {
        std::process::exit(CRASH_EXIT_CODE);
    }
    install_staged_blob(workspace_path, &staged).map_err(|error| error.to_string())?;
    if crash_point == "after_rename" {
        std::process::exit(CRASH_EXIT_CODE);
    }
    commit_blob_artifact(
        &mut connection,
        workspace_path,
        artifact_id,
        &staged,
        unix_time_ms(),
    )
    .map_err(|error| error.to_string())?;
    if crash_point == "after_registration" {
        std::process::exit(CRASH_EXIT_CODE);
    }
    Err(format!("unknown crash point: {crash_point}"))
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

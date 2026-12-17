//! Offline workspace backup/restore entrypoint.
//!
//! The backup path acquires the workspace single-writer host session first, so
//! it refuses to snapshot a live Host. Restore deliberately targets a new
//! `.autov` directory and never replaces a live workspace.

use autov_infra::{backup_workspace, restore_workspace};
use autov_kernel::HostSession;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("autov-backup: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print_help();
        return Ok(());
    }
    let command = args[0].as_str();
    let mut workspace = None;
    let mut target = None;
    let mut backup = None;
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--workspace" => {
                workspace = Some(required_value(&args, index, "--workspace")?);
                index += 2;
            }
            "--target" => {
                target = Some(required_value(&args, index, "--target")?);
                index += 2;
            }
            "--backup" => {
                backup = Some(required_value(&args, index, "--backup")?);
                index += 2;
            }
            other => return Err(format!("unknown argument {other:?}").into()),
        }
    }
    let workspace = workspace
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("AUTOV_WORKSPACE").map(PathBuf::from))
        .unwrap_or(std::env::current_dir()?);
    match command {
        "backup" => {
            let target = target.ok_or("backup requires --target")?;
            backup_command(&workspace, Path::new(&target))
        }
        "restore" => {
            let backup = backup.ok_or("restore requires --backup")?;
            restore_command(Path::new(&backup), &workspace)
        }
        other => Err(format!("unknown command {other:?}").into()),
    }
}

fn backup_command(workspace: &Path, target: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let expected_database = workspace.join(".autov").join("autov.db");
    if !expected_database.is_file() {
        return Err(format!(
            "workspace database is missing: {}",
            expected_database.display()
        )
        .into());
    }
    let session = HostSession::acquire(workspace)?;
    let managed_root = session.state_dir().to_path_buf();
    let database_path = managed_root.join("autov.db");
    if !database_path.is_file() {
        return Err(format!("workspace database is missing: {}", database_path.display()).into());
    }
    let report = backup_workspace(&database_path, &managed_root, target)?;
    println!(
        "backup complete: {} blobs, {} bytes, database schema v{} -> {}",
        report.blob_count,
        report.total_bytes,
        report.database_schema_version,
        report.destination.display()
    );
    Ok(())
}

fn restore_command(backup: &Path, workspace: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let managed_root = workspace.join(".autov");
    let report = restore_workspace(backup, &managed_root)?;
    println!(
        "restore complete: {} blobs, {} bytes, database schema v{} -> {}",
        report.blob_count,
        report.total_bytes,
        report.database_schema_version,
        managed_root.display()
    );
    Ok(())
}

fn required_value(args: &[String], index: usize, flag: &str) -> Result<String, String> {
    args.get(index + 1)
        .cloned()
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn print_help() {
    println!(
        "Usage:
  autov-backup backup --workspace <dir> --target <new-backup-dir>
  autov-backup restore --backup <backup-dir> --workspace <new-workspace-dir>

The backup command acquires the workspace host lock and therefore requires the
Core Host to be stopped. Restore requires that <new-workspace-dir>/.autov does
not already exist. AUTOV_WORKSPACE can supply the workspace when --workspace is
omitted."
    );
}

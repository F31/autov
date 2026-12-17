//! Offline reconciliation for unknown remote operations.
//!
//! The command acquires the workspace host lock, refuses to work while a live
//! Core Host exists, and either lists unknown operations or resolves one after
//! the operator has confirmed the remote outcome.

use autov_contracts::job::RemoteOperationResolution;
use autov_core::job::reconcile_remote_operation;
use autov_core::transaction::within_transaction;
use autov_infra::SqliteUnitOfWork;
use autov_kernel::HostSession;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("autov-reconcile: {error}");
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
    let mut operation = None;
    let mut resolution = None;
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--workspace" => {
                workspace = Some(value(&args, index, "--workspace")?);
                index += 2;
            }
            "--operation" => {
                operation = Some(value(&args, index, "--operation")?);
                index += 2;
            }
            "--resolution" => {
                resolution = Some(value(&args, index, "--resolution")?);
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
        "list" => list(&workspace),
        "resolve" => {
            let operation = operation.ok_or("resolve requires --operation")?;
            let resolution = resolution.ok_or("resolve requires --resolution")?;
            let resolution = match resolution.as_str() {
                "retry" => RemoteOperationResolution::Retry,
                "fail" => RemoteOperationResolution::Fail,
                other => return Err(format!("unknown resolution {other:?}").into()),
            };
            resolve(&workspace, &operation, resolution)
        }
        other => Err(format!("unknown command {other:?}").into()),
    }
}

fn list(workspace: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let (_session, database) = database_path(workspace)?;
    let mut uow = SqliteUnitOfWork::open(database)?;
    let operations = within_transaction(&mut uow, |repositories| {
        repositories.jobs().list_unknown_remote_operations(1000)
    })?;
    for operation in operations {
        println!(
            "{} job={} node={} attempt={} epoch={} provider={} budget={} state={:?} fingerprint={}",
            operation.operation_id,
            operation.job_id,
            operation.plan_node_id,
            operation.attempt_no,
            operation.lease_epoch,
            operation.provider,
            operation.budget_entry_id,
            operation.state,
            operation.request_fingerprint.as_str()
        );
    }
    Ok(())
}

fn resolve(
    workspace: &Path,
    operation_id: &str,
    resolution: RemoteOperationResolution,
) -> Result<(), Box<dyn std::error::Error>> {
    let (_session, database) = database_path(workspace)?;
    let mut uow = SqliteUnitOfWork::open(database)?;
    let operation = reconcile_remote_operation(&mut uow, operation_id, resolution, now_ms())?;
    println!(
        "resolved {} job={} state={:?}",
        operation.operation_id, operation.job_id, operation.state
    );
    if matches!(resolution, RemoteOperationResolution::Retry) {
        println!(
            "resolution recorded; start the Core Host after all unknown operations for this job are resolved"
        );
    }
    Ok(())
}

fn database_path(workspace: &Path) -> Result<(HostSession, PathBuf), Box<dyn std::error::Error>> {
    let expected = workspace.join(".autov").join("autov.db");
    if !expected.is_file() {
        return Err(format!("workspace database is missing: {}", expected.display()).into());
    }
    let session = HostSession::acquire(workspace)?;
    let database = session.state_dir().join("autov.db");
    Ok((session, database))
}

fn value(args: &[String], index: usize, flag: &str) -> Result<String, String> {
    args.get(index + 1)
        .cloned()
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn print_help() {
    println!(
        "Usage:
  autov-reconcile list --workspace <dir>
  autov-reconcile resolve --workspace <dir> --operation <id> --resolution retry|fail

The Core Host must be stopped. 'retry' confirms the remote call was not
executed and requeues the job; 'fail' closes the job. AUTOV_WORKSPACE can
supply the workspace when --workspace is omitted."
    );
}

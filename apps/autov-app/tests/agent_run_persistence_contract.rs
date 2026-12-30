use autov_contracts::agent_run::{
    AgentRunLimits, AgentRunMode, AgentRunRecord, AgentRunStatus, AgentRunStepRequest,
    AgentRunStopReason,
};
use autov_contracts::ids::{JobId, ProjectId, RevisionId};
use autov_infra::SqliteUnitOfWork;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path =
            std::env::temp_dir().join(format!("autov-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(path.join(".autov"))?;
        Ok(Self { path })
    }

    fn database(&self) -> PathBuf {
        self.path.join(".autov").join("autov.db")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn agent_run_budgets_and_interruption_survive_sqlite_restart(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("agent-run-persist")?;
    let run = AgentRunRecord::new(
        "run-persisted".to_owned(),
        ProjectId::new("run-project")?,
        RevisionId::new("run-revision")?,
        AgentRunMode::Assisted,
        AgentRunLimits {
            max_steps: 10,
            max_elapsed_ms: 10_000,
            max_cost_units: 1_000,
            max_consecutive_failures: 3,
        },
        vec![JobId::new("run-authorized-job")?],
        1_000,
    )?;
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        autov_core::agent_run::create_agent_run(&mut uow, &run)?;
    }
    let mut loaded = {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        autov_core::agent_run::get_agent_run(&mut uow, "run-persisted")?.expect("persisted run")
    };
    assert_eq!(loaded.status, AgentRunStatus::Running);
    assert_eq!(loaded.record_step(true, 100, 5, 1_100)?, None);
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        autov_core::agent_run::update_agent_run(&mut uow, &loaded)?;
    }
    loaded = {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        autov_core::agent_run::get_agent_run(&mut uow, "run-persisted")?.expect("updated run")
    };
    assert_eq!(loaded.usage.steps, 1);
    assert_eq!(loaded.usage.elapsed_ms, 100);
    assert_eq!(loaded.usage.cost_units, 5);
    let recovery = loaded.interrupt(1_200)?;
    assert_eq!(loaded.status, AgentRunStatus::Interrupted);
    assert!(recovery.cancel_job_ids.is_empty());
    assert_eq!(recovery.preserved_job_ids.len(), 1);
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        autov_core::agent_run::update_agent_run(&mut uow, &loaded)?;
    }
    let mut loaded = {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        let listed = autov_core::agent_run::list_agent_runs_for_project(
            &mut uow,
            &ProjectId::new("run-project")?,
        )?;
        assert_eq!(listed.len(), 1);
        autov_core::agent_run::get_agent_run(&mut uow, "run-persisted")?.expect("interrupted run")
    };
    assert_eq!(loaded.status, AgentRunStatus::Interrupted);
    assert_eq!(loaded.authorized_job_ids.len(), 1);
    loaded.resume_after_reload(1_300)?;
    loaded.cancel(1_400)?;
    assert_eq!(loaded.status, AgentRunStatus::Stopped);
    assert_eq!(loaded.stop_reason, Some(AgentRunStopReason::Cancelled));
    {
        let mut uow = SqliteUnitOfWork::open(workspace.database())?;
        autov_core::agent_run::update_agent_run(&mut uow, &loaded)?;
    }
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let final_run =
        autov_core::agent_run::get_agent_run(&mut uow, "run-persisted")?.expect("final run");
    assert_eq!(final_run.stop_reason, Some(AgentRunStopReason::Cancelled));
    Ok(())
}

#[test]
fn agent_run_step_persists_usage_and_stops_on_consecutive_failures(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("agent-run-step")?;
    let run = AgentRunRecord::new(
        "run-step".to_owned(),
        ProjectId::new("run-step-project")?,
        RevisionId::new("run-step-revision")?,
        AgentRunMode::Assisted,
        AgentRunLimits {
            max_steps: 10,
            max_elapsed_ms: 10_000,
            max_cost_units: 1_000,
            max_consecutive_failures: 2,
        },
        Vec::new(),
        1_000,
    )?;
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    autov_core::agent_run::create_agent_run(&mut uow, &run)?;
    let stepped = autov_core::agent_run::record_agent_run_step(
        &mut uow,
        &AgentRunStepRequest {
            run_id: "run-step".to_owned(),
            succeeded: true,
            elapsed_delta_ms: 100,
            cost_delta_units: 5,
        },
        1_100,
    )?;
    assert_eq!(stepped.usage.steps, 1);
    assert_eq!(stepped.usage.consecutive_failures, 0);
    assert_eq!(stepped.status, AgentRunStatus::Running);
    let failed = autov_core::agent_run::record_agent_run_step(
        &mut uow,
        &AgentRunStepRequest {
            run_id: "run-step".to_owned(),
            succeeded: false,
            elapsed_delta_ms: 50,
            cost_delta_units: 2,
        },
        1_200,
    )?;
    assert_eq!(failed.usage.consecutive_failures, 1);
    assert_eq!(failed.status, AgentRunStatus::Running);
    let stopped = autov_core::agent_run::record_agent_run_step(
        &mut uow,
        &AgentRunStepRequest {
            run_id: "run-step".to_owned(),
            succeeded: false,
            elapsed_delta_ms: 50,
            cost_delta_units: 2,
        },
        1_300,
    )?;
    assert_eq!(stopped.usage.steps, 3);
    assert_eq!(stopped.usage.consecutive_failures, 2);
    assert_eq!(stopped.status, AgentRunStatus::Stopped);
    assert_eq!(
        stopped.stop_reason,
        Some(AgentRunStopReason::ConsecutiveFailures)
    );
    let error = autov_core::agent_run::record_agent_run_step(
        &mut uow,
        &AgentRunStepRequest {
            run_id: "run-step".to_owned(),
            succeeded: true,
            elapsed_delta_ms: 0,
            cost_delta_units: 0,
        },
        1_400,
    )
    .expect_err("stopped run must not accept more steps");
    assert_eq!(
        error.code,
        autov_contracts::error::ErrorCode::ValidationFailed
    );
    let loaded =
        autov_core::agent_run::get_agent_run(&mut uow, "run-step")?.expect("persisted stepped run");
    assert_eq!(loaded.status, AgentRunStatus::Stopped);
    assert_eq!(loaded.usage.steps, 3);
    assert_eq!(
        loaded.stop_reason,
        Some(AgentRunStopReason::ConsecutiveFailures)
    );
    Ok(())
}

use autov_contracts::agent_run::{
    AgentRunLimits, AgentRunMode, AgentRunRecord, AgentRunStatus, AgentRunStopReason,
};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{JobId, ProjectId, RevisionId};

fn run(limits: AgentRunLimits, jobs: Vec<&str>) -> AgentRunRecord {
    AgentRunRecord::new(
        "run-1".to_owned(),
        ProjectId::new("run-project").unwrap(),
        RevisionId::new("run-revision").unwrap(),
        AgentRunMode::Assisted,
        limits,
        jobs.into_iter()
            .map(|job| JobId::new(job).unwrap())
            .collect(),
        1_000,
    )
    .expect("agent run")
}

fn limits() -> AgentRunLimits {
    AgentRunLimits {
        max_steps: 10,
        max_elapsed_ms: 10_000,
        max_cost_units: 1_000,
        max_consecutive_failures: 3,
    }
}

#[test]
fn agent_run_stops_at_limits_and_repeated_failures_reset_on_success() {
    let mut limited = run(
        AgentRunLimits {
            max_steps: 2,
            ..limits()
        },
        Vec::new(),
    );
    assert_eq!(limited.record_step(true, 1, 1, 1_001).unwrap(), None);
    assert_eq!(
        limited.record_step(true, 1, 1, 1_002).unwrap(),
        Some(AgentRunStopReason::MaxSteps)
    );
    assert_eq!(limited.status, AgentRunStatus::Stopped);
    assert_eq!(
        limited.record_step(true, 1, 1, 1_003).unwrap_err().code,
        ErrorCode::ValidationFailed
    );
    let mut failures = run(
        AgentRunLimits {
            max_consecutive_failures: 2,
            ..limits()
        },
        Vec::new(),
    );
    assert_eq!(failures.record_step(false, 1, 1, 1_001).unwrap(), None);
    assert_eq!(failures.record_step(true, 1, 1, 1_002).unwrap(), None);
    assert_eq!(failures.record_step(false, 1, 1, 1_003).unwrap(), None);
    assert_eq!(
        failures.record_step(false, 1, 1, 1_004).unwrap(),
        Some(AgentRunStopReason::ConsecutiveFailures)
    );
    let mut timed = run(
        AgentRunLimits {
            max_elapsed_ms: 5,
            ..limits()
        },
        Vec::new(),
    );
    assert_eq!(
        timed.record_step(true, 5, 1, 1_001).unwrap(),
        Some(AgentRunStopReason::MaxElapsedMs)
    );
    let mut cost = run(
        AgentRunLimits {
            max_cost_units: 5,
            ..limits()
        },
        Vec::new(),
    );
    assert_eq!(
        cost.record_step(true, 1, 5, 1_001).unwrap(),
        Some(AgentRunStopReason::MaxCostUnits)
    );
}

#[test]
fn agent_run_interruption_preserves_authorized_jobs_and_requires_reload() {
    let mut record = run(limits(), vec!["job-authorized-1", "job-authorized-2"]);
    let recovery = record.interrupt(1_001).expect("interrupt");
    assert_eq!(record.status, AgentRunStatus::Interrupted);
    assert!(recovery.must_reload_current_revision);
    assert!(recovery.must_reload_authorization);
    assert!(recovery.must_reload_job_state);
    assert_eq!(recovery.preserved_job_ids.len(), 2);
    assert!(recovery.cancel_job_ids.is_empty());
    assert_eq!(record.status, AgentRunStatus::Interrupted);
    record.resume_after_reload(1_002).expect("resume");
    assert_eq!(record.status, AgentRunStatus::Running);
    record.cancel(1_003).expect("cancel");
    assert_eq!(record.status, AgentRunStatus::Stopped);
    assert_eq!(record.stop_reason, Some(AgentRunStopReason::Cancelled));
}

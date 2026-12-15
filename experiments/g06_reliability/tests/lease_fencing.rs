use autov_g06_reliability::{
    cancel_job, claim_node_attempt, create_job_with_node, heartbeat, open_workspace_connection,
    submit_attempt_result, unix_time_ms, CancelOutcome, JobState, LeaseError, SubmitOutcome,
    WorkspaceHost,
};
use rusqlite::{params, Connection};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Duration;

static NEXT_WORKSPACE_ID: AtomicU64 = AtomicU64::new(0);

struct TempWorkspace {
    path: PathBuf,
}

impl TempWorkspace {
    fn new(test_name: &str) -> Self {
        let id = NEXT_WORKSPACE_ID.fetch_add(1, Ordering::Relaxed);
        let mut path = std::env::temp_dir();
        path.push(format!(
            "autov-g06-lease-{test_name}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp workspace");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn job_state(connection: &Connection, job_id: &str) -> String {
    connection
        .query_row(
            "SELECT state FROM jobs WHERE job_id = ?1",
            params![job_id],
            |row| row.get(0),
        )
        .expect("read job state")
}

fn node_state(connection: &Connection, job_id: &str, node_id: &str) -> String {
    connection
        .query_row(
            "SELECT state FROM job_nodes WHERE job_id = ?1 AND plan_node_id = ?2",
            params![job_id, node_id],
            |row| row.get(0),
        )
        .expect("read node state")
}

fn attempt_state(connection: &Connection, job_id: &str, node_id: &str, attempt_no: i64) -> String {
    connection
        .query_row(
            "SELECT state FROM job_attempts
             WHERE job_id = ?1 AND plan_node_id = ?2 AND attempt_no = ?3",
            params![job_id, node_id, attempt_no],
            |row| row.get(0),
        )
        .expect("read attempt state")
}

fn attempt_result(
    connection: &Connection,
    job_id: &str,
    node_id: &str,
    attempt_no: i64,
) -> Option<String> {
    connection
        .query_row(
            "SELECT result_hash FROM job_attempts
             WHERE job_id = ?1 AND plan_node_id = ?2 AND attempt_no = ?3",
            params![job_id, node_id, attempt_no],
            |row| row.get(0),
        )
        .expect("read attempt result")
}

fn attempt_expiry(connection: &Connection, job_id: &str, node_id: &str, attempt_no: i64) -> i64 {
    connection
        .query_row(
            "SELECT expires_at_ms FROM job_attempts
             WHERE job_id = ?1 AND plan_node_id = ?2 AND attempt_no = ?3",
            params![job_id, node_id, attempt_no],
            |row| row.get(0),
        )
        .expect("read attempt expiry")
}

#[test]
fn claim_heartbeat_submit_and_terminal_cancel() {
    let workspace = TempWorkspace::new("happy");
    let host = WorkspaceHost::open(workspace.path()).expect("acquire host");
    let mut connection = open_workspace_connection(workspace.path()).expect("open workspace db");
    create_job_with_node(&mut connection, host.epoch(), "job-1", "node-1").expect("seed job");

    let claimed = claim_node_attempt(
        &mut connection,
        host.epoch(),
        "job-1",
        "node-1",
        1_000,
        1_000,
    )
    .expect("claim initial lease");
    assert_eq!(claimed.expires_at_ms, 2_000);
    assert_eq!(claimed.token.attempt_no, 1);
    assert_eq!(claimed.token.lease_epoch, 1);
    assert_eq!(claimed.token.host_epoch, host.epoch());

    let renewal =
        heartbeat(&mut connection, &claimed.token, 1_500, 1_000).expect("renew live lease");
    assert_eq!(renewal.expires_at_ms, 2_500);

    let committed =
        submit_attempt_result(&mut connection, &claimed.token, 1_600, "sha256:result-1")
            .expect("commit current result");
    assert_eq!(
        committed,
        SubmitOutcome::Committed {
            job_state: JobState::Succeeded,
            attempt_no: 1
        }
    );
    assert_eq!(job_state(&connection, "job-1"), "succeeded");
    assert_eq!(node_state(&connection, "job-1", "node-1"), "succeeded");
    assert_eq!(
        attempt_state(&connection, "job-1", "node-1", 1),
        "succeeded"
    );
    assert_eq!(
        attempt_result(&connection, "job-1", "node-1", 1).as_deref(),
        Some("sha256:result-1")
    );

    let duplicate =
        submit_attempt_result(&mut connection, &claimed.token, 1_700, "sha256:result-1")
            .expect("duplicate result with same hash is idempotent");
    assert_eq!(duplicate, SubmitOutcome::AlreadySucceeded { attempt_no: 1 });
    let conflict = submit_attempt_result(&mut connection, &claimed.token, 1_700, "sha256:other")
        .expect_err("different result cannot overwrite a committed attempt");
    assert!(matches!(conflict, LeaseError::ResultConflict { .. }));

    let cancel = cancel_job(&mut connection, host.epoch(), "job-1")
        .expect("cancel on terminal job is reported");
    assert_eq!(
        cancel,
        CancelOutcome::AlreadyTerminal {
            state: JobState::Succeeded
        }
    );
    assert_eq!(job_state(&connection, "job-1"), "succeeded");
    assert_eq!(
        attempt_result(&connection, "job-1", "node-1", 1).as_deref(),
        Some("sha256:result-1")
    );
}

#[test]
fn active_lease_blocks_reclaim_and_expiry_rotates_lease_epoch() {
    let workspace = TempWorkspace::new("reclaim");
    let host = WorkspaceHost::open(workspace.path()).expect("acquire host");
    let mut connection = open_workspace_connection(workspace.path()).expect("open workspace db");
    create_job_with_node(&mut connection, host.epoch(), "job-1", "node-1").expect("seed job");

    let first = claim_node_attempt(
        &mut connection,
        host.epoch(),
        "job-1",
        "node-1",
        1_000,
        1_000,
    )
    .expect("claim lease");
    assert_eq!(first.expires_at_ms, 2_000);

    let active = claim_node_attempt(
        &mut connection,
        host.epoch(),
        "job-1",
        "node-1",
        1_999,
        1_000,
    )
    .expect_err("live lease must not be stolen");
    assert!(matches!(
        active,
        LeaseError::LeaseStillActive {
            expires_at_ms: 2_000
        }
    ));

    let second = claim_node_attempt(
        &mut connection,
        host.epoch(),
        "job-1",
        "node-1",
        2_000,
        1_000,
    )
    .expect("expired lease is reclaimable");
    assert_eq!(second.token.attempt_no, 2);
    assert_eq!(second.token.lease_epoch, 2);
    assert_eq!(second.token.host_epoch, host.epoch());
    assert_eq!(attempt_state(&connection, "job-1", "node-1", 1), "expired");

    let stale_heartbeat = heartbeat(&mut connection, &first.token, 2_001, 1_000)
        .expect_err("old attempt cannot renew after rotation");
    assert!(matches!(
        stale_heartbeat,
        LeaseError::LeaseSuperseded {
            current_attempt_no: 2,
            current_lease_epoch: 2
        }
    ));
    let stale_submit = submit_attempt_result(&mut connection, &first.token, 2_001, "sha256:stale")
        .expect_err("old attempt cannot submit after rotation");
    assert!(matches!(
        stale_submit,
        LeaseError::LeaseSuperseded {
            current_attempt_no: 2,
            current_lease_epoch: 2
        }
    ));

    let committed = submit_attempt_result(&mut connection, &second.token, 2_001, "sha256:current")
        .expect("current attempt commits");
    assert_eq!(
        committed,
        SubmitOutcome::Committed {
            job_state: JobState::Succeeded,
            attempt_no: 2
        }
    );

    let stale_after_commit =
        submit_attempt_result(&mut connection, &first.token, 2_002, "sha256:stale-again")
            .expect_err("old attempt stays rejected after current commit");
    assert!(matches!(
        stale_after_commit,
        LeaseError::LeaseSuperseded { .. }
    ));
    assert_eq!(job_state(&connection, "job-1"), "succeeded");
    assert_eq!(
        attempt_result(&connection, "job-1", "node-1", 2).as_deref(),
        Some("sha256:current")
    );
    assert_eq!(
        attempt_result(&connection, "job-1", "node-1", 1),
        None,
        "stale attempt must not gain a result"
    );
}

#[test]
fn heartbeat_fails_at_expiry_boundary_without_extending_lease() {
    let workspace = TempWorkspace::new("heartbeat-boundary");
    let host = WorkspaceHost::open(workspace.path()).expect("acquire host");
    let mut connection = open_workspace_connection(workspace.path()).expect("open workspace db");
    create_job_with_node(&mut connection, host.epoch(), "job-1", "node-1").expect("seed job");
    let claimed = claim_node_attempt(&mut connection, host.epoch(), "job-1", "node-1", 1_000, 100)
        .expect("claim lease");
    assert_eq!(claimed.expires_at_ms, 1_100);

    let renewed = heartbeat(&mut connection, &claimed.token, 1_050, 100)
        .expect("heartbeat before expiry extends lease");
    assert_eq!(renewed.expires_at_ms, 1_150);

    let expired = heartbeat(&mut connection, &claimed.token, 1_150, 100)
        .expect_err("heartbeat exactly at expiry must fail");
    assert!(matches!(
        expired,
        LeaseError::LeaseExpired {
            expired_at_ms: 1_150
        }
    ));
    assert_eq!(
        attempt_expiry(&connection, "job-1", "node-1", 1),
        1_150,
        "rejected heartbeat must not modify lease expiry"
    );

    let late_submit = submit_attempt_result(&mut connection, &claimed.token, 1_150, "sha256:late")
        .expect_err("submit at expiry must fail");
    assert!(matches!(
        late_submit,
        LeaseError::LeaseExpired {
            expired_at_ms: 1_150
        }
    ));
    assert_eq!(job_state(&connection, "job-1"), "running");
    assert_eq!(node_state(&connection, "job-1", "node-1"), "running");
    assert_eq!(attempt_result(&connection, "job-1", "node-1", 1), None);
}

#[test]
fn real_clock_lease_expiry_allows_reclaim() {
    let workspace = TempWorkspace::new("real-clock");
    let host = WorkspaceHost::open(workspace.path()).expect("acquire host");
    let mut connection = open_workspace_connection(workspace.path()).expect("open workspace db");
    create_job_with_node(&mut connection, host.epoch(), "job-1", "node-1").expect("seed job");
    let claimed = claim_node_attempt(
        &mut connection,
        host.epoch(),
        "job-1",
        "node-1",
        unix_time_ms(),
        80,
    )
    .expect("claim short lease");

    thread::sleep(Duration::from_millis(220));
    let expired = heartbeat(&mut connection, &claimed.token, unix_time_ms(), 80)
        .expect_err("real time passed the lease expiry");
    assert!(matches!(expired, LeaseError::LeaseExpired { .. }));

    let reclaim = claim_node_attempt(
        &mut connection,
        host.epoch(),
        "job-1",
        "node-1",
        unix_time_ms(),
        5_000,
    )
    .expect("expired real lease can be reclaimed");
    assert_eq!(reclaim.token.attempt_no, 2);
    let committed = submit_attempt_result(
        &mut connection,
        &reclaim.token,
        unix_time_ms(),
        "sha256:real-clock",
    )
    .expect("new attempt commits after real expiry");
    assert_eq!(
        committed,
        SubmitOutcome::Committed {
            job_state: JobState::Succeeded,
            attempt_no: 2
        }
    );
}

#[test]
fn host_epoch_rotation_rejects_stale_connection() {
    let workspace = TempWorkspace::new("host-epoch");
    let first_host = WorkspaceHost::open(workspace.path()).expect("acquire first host");
    let old_epoch = first_host.epoch();
    let mut old_connection =
        open_workspace_connection(workspace.path()).expect("open old workspace connection");
    create_job_with_node(&mut old_connection, old_epoch, "job-1", "node-1").expect("seed job");
    let old_lease = claim_node_attempt(
        &mut old_connection,
        old_epoch,
        "job-1",
        "node-1",
        unix_time_ms(),
        60_000,
    )
    .expect("claim lease under first host");
    drop(first_host);

    let new_host = WorkspaceHost::open(workspace.path()).expect("acquire second host");
    assert_eq!(new_host.epoch(), 2);

    let heartbeat_error = heartbeat(&mut old_connection, &old_lease.token, unix_time_ms(), 1_000)
        .expect_err("old host epoch cannot renew a lease");
    assert!(matches!(
        heartbeat_error,
        LeaseError::OldHostEpoch {
            supplied: 1,
            current: 2
        }
    ));
    let submit_error = submit_attempt_result(
        &mut old_connection,
        &old_lease.token,
        unix_time_ms(),
        "sha256:stale",
    )
    .expect_err("old host epoch cannot submit a result");
    assert!(matches!(
        submit_error,
        LeaseError::OldHostEpoch {
            supplied: 1,
            current: 2
        }
    ));
    let cancel_error = cancel_job(&mut old_connection, old_epoch, "job-1")
        .expect_err("old host epoch cannot cancel a job");
    assert!(matches!(
        cancel_error,
        LeaseError::OldHostEpoch {
            supplied: 1,
            current: 2
        }
    ));
    let claim_error = claim_node_attempt(
        &mut old_connection,
        old_epoch,
        "job-1",
        "node-1",
        unix_time_ms(),
        60_000,
    )
    .expect_err("old host epoch cannot claim a lease");
    assert!(matches!(
        claim_error,
        LeaseError::OldHostEpoch {
            supplied: 1,
            current: 2
        }
    ));

    let mut new_connection =
        open_workspace_connection(workspace.path()).expect("open new workspace connection");
    let new_lease = claim_node_attempt(
        &mut new_connection,
        new_host.epoch(),
        "job-1",
        "node-1",
        unix_time_ms(),
        60_000,
    )
    .expect("new host reclaims old-host lease immediately");
    assert_eq!(new_lease.token.attempt_no, 2);
    assert_eq!(new_lease.token.lease_epoch, 2);
    assert_eq!(new_lease.token.host_epoch, 2);

    let stale_after_reclaim = submit_attempt_result(
        &mut old_connection,
        &old_lease.token,
        unix_time_ms(),
        "sha256:stale-again",
    )
    .expect_err("old connection stays fenced after reclaim");
    assert!(matches!(
        stale_after_reclaim,
        LeaseError::OldHostEpoch { .. }
    ));

    let committed = submit_attempt_result(
        &mut new_connection,
        &new_lease.token,
        unix_time_ms(),
        "sha256:current",
    )
    .expect("new host epoch commits");
    assert_eq!(
        committed,
        SubmitOutcome::Committed {
            job_state: JobState::Succeeded,
            attempt_no: 2
        }
    );
    assert_eq!(attempt_result(&new_connection, "job-1", "node-1", 1), None);
    assert_eq!(
        attempt_result(&new_connection, "job-1", "node-1", 2).as_deref(),
        Some("sha256:current")
    );
}

#[test]
fn cancel_prevents_submission_and_remains_terminal() {
    let workspace = TempWorkspace::new("cancel");
    let host = WorkspaceHost::open(workspace.path()).expect("acquire host");
    let mut connection = open_workspace_connection(workspace.path()).expect("open workspace db");
    create_job_with_node(&mut connection, host.epoch(), "job-1", "node-1").expect("seed job");
    let claimed = claim_node_attempt(
        &mut connection,
        host.epoch(),
        "job-1",
        "node-1",
        1_000,
        1_000,
    )
    .expect("claim lease");

    let cancel = cancel_job(&mut connection, host.epoch(), "job-1").expect("cancel running job");
    assert_eq!(
        cancel,
        CancelOutcome::Cancelled {
            previous_state: JobState::Running
        }
    );
    assert_eq!(job_state(&connection, "job-1"), "cancelled");
    assert_eq!(node_state(&connection, "job-1", "node-1"), "cancelled");
    assert_eq!(
        attempt_state(&connection, "job-1", "node-1", 1),
        "cancelled"
    );

    let late_submit =
        submit_attempt_result(&mut connection, &claimed.token, 1_100, "sha256:cancelled")
            .expect_err("cancelled job rejects worker result");
    assert!(matches!(late_submit, LeaseError::JobCancelled));
    assert_eq!(attempt_result(&connection, "job-1", "node-1", 1), None);

    let second_cancel =
        cancel_job(&mut connection, host.epoch(), "job-1").expect("second cancel is reported");
    assert_eq!(
        second_cancel,
        CancelOutcome::AlreadyTerminal {
            state: JobState::Cancelled
        }
    );
    let reclaim = claim_node_attempt(
        &mut connection,
        host.epoch(),
        "job-1",
        "node-1",
        1_100,
        1_000,
    )
    .expect_err("cancelled job cannot be claimed");
    assert!(matches!(reclaim, LeaseError::JobCancelled));
    assert_eq!(job_state(&connection, "job-1"), "cancelled");
}

#[test]
fn cancel_and_submit_race_has_one_terminal_state() {
    let workspace = TempWorkspace::new("cancel-race");
    let host = WorkspaceHost::open(workspace.path()).expect("acquire host");
    let mut submit_wins = 0_u32;
    let mut cancel_wins = 0_u32;

    for iteration in 0..20 {
        let job_id = format!("job-race-{iteration}");
        let node_id = "node-1";
        let mut setup = open_workspace_connection(workspace.path()).expect("open setup connection");
        create_job_with_node(&mut setup, host.epoch(), &job_id, node_id).expect("seed race job");
        let claimed = claim_node_attempt(&mut setup, host.epoch(), &job_id, node_id, 1_000, 60_000)
            .expect("claim race lease");

        let barrier = Arc::new(Barrier::new(2));
        let submit_handle = {
            let barrier = Arc::clone(&barrier);
            let workspace_path = workspace.path().to_path_buf();
            let token = claimed.token.clone();
            thread::spawn(move || {
                let mut connection =
                    open_workspace_connection(&workspace_path).expect("open submit connection");
                barrier.wait();
                submit_attempt_result(&mut connection, &token, 1_100, "sha256:race-result")
            })
        };
        let cancel_handle = {
            let barrier = Arc::clone(&barrier);
            let workspace_path = workspace.path().to_path_buf();
            let host_epoch = host.epoch();
            let job_id = job_id.clone();
            thread::spawn(move || {
                let mut connection =
                    open_workspace_connection(&workspace_path).expect("open cancel connection");
                barrier.wait();
                cancel_job(&mut connection, host_epoch, &job_id)
            })
        };

        let submit_outcome = submit_handle.join().expect("join submit thread");
        let cancel_outcome = cancel_handle.join().expect("join cancel thread");
        let verification =
            open_workspace_connection(workspace.path()).expect("open verification connection");

        match &submit_outcome {
            Ok(SubmitOutcome::Committed {
                job_state: JobState::Succeeded,
                attempt_no: 1,
            }) => {
                match cancel_outcome {
                    Ok(CancelOutcome::AlreadyTerminal {
                        state: JobState::Succeeded,
                    }) => {}
                    other => {
                        panic!("cancel must not regress a committed job in {job_id}: {other:?}")
                    }
                }
                assert_eq!(job_state(&verification, &job_id), "succeeded");
                assert_eq!(
                    attempt_state(&verification, &job_id, node_id, 1),
                    "succeeded"
                );
                assert_eq!(
                    attempt_result(&verification, &job_id, node_id, 1).as_deref(),
                    Some("sha256:race-result")
                );
                submit_wins += 1;
            }
            Err(LeaseError::JobCancelled) => {
                match cancel_outcome {
                    Ok(CancelOutcome::Cancelled {
                        previous_state: JobState::Running,
                    }) => {}
                    other => panic!("cancel must win when it commits first in {job_id}: {other:?}"),
                }
                assert_eq!(job_state(&verification, &job_id), "cancelled");
                assert_eq!(
                    attempt_state(&verification, &job_id, node_id, 1),
                    "cancelled"
                );
                assert_eq!(attempt_result(&verification, &job_id, node_id, 1), None);
                cancel_wins += 1;
            }
            other => panic!("unexpected submit outcome in {job_id}: {other:?}"),
        }
    }

    println!(
        "cancel/submit race over 20 iterations: submit_won={submit_wins}, cancel_won={cancel_wins}"
    );
    assert_eq!(submit_wins + cancel_wins, 20);
}

#[test]
fn failed_job_update_rolls_back_attempt_and_node_commit() {
    let workspace = TempWorkspace::new("submit-rollback");
    let host = WorkspaceHost::open(workspace.path()).expect("acquire host");
    let mut connection = open_workspace_connection(workspace.path()).expect("open workspace db");
    create_job_with_node(&mut connection, host.epoch(), "job-1", "node-1").expect("seed job");
    let claimed = claim_node_attempt(
        &mut connection,
        host.epoch(),
        "job-1",
        "node-1",
        1_000,
        1_000,
    )
    .expect("claim lease");

    connection
        .execute_batch(
            "CREATE TRIGGER fail_job_commit BEFORE UPDATE ON jobs
             BEGIN SELECT RAISE(ABORT, 'injected job commit failure'); END;",
        )
        .expect("install job update failure trigger");
    let error = submit_attempt_result(&mut connection, &claimed.token, 1_100, "sha256:injected")
        .expect_err("injected failure must surface");
    assert!(matches!(error, LeaseError::Sqlite(_)));
    assert_eq!(job_state(&connection, "job-1"), "running");
    assert_eq!(node_state(&connection, "job-1", "node-1"), "running");
    assert_eq!(attempt_state(&connection, "job-1", "node-1", 1), "running");
    assert_eq!(attempt_result(&connection, "job-1", "node-1", 1), None);

    connection
        .execute_batch("DROP TRIGGER fail_job_commit;")
        .expect("remove job update failure trigger");
    let committed = submit_attempt_result(&mut connection, &claimed.token, 1_200, "sha256:retry")
        .expect("retry succeeds after failure source removed");
    assert_eq!(
        committed,
        SubmitOutcome::Committed {
            job_state: JobState::Succeeded,
            attempt_no: 1
        }
    );
    assert_eq!(
        attempt_result(&connection, "job-1", "node-1", 1).as_deref(),
        Some("sha256:retry")
    );
}

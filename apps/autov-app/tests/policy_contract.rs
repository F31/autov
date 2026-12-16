use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{GrantId, ProjectId, WorkspaceId};
use autov_contracts::policy::{
    ApprovalOrigin, AuthorizationAction, BudgetState, GrantIssueRequest,
};
use autov_core::policy::{
    authorize_action, consume_grant, issue_grant, mark_budget_unknown, release_budget,
    revoke_grant, AuthorizationCheck,
};
use autov_core::transaction::within_transaction;
use autov_infra::SqliteUnitOfWork;
use std::path::PathBuf;
use std::sync::{Arc, Barrier};
use std::time::{SystemTime, UNIX_EPOCH};

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path =
            std::env::temp_dir().join(format!("autov-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&path)?;
        Ok(Self { path })
    }
    fn database(&self) -> PathBuf {
        self.path.join("autov.db")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn plan_hash() -> ContentHash {
    ContentHash::from_bytes(b"network-plan")
}

fn project_id() -> ProjectId {
    ProjectId::new("project-policy").expect("project id")
}

fn workspace_id() -> WorkspaceId {
    WorkspaceId::new("default").expect("workspace id")
}

fn destination() -> String {
    "https://example.invalid/upload".to_owned()
}

fn grant_request(
    origin: ApprovalOrigin,
    grant_id: &str,
    remaining_uses: u32,
    expires_at_ms: Option<i64>,
) -> GrantIssueRequest {
    GrantIssueRequest {
        grant_id: GrantId::new(grant_id).expect("grant id"),
        workspace_id: workspace_id(),
        project_id: Some(project_id()),
        actor: "actor".to_owned(),
        action: AuthorizationAction::Network,
        origin,
        plan_id: None,
        plan_hash: Some(plan_hash()),
        agent_run_id: None,
        data_classes: Default::default(),
        destinations: [destination()].into_iter().collect(),
        cost_upper_bound: 1_000,
        resource_limits: None,
        issued_at_ms: 1_000,
        expires_at_ms,
        policy_epoch: 1,
        remaining_uses,
    }
}

fn check(now_ms: i64) -> AuthorizationCheck {
    AuthorizationCheck {
        workspace_id: workspace_id(),
        project_id: Some(project_id()),
        actor: "actor".to_owned(),
        action: AuthorizationAction::Network,
        plan_hash: plan_hash(),
        agent_run_id: None,
        cost: 500,
        destinations: [destination()].into_iter().collect(),
        data_classes: Default::default(),
        now_ms,
        policy_epoch: 1,
    }
}

fn grant_id(value: &str) -> GrantId {
    GrantId::new(value).expect("grant id")
}

#[test]
fn agent_and_mcp_origins_cannot_issue_grants() {
    let dir = TestDir::new("c06-self-auth").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
    for origin in [ApprovalOrigin::Agent, ApprovalOrigin::Mcp] {
        let error = issue_grant(
            &mut uow,
            grant_request(origin, "grant-untrusted", 1, Some(5_000)),
        )
        .expect_err("untrusted origin must be rejected");
        assert_eq!(error.code, ErrorCode::AuthorizationRequired);
    }
    let trusted = issue_grant(
        &mut uow,
        grant_request(
            ApprovalOrigin::TrustedLocalUserUi,
            "grant-trusted",
            1,
            Some(5_000),
        ),
    )
    .expect("trusted channel can issue");
    assert_eq!(trusted.grant_id.as_str(), "grant-trusted");
}

#[test]
fn local_default_is_allowed_without_grant_and_scope_limits_are_enforced() {
    let dir = TestDir::new("c06-scope").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
    let mut local = check(2_000);
    local.action = AuthorizationAction::LocalCompute;
    assert!(authorize_action(&local, None).allowed);
    assert!(!authorize_action(&check(2_000), None).allowed);

    issue_grant(
        &mut uow,
        grant_request(
            ApprovalOrigin::TrustedLocalUserUi,
            "grant-scope",
            2,
            Some(5_000),
        ),
    )
    .expect("issue grant");
    let grant = within_transaction(&mut uow, |repositories| {
        repositories.policy().get_grant(&grant_id("grant-scope"))
    })
    .expect("read")
    .expect("grant");
    let allowed = authorize_action(&check(2_000), Some(&grant));
    assert!(allowed.allowed);

    let mut wrong_destination = check(2_000);
    wrong_destination
        .destinations
        .insert("https://other.invalid".to_owned());
    assert_eq!(
        authorize_action(&wrong_destination, Some(&grant))
            .error
            .map(|error| error.code),
        Some(ErrorCode::AuthorizationRequired)
    );

    let mut wrong_plan = check(2_000);
    wrong_plan.plan_hash = ContentHash::from_bytes(b"other-plan");
    assert_eq!(
        authorize_action(&wrong_plan, Some(&grant))
            .error
            .map(|error| error.code),
        Some(ErrorCode::AuthorizationRequired)
    );

    let mut too_expensive = check(2_000);
    too_expensive.cost = 1_001;
    assert_eq!(
        authorize_action(&too_expensive, Some(&grant))
            .error
            .map(|error| error.code),
        Some(ErrorCode::BudgetExceeded)
    );
}

#[test]
fn expired_and_revoked_grants_are_rejected_and_history_remains() {
    let dir = TestDir::new("c06-revoke").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
    issue_grant(
        &mut uow,
        grant_request(
            ApprovalOrigin::TrustedLocalUserUi,
            "grant-expired",
            1,
            Some(1_500),
        ),
    )
    .expect("issue expired grant");
    let grant = within_transaction(&mut uow, |repositories| {
        repositories.policy().get_grant(&grant_id("grant-expired"))
    })
    .expect("read")
    .expect("grant");
    assert_eq!(
        authorize_action(&check(2_000), Some(&grant))
            .error
            .map(|error| error.code),
        Some(ErrorCode::AuthorizationExpired)
    );

    issue_grant(
        &mut uow,
        grant_request(
            ApprovalOrigin::TrustedLocalUserUi,
            "grant-revoke",
            2,
            Some(5_000),
        ),
    )
    .expect("issue revoke grant");
    let entry =
        consume_grant(&mut uow, &grant_id("grant-revoke"), &check(2_000)).expect("reserve budget");
    revoke_grant(&mut uow, &grant_id("grant-revoke"), 2_100).expect("revoke");
    let grant = within_transaction(&mut uow, |repositories| {
        repositories.policy().get_grant(&grant_id("grant-revoke"))
    })
    .expect("read")
    .expect("grant");
    assert_eq!(
        authorize_action(&check(2_200), Some(&grant))
            .error
            .map(|error| error.code),
        Some(ErrorCode::AuthorizationRevoked)
    );
    let stored = within_transaction(&mut uow, |repositories| {
        repositories.policy().get_budget_entry(&entry.entry_id)
    })
    .expect("read")
    .expect("budget history retained");
    assert_eq!(stored.state, BudgetState::Reserved);
}

#[test]
fn concurrent_grant_consumers_only_consume_available_uses() {
    let dir = TestDir::new("c06-concurrent").expect("temp dir");
    let db = dir.database();
    {
        let mut uow = SqliteUnitOfWork::open(&db).expect("sqlite");
        issue_grant(
            &mut uow,
            grant_request(
                ApprovalOrigin::TrustedLocalUserUi,
                "grant-concurrent",
                1,
                Some(5_000),
            ),
        )
        .expect("issue grant");
    }
    let barrier = Arc::new(Barrier::new(2));
    let mut handles = Vec::new();
    for _ in 0..2 {
        let db = db.clone();
        let barrier = Arc::clone(&barrier);
        let check = check(2_000);
        handles.push(std::thread::spawn(move || {
            let mut uow = SqliteUnitOfWork::open(&db).expect("sqlite");
            barrier.wait();
            consume_grant(&mut uow, &grant_id("grant-concurrent"), &check)
        }));
    }
    let outcomes: Vec<_> = handles
        .into_iter()
        .map(|handle| handle.join().expect("thread"))
        .collect();
    assert_eq!(outcomes.iter().filter(|outcome| outcome.is_ok()).count(), 1);
    assert_eq!(
        outcomes
            .iter()
            .filter(|outcome| matches!(outcome, Err(error) if error.code == ErrorCode::AuthorizationExhausted))
            .count(),
        1
    );
}

#[test]
fn unknown_budget_is_retained_and_only_reconciled_explicitly() {
    let dir = TestDir::new("c06-budget").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
    issue_grant(
        &mut uow,
        grant_request(
            ApprovalOrigin::TrustedLocalUserUi,
            "grant-budget",
            2,
            Some(5_000),
        ),
    )
    .expect("issue grant");
    let entry = consume_grant(&mut uow, &grant_id("grant-budget"), &check(2_000)).expect("reserve");
    let unknown = mark_budget_unknown(&mut uow, &entry.entry_id).expect("mark unknown");
    assert_eq!(unknown.state, BudgetState::Unknown);
    let still_unknown = within_transaction(&mut uow, |repositories| {
        repositories.policy().get_budget_entry(&entry.entry_id)
    })
    .expect("read")
    .expect("entry");
    assert_eq!(still_unknown.state, BudgetState::Unknown);
    let released = release_budget(&mut uow, &entry.entry_id).expect("explicit reconcile");
    assert_eq!(released.state, BudgetState::Released);
}

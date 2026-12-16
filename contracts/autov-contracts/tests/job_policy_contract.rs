use autov_contracts::ids::{GrantId, WorkspaceId};
use autov_contracts::job::{AttemptState, JobState};
use autov_contracts::policy::{
    ApprovalGrant, ApprovalOrigin, AuthorizationAction, AuthorizationTier, GrantIssuer,
};

#[test]
fn terminal_job_states_never_transition() {
    for state in [JobState::Succeeded, JobState::Failed, JobState::Cancelled] {
        assert!(state.is_terminal());
        for next in [
            JobState::Queued,
            JobState::Running,
            JobState::Verifying,
            JobState::Succeeded,
            JobState::Failed,
            JobState::Cancelled,
        ] {
            assert!(!state.can_transition_to(next));
        }
    }
    assert!(JobState::Queued.can_transition_to(JobState::Running));
    assert!(JobState::Running.can_transition_to(JobState::Cancelling));
    assert!(JobState::Cancelling.can_transition_to(JobState::Cancelled));
    assert!(!JobState::Queued.can_transition_to(JobState::Succeeded));
    assert_eq!(AttemptState::Succeeded, AttemptState::Succeeded);
}

#[test]
fn approval_grant_rejects_empty_or_revoked_invalid_shapes() {
    let grant = ApprovalGrant {
        grant_id: GrantId::new("grant-1").expect("id"),
        workspace_id: WorkspaceId::new("default").expect("id"),
        project_id: None,
        actor: "user".to_owned(),
        action: AuthorizationAction::Export,
        issuer: GrantIssuer::TrustedLocalUser,
        plan_id: None,
        plan_hash: None,
        agent_run_id: None,
        data_classes: Default::default(),
        destinations: Default::default(),
        cost_upper_bound: 0,
        resource_limits: None,
        issued_at_ms: 0,
        expires_at_ms: None,
        policy_epoch: 1,
        remaining_uses: 1,
        revoked: true,
        revoked_at_ms: None,
    };
    assert!(grant.validate().is_err());
}

#[test]
fn authorization_tiers_and_origins_are_explicit_presets_not_implicit_grants() {
    assert!(AuthorizationAction::LocalCompute.is_local_default());
    assert!(AuthorizationAction::LocalFileWrite.is_local_default());
    assert!(!AuthorizationAction::Export.is_local_default());
    assert!(!AuthorizationAction::Network.is_local_default());
    assert_eq!(
        AuthorizationTier::minimum_for(AuthorizationAction::LocalCompute),
        AuthorizationTier::LocalSafe
    );
    assert_eq!(
        AuthorizationTier::minimum_for(AuthorizationAction::Network),
        AuthorizationTier::ControlledCloud
    );
    assert_eq!(
        AuthorizationTier::minimum_for(AuthorizationAction::Publish),
        AuthorizationTier::ConfirmEveryStep
    );
    assert!(ApprovalOrigin::TrustedLocalUserUi.is_trusted());
    assert!(ApprovalOrigin::PreconfiguredLocalPolicy.is_trusted());
    for origin in [
        ApprovalOrigin::Agent,
        ApprovalOrigin::Mcp,
        ApprovalOrigin::Skill,
        ApprovalOrigin::Knowledge,
        ApprovalOrigin::Template,
    ] {
        assert!(!origin.is_trusted());
    }
}

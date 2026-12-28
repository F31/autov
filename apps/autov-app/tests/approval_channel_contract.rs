use autov_app::service::HostService;
use autov_contracts::api::{
    CreateImportPlanRequest, HostHandshakeRequest, HostRequest, HostResponse,
    IssueApprovalGrantRequest, HOST_PROTOCOL_VERSION,
};
use autov_contracts::capability::{
    CapabilityHealth, CapabilityId, FileSource, MediaComposeRequest, MediaComposeResult,
    MediaProbeRequest, MediaProbeResult, RenderSpec, RenderedFrames, SourceFetchPurpose,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{GrantId, WorkspaceId};
use autov_contracts::plan::{EffectKind, PlanEnvelope};
use autov_contracts::policy::{AuthorizationAction, GrantIssuer};
use autov_contracts::ports::{
    CancelToken, MediaComposeProvider, MediaProbeProvider, Providers, Scene2DRenderer,
};
use autov_core::compiler::compile_probe;
use autov_core::plan::{create_plan, start_job};
use autov_infra::SqliteUnitOfWork;
use autov_kernel::{ClientConfig, HostClient, HostServer, HostSession, ServerConfig};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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

struct UnusedRenderer;
impl Scene2DRenderer for UnusedRenderer {
    fn render_frames(
        &self,
        _spec: &RenderSpec,
        _output_dir: &Path,
        _cancel: &CancelToken,
    ) -> CoreResult<RenderedFrames> {
        Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "approval test does not execute render nodes",
        ))
    }
}

struct UnusedProbe;
impl MediaProbeProvider for UnusedProbe {
    fn probe(
        &self,
        _request: &MediaProbeRequest,
        _cancel: &CancelToken,
    ) -> CoreResult<MediaProbeResult> {
        Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "approval test does not execute probe nodes",
        ))
    }
}

struct UnusedComposer;
impl MediaComposeProvider for UnusedComposer {
    fn compose_frames(
        &self,
        _request: &MediaComposeRequest,
        _cancel: &CancelToken,
    ) -> CoreResult<MediaComposeResult> {
        Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "approval test does not execute compose nodes",
        ))
    }
}

fn providers() -> Arc<Providers> {
    Arc::new(Providers {
        renderer: Arc::new(UnusedRenderer),
        media_probe: Arc::new(UnusedProbe),
        media_compose: Arc::new(UnusedComposer),
        media_ops: None,
        source_fetch: None,
        local_import: None,
    })
}

fn workspace_id() -> WorkspaceId {
    WorkspaceId::new("default").expect("workspace id")
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn paid_plan(uow: &mut SqliteUnitOfWork) -> Result<PlanEnvelope, Box<dyn std::error::Error>> {
    let mut contract = compile_probe(
        &workspace_id(),
        &FileSource {
            path: "source.mp4".to_owned(),
            content_hash: ContentHash::from_bytes(b"source"),
            byte_len: 6,
        },
    )?;
    contract.effects.insert(EffectKind::Paid);
    contract.cost_upper_bound = 100;
    Ok(create_plan(uow, contract)?)
}

fn grant_request(
    plan: &PlanEnvelope,
    grant_id: &str,
    expires_at_ms: Option<i64>,
) -> IssueApprovalGrantRequest {
    IssueApprovalGrantRequest {
        grant_id: GrantId::new(grant_id).expect("grant id"),
        plan_id: plan.plan_id.clone(),
        actor: "test".to_owned(),
        action: AuthorizationAction::Paid,
        remaining_uses: 1,
        expires_at_ms,
    }
}

#[test]
fn trusted_approver_issues_and_revokes_plan_bound_grants_over_ipc(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("approval-channel")?;
    let session = HostSession::acquire(&dir.path).expect("host session");
    let epoch = session.epoch();
    let plan = {
        let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
        paid_plan(&mut uow)?
    };
    let executable = std::env::current_exe()?;
    let service = HostService::new(dir.path.clone(), workspace_id(), epoch, providers())
        .with_trusted_approver(Some(executable.clone()));

    let denied = service.handle_for_client(
        HostRequest::IssueApprovalGrant(grant_request(
            &plan,
            "grant-untrusted",
            Some(now_ms() + 60_000),
        )),
        Some(Path::new("C:/untrusted/autov.exe")),
    );
    assert!(matches!(
        denied,
        HostResponse::Error(error) if error.code == ErrorCode::AuthorizationRequired
    ));
    let denied_without_context = service.handle(HostRequest::IssueApprovalGrant(grant_request(
        &plan,
        "grant-no-context",
        Some(now_ms() + 60_000),
    )));
    assert!(matches!(
        denied_without_context,
        HostResponse::Error(error) if error.code == ErrorCode::AuthorizationRequired
    ));
    let wrong_action = service.handle_for_client(
        HostRequest::IssueApprovalGrant(IssueApprovalGrantRequest {
            action: AuthorizationAction::Network,
            ..grant_request(&plan, "grant-wrong-action", Some(now_ms() + 60_000))
        }),
        Some(executable.as_path()),
    );
    assert!(matches!(
        wrong_action,
        HostResponse::Error(error) if error.code == ErrorCode::ValidationFailed
    ));
    let expired = service.handle_for_client(
        HostRequest::IssueApprovalGrant(grant_request(
            &plan,
            "grant-expired",
            Some(now_ms().saturating_sub(1)),
        )),
        Some(executable.as_path()),
    );
    assert!(matches!(
        expired,
        HostResponse::Error(error) if error.code == ErrorCode::ValidationFailed
    ));

    let server = HostServer::bind(
        session,
        workspace_id(),
        "approval-test",
        ServerConfig::default(),
    )
    .expect("bind server");
    let shutdown = server.shutdown_handle();
    let server_thread = thread::spawn(move || {
        server.serve_with_context(move |request, context| {
            service.handle_for_client(request, context.client_image_path.as_deref())
        })
    });
    let handshake = HostHandshakeRequest {
        workspace_id: workspace_id(),
        protocol_version: HOST_PROTOCOL_VERSION,
        expected_instance_epoch: None,
    };
    let mut client = HostClient::connect(&dir.path, &handshake, ClientConfig::default())?;

    let response = client.request(&HostRequest::GetPlan {
        plan_id: plan.plan_id.clone(),
    })?;
    match response {
        HostResponse::Plan(returned) => {
            assert_eq!(returned.canonical_plan_hash, plan.canonical_plan_hash);
        }
        other => panic!("unexpected plan response: {other:?}"),
    }

    let first_grant = GrantId::new("grant-approval-1").expect("grant id");
    let response = client.request(&HostRequest::IssueApprovalGrant(grant_request(
        &plan,
        first_grant.as_str(),
        Some(now_ms() + 60_000),
    )))?;
    let grant = match response {
        HostResponse::Grant(grant) => grant,
        other => panic!("unexpected approval response: {other:?}"),
    };
    assert_eq!(grant.issuer, GrantIssuer::TrustedLocalUser);
    assert_eq!(grant.plan_hash, Some(plan.canonical_plan_hash.clone()));
    assert_eq!(grant.cost_upper_bound, 100);
    assert_eq!(grant.remaining_uses, 1);

    let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
    let started = start_job(
        &mut uow,
        &plan.plan_id,
        "test",
        "approval-start",
        std::slice::from_ref(&first_grant),
        now_ms(),
    )
    .expect("start with trusted grant");
    assert!(started.created);

    let second_grant = GrantId::new("grant-approval-2").expect("grant id");
    let response = client.request(&HostRequest::IssueApprovalGrant(grant_request(
        &plan,
        second_grant.as_str(),
        Some(now_ms() + 60_000),
    )))?;
    assert!(matches!(response, HostResponse::Grant(_)));
    let response = client.request(&HostRequest::RevokeApprovalGrant {
        grant_id: second_grant.clone(),
    })?;
    match response {
        HostResponse::Grant(grant) => assert!(grant.revoked),
        other => panic!("unexpected revoke response: {other:?}"),
    }
    let revoked = start_job(
        &mut uow,
        &plan.plan_id,
        "test",
        "approval-revoked",
        &[second_grant],
        now_ms(),
    )
    .expect_err("revoked grant must not start a job");
    assert_eq!(revoked.code, ErrorCode::AuthorizationRevoked);

    drop(client);
    shutdown.shutdown().expect("shutdown");
    server_thread.join().expect("server thread").expect("serve");
    Ok(())
}

#[test]
fn policy_epoch_advance_invalidates_existing_grants() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("policy-epoch")?;
    let plan = {
        let mut uow = SqliteUnitOfWork::open(dir.database())?;
        paid_plan(&mut uow)?
    };
    let executable = std::env::current_exe()?;
    let service = HostService::new(dir.path.clone(), workspace_id(), 1, providers())
        .with_trusted_approver(Some(executable.clone()));

    let initial = match service.handle(HostRequest::GetPolicyEpoch) {
        HostResponse::PolicyEpoch(epoch) => epoch,
        other => panic!("unexpected policy epoch response: {other:?}"),
    };
    assert_eq!(initial, 1);
    let denied = service.handle(HostRequest::AdvancePolicyEpoch {
        expected_epoch: initial,
    });
    assert!(matches!(
        denied,
        HostResponse::Error(error) if error.code == ErrorCode::AuthorizationRequired
    ));
    let advanced = match service.handle_for_client(
        HostRequest::AdvancePolicyEpoch {
            expected_epoch: initial,
        },
        Some(executable.as_path()),
    ) {
        HostResponse::PolicyEpoch(epoch) => epoch,
        other => panic!("unexpected policy epoch response: {other:?}"),
    };
    assert_eq!(advanced, 2);

    let response = service.handle_for_client(
        HostRequest::IssueApprovalGrant(grant_request(
            &plan,
            "grant-epoch-2",
            Some(now_ms() + 60_000),
        )),
        Some(executable.as_path()),
    );
    let grant = match response {
        HostResponse::Grant(grant) => grant,
        other => panic!("unexpected approval response: {other:?}"),
    };
    assert_eq!(grant.policy_epoch, 2);

    let advanced = match service.handle_for_client(
        HostRequest::AdvancePolicyEpoch {
            expected_epoch: advanced,
        },
        Some(executable.as_path()),
    ) {
        HostResponse::PolicyEpoch(epoch) => epoch,
        other => panic!("unexpected policy epoch response: {other:?}"),
    };
    assert_eq!(advanced, 3);
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let stale = start_job(
        &mut uow,
        &plan.plan_id,
        "test",
        "stale-epoch-start",
        &[grant.grant_id],
        now_ms(),
    )
    .expect_err("an old-epoch grant must not start a job");
    assert_eq!(stale.code, ErrorCode::PolicyEpochStale);

    let stale_advance = service.handle_for_client(
        HostRequest::AdvancePolicyEpoch { expected_epoch: 2 },
        Some(executable.as_path()),
    );
    assert!(matches!(
        stale_advance,
        HostResponse::Error(error) if error.code == ErrorCode::PolicyEpochStale
    ));
    let current = match service.handle(HostRequest::GetPolicyEpoch) {
        HostResponse::PolicyEpoch(epoch) => epoch,
        other => panic!("unexpected policy epoch response: {other:?}"),
    };
    assert_eq!(current, 3);
    Ok(())
}

#[test]
fn capability_probe_requires_trusted_channel_and_persists_snapshot(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("capability-probe")?;
    let executable = std::env::current_exe()?;
    let service = HostService::new(dir.path.clone(), workspace_id(), 1, providers())
        .with_trusted_approver(Some(executable.clone()));
    let denied = service.handle(HostRequest::ProbeCapabilities);
    assert!(matches!(
        denied,
        HostResponse::Error(error) if error.code == ErrorCode::AuthorizationRequired
    ));
    let response =
        service.handle_for_client(HostRequest::ProbeCapabilities, Some(executable.as_path()));
    let snapshot = match response {
        HostResponse::CapabilityRegistry(snapshot) => snapshot,
        other => panic!("unexpected capability registry response: {other:?}"),
    };
    assert!(snapshot.supports("scene2d.render"));
    assert!(!snapshot.supports("source.fetch"));
    let media_probe = snapshot
        .entries
        .iter()
        .find(|entry| entry.capability_id == CapabilityId::MediaProbe)
        .expect("media probe entry");
    assert_eq!(media_probe.health, CapabilityHealth::Available);
    let source_fetch = snapshot
        .entries
        .iter()
        .find(|entry| entry.capability_id == CapabilityId::SourceFetch)
        .expect("source fetch entry");
    assert_eq!(source_fetch.health, CapabilityHealth::NotInstalled);
    let listed = match service.handle(HostRequest::ListCapabilitySnapshots) {
        HostResponse::CapabilitySnapshots(snapshots) => snapshots,
        other => panic!("unexpected capability snapshot list: {other:?}"),
    };
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].snapshot_hash()?, snapshot.snapshot_hash()?);
    Ok(())
}

#[test]
fn approval_cli_requires_an_interactive_terminal() -> Result<(), Box<dyn std::error::Error>> {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_autov-approve"))
        .args([
            "grant",
            "--workspace",
            "unused-workspace",
            "--plan",
            "plan-test",
            "--grant-id",
            "grant-test",
            "--actor",
            "test",
            "--action",
            "paid",
        ])
        .stdin(Stdio::null())
        .output()?;
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("interactive terminal"),
        "unexpected approval CLI error: {stderr}"
    );
    Ok(())
}

#[test]
fn import_url_cli_requires_an_interactive_terminal() -> Result<(), Box<dyn std::error::Error>> {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_autov-approve"))
        .args([
            "import-url",
            "--workspace",
            "unused-workspace",
            "--url",
            "https://platform.example.invalid/clip.png?token=secret",
            "--purpose",
            "import_for_editing",
            "--max-bytes",
            "1024",
            "--declarant",
            "test-user",
        ])
        .stdin(Stdio::null())
        .output()?;
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("interactive terminal"),
        "unexpected import-url CLI error: {stderr}"
    );
    Ok(())
}

#[test]
fn import_file_cli_requires_an_interactive_terminal() -> Result<(), Box<dyn std::error::Error>> {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_autov-approve"))
        .args([
            "import-file",
            "--workspace",
            "unused-workspace",
            "--path",
            "unused.png",
            "--purpose",
            "import_for_editing",
            "--max-bytes",
            "1024",
            "--declarant",
            "test-user",
        ])
        .stdin(Stdio::null())
        .output()?;
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("interactive terminal"),
        "unexpected import-file CLI error: {stderr}"
    );
    Ok(())
}

#[test]
fn component_pack_lifecycle_cli_requires_an_interactive_terminal(
) -> Result<(), Box<dyn std::error::Error>> {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_autov-approve"))
        .args([
            "component-pack-state",
            "--workspace",
            "unused-workspace",
            "--pack",
            "pack-test",
            "--version",
            "1.0.0",
            "--state",
            "disabled",
        ])
        .stdin(Stdio::null())
        .output()?;
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("interactive terminal"),
        "unexpected component pack lifecycle CLI error: {stderr}"
    );
    Ok(())
}

#[test]
fn host_binary_denies_approval_from_an_untrusted_executable(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("approval-host-untrusted")?;
    let plan = {
        let mut uow = SqliteUnitOfWork::open(dir.database()).expect("sqlite");
        paid_plan(&mut uow)?
    };
    let host_executable = Path::new(env!("CARGO_BIN_EXE_autov-core-host"));
    assert!(
        host_executable
            .with_file_name(if cfg!(windows) {
                "autov-approve.exe"
            } else {
                "autov-approve"
            })
            .is_file(),
        "autov-approve must be built next to autov-core-host"
    );
    let mut host = Command::new(host_executable)
        .arg("--workspace")
        .arg(&dir.path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let handshake = HostHandshakeRequest {
        workspace_id: workspace_id(),
        protocol_version: HOST_PROTOCOL_VERSION,
        expected_instance_epoch: None,
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut client = loop {
        match HostClient::connect(&dir.path, &handshake, ClientConfig::default()) {
            Ok(client) => break client,
            Err(error) => {
                if Instant::now() >= deadline {
                    let _ = host.kill();
                    let _ = host.wait();
                    return Err(format!("host did not become available: {error}").into());
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
    };
    let response = client.request(&HostRequest::GetPlan {
        plan_id: plan.plan_id.clone(),
    })?;
    assert!(matches!(response, HostResponse::Plan(_)));
    let response = client.request(&HostRequest::IssueApprovalGrant(grant_request(
        &plan,
        "grant-host-untrusted",
        Some(now_ms() + 60_000),
    )))?;
    assert!(matches!(
        response,
        HostResponse::Error(error) if error.code == ErrorCode::AuthorizationRequired
    ));
    let response = client.request(&HostRequest::CreateImportPlan(CreateImportPlanRequest {
        url: "https://platform.example.invalid/clip.png".to_owned(),
        purpose: SourceFetchPurpose::ImportForEditing,
        access_right_confirmed: true,
        use_right_confirmed: true,
        declarant: "untrusted-test".to_owned(),
        max_bytes: 1024,
        acquired_at_ms: now_ms(),
    }))?;
    assert!(matches!(
        response,
        HostResponse::Error(error) if error.code == ErrorCode::AuthorizationRequired
    ));
    drop(client);
    let _ = host.kill();
    let _ = host.wait();
    Ok(())
}

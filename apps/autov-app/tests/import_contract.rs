use autov_app::service::HostService;
use autov_contracts::api::{
    CreateImportPlanRequest, HostRequest, HostResponse, IssueApprovalGrantRequest, StartJobRequest,
};
use autov_contracts::capability::{
    MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult, RenderSpec,
    RenderedFrames, SourceFetchPurpose, SourceFetchRequest, SourceFetchResult,
};
use autov_contracts::content::{AssetKind, ContentHash, RepresentationKind, RightsStatus};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{GrantId, JobId, WorkspaceId};
use autov_contracts::job::{Job, JobState};
use autov_contracts::plan::{
    EffectKind, InputRef, OperationKind, PlanBody, PlanPurpose, PlanScope,
};
use autov_contracts::policy::AuthorizationAction;
use autov_contracts::ports::{
    CancelToken, MediaComposeProvider, MediaProbeProvider, Providers, Scene2DRenderer,
    SourceFetchProvider,
};
use autov_core::transaction::within_transaction;
use autov_infra::{FileBlobStore, SqliteUnitOfWork};
use autov_providers::SafeSourceFetchProvider;
use std::path::{Path, PathBuf};
use std::sync::Arc;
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
            "import test does not execute render nodes",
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
            "import test does not execute media probe nodes",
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
            "import test does not execute compose nodes",
        ))
    }
}

struct FakeSourceFetchProvider {
    fail: bool,
}

impl SourceFetchProvider for FakeSourceFetchProvider {
    fn fetch(
        &self,
        request: &SourceFetchRequest,
        cancel: &CancelToken,
    ) -> CoreResult<SourceFetchResult> {
        if cancel.is_cancelled() {
            return Err(CoreError::new(ErrorCode::Cancelled, "cancelled"));
        }
        let destination = Path::new(&request.destination_dir);
        std::fs::create_dir_all(destination).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!("create fake import staging: {error}"),
            )
        })?;
        let bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        let output = destination.join("source.bin");
        std::fs::write(&output, &bytes).map_err(|error| {
            CoreError::new(ErrorCode::Io, format!("write fake import file: {error}"))
        })?;
        if self.fail {
            return Err(
                CoreError::new(ErrorCode::Io, "simulated source fetch failure")
                    .with_stage("fake.source_fetch"),
            );
        }
        Ok(SourceFetchResult {
            output_path: output.to_string_lossy().into_owned(),
            content_hash: ContentHash::from_bytes(&bytes),
            media_type: "image/png".to_owned(),
            byte_len: bytes.len() as u64,
            requested_url: "https://platform.example.invalid/clip.png?<redacted>".to_owned(),
            final_url: "https://platform.example.invalid/clip.png?<redacted>".to_owned(),
            redirect_count: 0,
        })
    }
}

fn providers(fail: bool) -> Arc<Providers> {
    providers_with(Arc::new(FakeSourceFetchProvider { fail }))
}

fn providers_with(source_fetch: Arc<dyn SourceFetchProvider>) -> Arc<Providers> {
    Arc::new(Providers {
        renderer: Arc::new(UnusedRenderer),
        media_probe: Arc::new(UnusedProbe),
        media_compose: Arc::new(UnusedComposer),
        source_fetch: Some(source_fetch),
    })
}

fn real_providers() -> Arc<Providers> {
    providers_with(Arc::new(
        SafeSourceFetchProvider::from_system_roots().expect("system trust roots"),
    ))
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

fn import_request(
    access_right_confirmed: bool,
    use_right_confirmed: bool,
    acquired_at_ms: i64,
) -> CreateImportPlanRequest {
    CreateImportPlanRequest {
        url: "https://platform.example.invalid/clip.png?token=signed-secret".to_owned(),
        purpose: SourceFetchPurpose::ImportForEditing,
        access_right_confirmed,
        use_right_confirmed,
        declarant: "local-user".to_owned(),
        max_bytes: 1024 * 1024,
        acquired_at_ms,
    }
}

fn trusted_path() -> PathBuf {
    std::env::current_exe().expect("test executable path")
}

fn create_plan(
    service: &HostService,
    trusted: &Path,
    request: CreateImportPlanRequest,
) -> Result<autov_contracts::plan::PlanEnvelope, CoreError> {
    match service.handle_for_client(HostRequest::CreateImportPlan(request), Some(trusted)) {
        HostResponse::Plan(plan) => Ok(plan),
        HostResponse::Error(error) => Err(error),
        other => panic!("unexpected create import plan response: {other:?}"),
    }
}

fn issue_network_grant(
    service: &HostService,
    trusted: &Path,
    plan_id: &autov_contracts::ids::PlanId,
    grant_id: &GrantId,
) -> autov_contracts::policy::ApprovalGrant {
    let response = service.handle_for_client(
        HostRequest::IssueApprovalGrant(IssueApprovalGrantRequest {
            grant_id: grant_id.clone(),
            plan_id: plan_id.clone(),
            actor: "cli".to_owned(),
            action: AuthorizationAction::Network,
            remaining_uses: 1,
            expires_at_ms: Some(now_ms() + 60_000),
        }),
        Some(trusted),
    );
    match response {
        HostResponse::Grant(grant) => grant,
        HostResponse::Error(error) => panic!("grant failed: {error}"),
        other => panic!("unexpected grant response: {other:?}"),
    }
}

fn start_import(
    service: &HostService,
    plan_id: &autov_contracts::ids::PlanId,
    grant: &GrantId,
) -> Job {
    let response = service.handle(HostRequest::StartJob(StartJobRequest {
        plan_id: plan_id.clone(),
        actor: "cli".to_owned(),
        idempotency_key: "import-test".to_owned(),
        grant_ids: vec![grant.clone()],
    }));
    match response {
        HostResponse::JobStarted(started) => started.job,
        HostResponse::Error(error) => panic!("start import failed: {error}"),
        other => panic!("unexpected start response: {other:?}"),
    }
}

fn wait_for_terminal(service: &HostService, job_id: &JobId) -> Job {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let response = service.handle(HostRequest::GetJob {
            job_id: job_id.clone(),
        });
        let job = match response {
            HostResponse::Job(Some(job)) => job,
            HostResponse::Job(None) => panic!("job {job_id} disappeared"),
            HostResponse::Error(error) => panic!("get job failed: {error}"),
            other => panic!("unexpected job response: {other:?}"),
        };
        if job.state.is_terminal() {
            return job;
        }
        assert!(
            Instant::now() < deadline,
            "job did not become terminal in time: {job:?}"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn service(workspace: &TestDir, fail: bool) -> HostService {
    service_with_providers(workspace, providers(fail))
}

fn service_with_providers(workspace: &TestDir, providers: Arc<Providers>) -> HostService {
    HostService::new(workspace.path.clone(), workspace_id(), 1, providers)
        .with_trusted_approver(Some(trusted_path()))
}

#[test]
fn import_plan_requires_trusted_rights_confirmation_and_network_grant(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("import-plan")?;
    let service = service(&directory, false);
    let trusted = trusted_path();
    let acquired_at_ms = now_ms();

    let denied = service.handle(HostRequest::CreateImportPlan(import_request(
        true,
        true,
        acquired_at_ms,
    )));
    assert!(matches!(
        denied,
        HostResponse::Error(error) if error.code == ErrorCode::AuthorizationRequired
    ));
    let unconfirmed = create_plan(
        &service,
        &trusted,
        import_request(false, true, acquired_at_ms),
    )
    .expect_err("unconfirmed access right must be rejected");
    assert_eq!(unconfirmed.code, ErrorCode::AuthorizationRequired);

    let plan = create_plan(
        &service,
        &trusted,
        import_request(true, true, acquired_at_ms),
    )?;
    assert!(matches!(plan.contract.scope, PlanScope::Workspace { .. }));
    assert_eq!(plan.contract.purpose, PlanPurpose::Import);
    assert!(matches!(
        plan.contract.body,
        PlanBody::Operation(ref spec) if spec.operation_kind == OperationKind::Import
    ));
    if let PlanBody::Operation(spec) = &plan.contract.body {
        assert!(matches!(
            spec.input_refs.as_slice(),
            [InputRef::DirectUrl { url }] if url == "https://platform.example.invalid/clip.png?token=signed-secret"
        ));
    }
    assert_eq!(
        plan.contract.approved_data_destinations,
        std::collections::BTreeSet::from(["https://platform.example.invalid".to_owned()])
    );
    assert!(plan.contract.effects.contains(&EffectKind::Network));
    assert_eq!(
        autov_core::plan::required_authorization_actions(&plan.contract),
        std::collections::BTreeSet::from([AuthorizationAction::Network])
    );
    assert_eq!(plan.contract.graph.nodes.len(), 1);
    let no_grant = service.handle(HostRequest::StartJob(StartJobRequest {
        plan_id: plan.plan_id.clone(),
        actor: "cli".to_owned(),
        idempotency_key: "import-no-grant".to_owned(),
        grant_ids: Vec::new(),
    }));
    assert!(matches!(
        no_grant,
        HostResponse::Error(error) if error.code == ErrorCode::AuthorizationRequired
    ));
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    let projects = within_transaction(&mut uow, |repositories| {
        repositories.projects().list_projects(&workspace_id())
    })?;
    assert!(projects.is_empty());
    Ok(())
}

#[test]
fn authorized_import_registers_asset_rights_and_report() -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("import-success")?;
    let service = service(&directory, false);
    let trusted = trusted_path();
    let plan = create_plan(&service, &trusted, import_request(true, true, now_ms()))?;
    let grant_id = GrantId::new("grant-import-success")?;
    issue_network_grant(&service, &trusted, &plan.plan_id, &grant_id);
    let started = start_import(&service, &plan.plan_id, &grant_id);
    let job = wait_for_terminal(&service, &started.job_id);
    assert_eq!(job.state, JobState::Succeeded, "{job:?}");

    let result = match service.handle(HostRequest::GetJobResult {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::JobResult(result) => result,
        other => panic!("unexpected job result response: {other:?}"),
    };
    assert!(result.artifacts.is_empty());
    let report = result
        .import_report
        .as_ref()
        .expect("successful import must register an ImportReport");
    assert_eq!(report.job_id, job.job_id);
    assert_eq!(report.plan_id, plan.plan_id);
    assert_eq!(report.purpose, SourceFetchPurpose::ImportForEditing);
    assert_eq!(report.media_type, "image/png");
    assert_eq!(
        report.requested_url,
        "https://platform.example.invalid/clip.png?<redacted>"
    );
    assert!(!report.requested_url.contains("signed-secret"));
    assert_eq!(report.rights.access_right, RightsStatus::Declared);
    assert_eq!(report.rights.use_right, RightsStatus::Declared);
    assert!(!report.rights.commercial_use);
    assert!(!report.rights.distribution);
    assert_eq!(report.rights.commercial_right, RightsStatus::Unknown);
    assert_eq!(report.rights.distribution_right, RightsStatus::Unknown);
    assert_eq!(report.rights.attribution_right, RightsStatus::Unknown);
    assert_eq!(report.rights.declarant.as_deref(), Some("local-user"));

    let fetched_report = match service.handle(HostRequest::GetImportReport {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::ImportReport(report) => report,
        other => panic!("unexpected import report response: {other:?}"),
    };
    assert_eq!(fetched_report.as_ref(), Some(report));
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    let asset = within_transaction(&mut uow, |repositories| {
        repositories.content().get_asset(&report.asset_id)
    })?
    .expect("import asset must exist");
    assert_eq!(asset.content_hash, report.content_hash);
    assert_eq!(asset.media_type, report.media_type);
    assert_eq!(asset.byte_len, report.byte_len);
    assert_eq!(asset.rights.access_right, RightsStatus::Declared);
    assert_eq!(asset.rights.use_right, RightsStatus::Declared);
    assert!(!asset.rights.commercial_use);
    assert_eq!(asset.rights.declarant.as_deref(), Some("local-user"));
    assert_eq!(asset.kind, AssetKind::SourceAsset);
    let detail = match service.handle(HostRequest::GetAsset {
        asset_id: report.asset_id.clone(),
    }) {
        HostResponse::Asset(Some(detail)) => detail,
        other => panic!("unexpected asset response: {other:?}"),
    };
    assert_eq!(detail.asset, asset);
    assert_eq!(detail.representations.len(), 1);
    assert_eq!(
        detail.representations[0].representation_kind,
        RepresentationKind::Original
    );
    assert!(detail.representations[0].artifact_id.is_none());
    assert_eq!(detail.representations[0].content_hash, report.content_hash);
    assert!(detail.usages.is_empty());
    assert!(detail.relations.is_empty());
    let listed = match service.handle(HostRequest::ListAssets) {
        HostResponse::Assets(assets) => assets,
        other => panic!("unexpected asset list response: {other:?}"),
    };
    assert_eq!(listed, vec![asset]);
    let projects = within_transaction(&mut uow, |repositories| {
        repositories.projects().list_projects(&workspace_id())
    })?;
    assert!(projects.is_empty());
    let blobs = FileBlobStore::open(directory.path.join(".autov"))?;
    assert!(blobs.exists(&report.content_hash));
    Ok(())
}

#[test]
fn failed_import_registers_no_asset_or_report() -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("import-failure")?;
    let service = service(&directory, true);
    let trusted = trusted_path();
    let plan = create_plan(&service, &trusted, import_request(true, true, now_ms()))?;
    let grant_id = GrantId::new("grant-import-failure")?;
    issue_network_grant(&service, &trusted, &plan.plan_id, &grant_id);
    let started = start_import(&service, &plan.plan_id, &grant_id);
    let job = wait_for_terminal(&service, &started.job_id);
    assert_eq!(job.state, JobState::Failed, "{job:?}");
    let result = match service.handle(HostRequest::GetJobResult {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::JobResult(result) => result,
        other => panic!("unexpected job result response: {other:?}"),
    };
    assert!(result.artifacts.is_empty());
    assert!(result.import_report.is_none());
    let report = match service.handle(HostRequest::GetImportReport { job_id: job.job_id }) {
        HostResponse::ImportReport(report) => report,
        other => panic!("unexpected import report response: {other:?}"),
    };
    assert!(report.is_none());
    let connection = rusqlite::Connection::open(directory.database())?;
    let assets: i64 =
        connection.query_row("SELECT COUNT(*) FROM content_assets", [], |row| row.get(0))?;
    let reports: i64 =
        connection.query_row("SELECT COUNT(*) FROM content_import_reports", [], |row| {
            row.get(0)
        })?;
    assert_eq!(assets, 0);
    assert_eq!(reports, 0);
    let blobs = FileBlobStore::open(directory.path.join(".autov"))?;
    assert_eq!(std::fs::read_dir(blobs.blobs_dir())?.count(), 0);
    Ok(())
}

#[test]
#[ignore = "requires direct public DNS/network; set AUTOV_PUBLIC_TEST_URL"]
fn public_source_import_registers_asset_and_report() -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::var("AUTOV_PUBLIC_TEST_URL")?;
    let directory = TestDir::new("public-import")?;
    let service = service_with_providers(&directory, real_providers());
    let trusted = trusted_path();
    let plan = create_plan(
        &service,
        &trusted,
        CreateImportPlanRequest {
            url,
            purpose: SourceFetchPurpose::ImportForEditing,
            access_right_confirmed: true,
            use_right_confirmed: true,
            declarant: "public-acceptance".to_owned(),
            max_bytes: 5 * 1024 * 1024,
            acquired_at_ms: now_ms(),
        },
    )?;
    let grant_id = GrantId::new("grant-public-import")?;
    issue_network_grant(&service, &trusted, &plan.plan_id, &grant_id);
    let started = start_import(&service, &plan.plan_id, &grant_id);
    let job = wait_for_terminal(&service, &started.job_id);
    assert_eq!(job.state, JobState::Succeeded, "{job:?}");
    let result = match service.handle(HostRequest::GetJobResult {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::JobResult(result) => result,
        other => panic!("unexpected job result response: {other:?}"),
    };
    let report = result
        .import_report
        .as_ref()
        .expect("public import must register an ImportReport");
    assert_eq!(report.media_type, "image/png");
    assert!(report.byte_len > 0);
    println!(
        "PUBLIC_IMPORT_RESULT media_type={} byte_len={} content_hash={} requested_url={}",
        report.media_type,
        report.byte_len,
        report.content_hash.as_str(),
        report.requested_url
    );
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    let asset = within_transaction(&mut uow, |repositories| {
        repositories.content().get_asset(&report.asset_id)
    })?
    .expect("public import asset must exist");
    assert_eq!(asset.content_hash, report.content_hash);
    assert_eq!(asset.byte_len, report.byte_len);
    let blobs = FileBlobStore::open(directory.path.join(".autov"))?;
    assert!(blobs.exists(&report.content_hash));
    Ok(())
}

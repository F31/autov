use autov_app::service::HostService;
use autov_contracts::api::{
    CreateImportPlanRequest, CreateLocalImportPlanRequest, HostRequest, HostResponse,
    IssueApprovalGrantRequest, StartJobRequest,
};
use autov_contracts::capability::{
    FileSource, MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult,
    RenderSpec, RenderedFrames, SourceFetchPurpose, SourceFetchRequest, SourceFetchResult,
};
use autov_contracts::content::{
    ArtifactKind, AssetKind, ContentHash, DatasetColumnSpec, DatasetImportSpec, DatasetSnapshot,
    DatasetValueKind, ImportSessionState, ImportSourceKind, RepresentationKind, RightsStatus,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{GrantId, JobId, LeaseId, WorkspaceId};
use autov_contracts::job::{
    AttemptState, Job, JobNodeAttempt, JobState, Lease, RemoteOperation, RemoteOperationResolution,
    RemoteOperationState,
};
use autov_contracts::plan::{
    EffectKind, InputRef, OperationKind, PlanBody, PlanPurpose, PlanScope,
};
use autov_contracts::policy::{AuthorizationAction, BudgetState};
use autov_contracts::ports::{
    CancelToken, LocalImportProvider, MediaComposeProvider, MediaProbeProvider, Providers,
    Scene2DRenderer, SourceFetchProvider,
};
use autov_core::job::{reconcile_remote_operation, recover_expired_leases};
use autov_core::plan::{required_authorization_actions, start_job};
use autov_core::transaction::within_transaction;
use autov_infra::{FileBlobStore, SqliteUnitOfWork};
use autov_providers::{LocalFileImportProvider, SafeSourceFetchProvider};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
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

struct TimeoutOnceSourceFetchProvider {
    calls: Arc<AtomicUsize>,
}

impl SourceFetchProvider for TimeoutOnceSourceFetchProvider {
    fn fetch(
        &self,
        request: &SourceFetchRequest,
        cancel: &CancelToken,
    ) -> CoreResult<SourceFetchResult> {
        if cancel.is_cancelled() {
            return Err(CoreError::new(ErrorCode::Cancelled, "cancelled"));
        }
        if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
            return Err(
                CoreError::new(ErrorCode::RemoteTimeout, "simulated remote timeout")
                    .with_stage("fake.source_fetch"),
            );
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
    providers_with_parts(Some(source_fetch), None)
}

fn providers_with_parts(
    source_fetch: Option<Arc<dyn SourceFetchProvider>>,
    local_import: Option<Arc<dyn LocalImportProvider>>,
) -> Arc<Providers> {
    Arc::new(Providers {
        renderer: Arc::new(UnusedRenderer),
        media_probe: Arc::new(UnusedProbe),
        media_compose: Arc::new(UnusedComposer),
        source_fetch,
        local_import,
    })
}

fn real_providers() -> Arc<Providers> {
    providers_with(Arc::new(
        SafeSourceFetchProvider::from_system_roots().expect("system trust roots"),
    ))
}

fn local_providers() -> Arc<Providers> {
    providers_with_parts(None, Some(Arc::new(LocalFileImportProvider::from_env())))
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

fn create_local_plan(
    service: &HostService,
    trusted: &Path,
    request: CreateLocalImportPlanRequest,
) -> Result<autov_contracts::plan::PlanEnvelope, CoreError> {
    match service.handle_for_client(HostRequest::CreateLocalImportPlan(request), Some(trusted)) {
        HostResponse::Plan(plan) => Ok(plan),
        HostResponse::Error(error) => Err(error),
        other => panic!("unexpected create local import plan response: {other:?}"),
    }
}

fn start_without_grants(
    service: &HostService,
    plan_id: &autov_contracts::ids::PlanId,
    key: &str,
) -> Job {
    let response = service.handle(HostRequest::StartJob(StartJobRequest {
        plan_id: plan_id.clone(),
        actor: "cli".to_owned(),
        idempotency_key: key.to_owned(),
        grant_ids: Vec::new(),
    }));
    match response {
        HostResponse::JobStarted(started) => started.job,
        HostResponse::Error(error) => panic!("start local import failed: {error}"),
        other => panic!("unexpected start response: {other:?}"),
    }
}

fn local_import_request(path: &str, max_bytes: u64) -> CreateLocalImportPlanRequest {
    CreateLocalImportPlanRequest {
        source_path: path.to_owned(),
        purpose: SourceFetchPurpose::ImportForEditing,
        access_right_confirmed: true,
        use_right_confirmed: true,
        declarant: "local-user".to_owned(),
        max_bytes,
        acquired_at_ms: now_ms(),
        dataset: None,
    }
}

fn dataset_spec(expected_rows: u64) -> DatasetImportSpec {
    DatasetImportSpec {
        source: "inventory".to_owned(),
        key: "product_id".to_owned(),
        expected_rows: Some(expected_rows),
        columns: vec![
            DatasetColumnSpec {
                name: "product_id".to_owned(),
                kind: DatasetValueKind::String,
                unit: None,
                required: true,
            },
            DatasetColumnSpec {
                name: "price".to_owned(),
                kind: DatasetValueKind::Number,
                unit: Some("ms".to_owned()),
                required: true,
            },
            DatasetColumnSpec {
                name: "stock".to_owned(),
                kind: DatasetValueKind::Number,
                unit: None,
                required: true,
            },
            DatasetColumnSpec {
                name: "active".to_owned(),
                kind: DatasetValueKind::Boolean,
                unit: None,
                required: true,
            },
        ],
    }
}

fn fixture_png_path() -> Result<PathBuf, Box<dyn std::error::Error>> {
    Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("frame_720p.png"))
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

fn wait_for_state(service: &HostService, job_id: &JobId, expected: JobState) -> Job {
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
        if job.state == expected {
            return job;
        }
        assert!(
            !job.state.is_terminal(),
            "job reached a terminal state before {expected:?}: {job:?}"
        );
        assert!(
            Instant::now() < deadline,
            "job did not reach {expected:?} in time: {job:?}"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

struct TimedOutImport {
    directory: TestDir,
    service: HostService,
    calls: Arc<AtomicUsize>,
    job_id: JobId,
}

fn start_timeout_import(label: &str) -> Result<TimedOutImport, Box<dyn std::error::Error>> {
    let directory = TestDir::new(label)?;
    let calls = Arc::new(AtomicUsize::new(0));
    let service = service_with_providers(
        &directory,
        providers_with(Arc::new(TimeoutOnceSourceFetchProvider {
            calls: Arc::clone(&calls),
        })),
    );
    let trusted = trusted_path();
    let plan = create_plan(&service, &trusted, import_request(true, true, now_ms()))?;
    let grant_id = GrantId::new(format!("grant-{label}"))?;
    issue_network_grant(&service, &trusted, &plan.plan_id, &grant_id);
    let started = start_import(&service, &plan.plan_id, &grant_id);
    let job = wait_for_state(&service, &started.job_id, JobState::Reconciling);
    Ok(TimedOutImport {
        directory,
        service,
        calls,
        job_id: job.job_id,
    })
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
    let session = match service.handle(HostRequest::GetImportSession {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::ImportSession(Some(session)) => session,
        other => panic!("unexpected import session response: {other:?}"),
    };
    assert_eq!(session.state, ImportSessionState::Ready);
    assert_eq!(session.source_kind, ImportSourceKind::DirectUrl);
    assert_eq!(session.asset_id.as_ref(), Some(&report.asset_id));
    assert_eq!(session.content_hash.as_ref(), Some(&report.content_hash));
    assert_eq!(
        session.media_type.as_deref(),
        Some(report.media_type.as_str())
    );
    assert_eq!(session.byte_len, Some(report.byte_len));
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
    let report = match service.handle(HostRequest::GetImportReport {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::ImportReport(report) => report,
        other => panic!("unexpected import report response: {other:?}"),
    };
    assert!(report.is_none());
    let session = match service.handle(HostRequest::GetImportSession {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::ImportSession(Some(session)) => session,
        other => panic!("unexpected import session response: {other:?}"),
    };
    assert_eq!(session.state, ImportSessionState::Failed);
    assert!(session.asset_id.is_none());
    assert!(session.closed_at_ms.is_some());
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
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    let operations = within_transaction(&mut uow, |repositories| {
        repositories
            .jobs()
            .list_remote_operations_for_job(&job.job_id)
    })?;
    assert_eq!(operations.len(), 1);
    assert_eq!(operations[0].state, RemoteOperationState::Failed);
    let budget = within_transaction(&mut uow, |repositories| {
        repositories
            .policy()
            .get_budget_entry(&operations[0].budget_entry_id)
    })?
    .expect("budget entry");
    assert_eq!(budget.state, BudgetState::Released);
    Ok(())
}

#[test]
fn remote_timeout_waits_for_reconciliation_and_retry_does_not_duplicate_before_confirmation(
) -> Result<(), Box<dyn std::error::Error>> {
    let timed = start_timeout_import("remote-timeout-retry")?;
    let mut uow = SqliteUnitOfWork::open(timed.directory.database())?;
    let operations = within_transaction(&mut uow, |repositories| {
        repositories
            .jobs()
            .list_remote_operations_for_job(&timed.job_id)
    })?;
    assert_eq!(operations.len(), 1);
    let operation = operations[0].clone();
    assert_eq!(operation.state, RemoteOperationState::Unknown);
    assert_eq!(operation.provider, "source.fetch");
    assert_eq!(operation.request_fingerprint.as_str().len(), 64);
    assert!(operation.provider_task_id.is_none());
    assert_eq!(
        operation.error.as_ref().map(|error| error.code),
        Some(ErrorCode::RemoteTimeout)
    );
    let budget = within_transaction(&mut uow, |repositories| {
        repositories
            .policy()
            .get_budget_entry(&operation.budget_entry_id)
    })?
    .expect("budget entry");
    assert_eq!(budget.state, BudgetState::Unknown);
    assert_eq!(timed.calls.load(Ordering::SeqCst), 1);
    drop(uow);

    timed.service.recover_on_start()?;
    assert_eq!(timed.calls.load(Ordering::SeqCst), 1);
    let still = wait_for_state(&timed.service, &timed.job_id, JobState::Reconciling);
    assert_eq!(still.state, JobState::Reconciling);

    let mut uow = SqliteUnitOfWork::open(timed.directory.database())?;
    reconcile_remote_operation(
        &mut uow,
        &operation.operation_id,
        RemoteOperationResolution::Retry,
        now_ms(),
    )?;
    drop(uow);
    timed.service.recover_on_start()?;
    let job = wait_for_terminal(&timed.service, &timed.job_id);
    assert_eq!(job.state, JobState::Succeeded, "{job:?}");
    assert_eq!(timed.calls.load(Ordering::SeqCst), 2);

    let mut uow = SqliteUnitOfWork::open(timed.directory.database())?;
    let operations = within_transaction(&mut uow, |repositories| {
        repositories
            .jobs()
            .list_remote_operations_for_job(&timed.job_id)
    })?;
    assert_eq!(operations.len(), 2);
    assert_eq!(operations[0].state, RemoteOperationState::Failed);
    assert_eq!(operations[1].state, RemoteOperationState::Succeeded);
    let budget = within_transaction(&mut uow, |repositories| {
        repositories
            .policy()
            .get_budget_entry(&operation.budget_entry_id)
    })?
    .expect("budget entry");
    assert_eq!(budget.state, BudgetState::Committed);
    Ok(())
}

#[test]
fn remote_timeout_can_be_reconciled_to_failed_without_resubmission(
) -> Result<(), Box<dyn std::error::Error>> {
    let timed = start_timeout_import("remote-timeout-fail")?;
    let mut uow = SqliteUnitOfWork::open(timed.directory.database())?;
    let operations = within_transaction(&mut uow, |repositories| {
        repositories
            .jobs()
            .list_remote_operations_for_job(&timed.job_id)
    })?;
    assert_eq!(operations.len(), 1);
    let operation = operations[0].clone();
    assert_eq!(operation.state, RemoteOperationState::Unknown);
    let budget = within_transaction(&mut uow, |repositories| {
        repositories
            .policy()
            .get_budget_entry(&operation.budget_entry_id)
    })?
    .expect("budget entry");
    assert_eq!(budget.state, BudgetState::Unknown);
    drop(uow);

    let mut uow = SqliteUnitOfWork::open(timed.directory.database())?;
    reconcile_remote_operation(
        &mut uow,
        &operation.operation_id,
        RemoteOperationResolution::Fail,
        now_ms(),
    )?;
    drop(uow);
    let job = wait_for_terminal(&timed.service, &timed.job_id);
    assert_eq!(job.state, JobState::Failed, "{job:?}");
    assert_eq!(timed.calls.load(Ordering::SeqCst), 1);
    let mut uow = SqliteUnitOfWork::open(timed.directory.database())?;
    let operations = within_transaction(&mut uow, |repositories| {
        repositories
            .jobs()
            .list_remote_operations_for_job(&timed.job_id)
    })?;
    assert_eq!(operations.len(), 1);
    assert_eq!(operations[0].state, RemoteOperationState::Failed);
    let budget = within_transaction(&mut uow, |repositories| {
        repositories
            .policy()
            .get_budget_entry(&operation.budget_entry_id)
    })?
    .expect("budget entry");
    assert_eq!(budget.state, BudgetState::Released);
    Ok(())
}

#[test]
fn startup_recovery_keeps_submitted_remote_operation_reconciling(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("remote-recovery")?;
    let service = service(&directory, false);
    let trusted = trusted_path();
    let plan = create_plan(&service, &trusted, import_request(true, true, now_ms()))?;
    let grant_id = GrantId::new("grant-remote-recovery")?;
    issue_network_grant(&service, &trusted, &plan.plan_id, &grant_id);
    let now = now_ms();
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    let started = start_job(
        &mut uow,
        &plan.plan_id,
        "cli",
        "remote-recovery",
        &[grant_id],
        now,
    )?;
    let job_id = started.job.job_id.clone();
    let node = plan
        .contract
        .graph
        .nodes
        .iter()
        .find(|node| node.node_id.as_str() == "source-1")
        .expect("source fetch node");
    let node_id = node.node_id.clone();
    let fingerprint = ContentHash::new(autov_contracts::canonical::canonical_hash(
        &node.parameters,
    )?)?;
    let budget_entry_id = format!(
        "budget-{}-{}",
        job_id,
        &plan.canonical_plan_hash.as_str()[..16]
    );
    let lease_id = LeaseId::new("lease-remote-recovery")?;
    within_transaction(&mut uow, |repositories| {
        let mut job = repositories.jobs().get_job(&job_id)?.expect("job exists");
        let expected_version = job.aggregate_version;
        job.transition(JobState::Running)?;
        job.updated_at_ms = now;
        if !repositories.jobs().update_job_cas(&job, expected_version)? {
            return Err(CoreError::new(
                ErrorCode::LeaseFenced,
                "job fixture version changed",
            ));
        }
        repositories.jobs().insert_attempt(&JobNodeAttempt {
            job_id: job_id.clone(),
            plan_node_id: node_id.clone(),
            attempt_no: 1,
            state: AttemptState::Running,
            lease_epoch: 1,
            lease_ref: Some(lease_id.clone()),
            checkpoint_ref: None,
            result_refs: Vec::new(),
            error: None,
            started_at_ms: Some(now - 1_000),
            ended_at_ms: None,
        })?;
        repositories.jobs().insert_lease(&Lease {
            lease_id: lease_id.clone(),
            job_id: job_id.clone(),
            plan_node_id: node_id.clone(),
            attempt_no: 1,
            lease_epoch: 1,
            expires_at_ms: now - 1,
        })?;
        repositories
            .jobs()
            .insert_remote_operation(&RemoteOperation {
                operation_id: format!("remote-{job_id}-{node_id}-1-1"),
                job_id: job_id.clone(),
                plan_node_id: node_id.clone(),
                attempt_no: 1,
                lease_epoch: 1,
                provider: "source.fetch".to_owned(),
                request_fingerprint: fingerprint.clone(),
                provider_task_id: None,
                state: RemoteOperationState::Submitted,
                budget_entry_id: budget_entry_id.clone(),
                created_at_ms: now,
                updated_at_ms: now,
                resolved_at_ms: None,
                error: None,
            })?;
        Ok(())
    })?;
    let report = recover_expired_leases(&mut uow, now)?;
    assert!(report.reconciling_job_ids.contains(&job_id));
    assert!(!report.requeued_job_ids.contains(&job_id));
    let job = within_transaction(&mut uow, |repositories| {
        repositories.jobs().get_job(&job_id)
    })?
    .expect("job");
    assert_eq!(job.state, JobState::Reconciling);
    let operations = within_transaction(&mut uow, |repositories| {
        repositories.jobs().list_remote_operations_for_job(&job_id)
    })?;
    assert_eq!(operations.len(), 1);
    assert_eq!(operations[0].state, RemoteOperationState::Unknown);
    let budget = within_transaction(&mut uow, |repositories| {
        repositories.policy().get_budget_entry(&budget_entry_id)
    })?
    .expect("budget");
    assert_eq!(budget.state, BudgetState::Unknown);
    let attempt = within_transaction(&mut uow, |repositories| {
        repositories.jobs().latest_attempt(&job_id, &node_id)
    })?
    .expect("attempt");
    assert_eq!(attempt.state, AttemptState::Failed);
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

#[test]
fn local_import_requires_trusted_plan_and_registers_asset_thumbnail_and_session(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("local-import-success")?;
    let service = service_with_providers(&directory, local_providers());
    let trusted = trusted_path();
    let source_path = fixture_png_path()?.to_string_lossy().into_owned();
    let request = local_import_request(&source_path, 4 * 1024 * 1024);
    let denied = service.handle(HostRequest::CreateLocalImportPlan(request.clone()));
    assert!(matches!(
        denied,
        HostResponse::Error(error) if error.code == ErrorCode::AuthorizationRequired
    ));
    let plan = create_local_plan(&service, &trusted, request)?;
    assert!(matches!(plan.contract.scope, PlanScope::Workspace { .. }));
    assert_eq!(plan.contract.purpose, PlanPurpose::Import);
    assert!(matches!(
        plan.contract.body,
        PlanBody::Operation(ref spec) if spec.operation_kind == OperationKind::Import
    ));
    if let PlanBody::Operation(spec) = &plan.contract.body {
        assert!(matches!(
            spec.input_refs.as_slice(),
            [InputRef::File(FileSource { path, .. })] if path.ends_with("frame_720p.png")
        ));
    }
    assert!(plan.contract.effects.contains(&EffectKind::LocalCompute));
    assert!(plan.contract.effects.contains(&EffectKind::LocalFileWrite));
    assert!(!plan.contract.effects.contains(&EffectKind::Network));
    assert!(plan.contract.approved_data_destinations.is_empty());
    assert!(required_authorization_actions(&plan.contract).is_empty());
    assert!(matches!(
        plan.contract.graph.nodes.as_slice(),
        [node] if matches!(
            &node.parameters,
            autov_contracts::plan::NodeParameters::LocalImport { .. }
        )
    ));

    let started = start_without_grants(&service, &plan.plan_id, "local-import");
    let job = wait_for_terminal(&service, &started.job_id);
    assert_eq!(job.state, JobState::Succeeded, "{job:?}");
    let result = match service.handle(HostRequest::GetJobResult {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::JobResult(result) => result,
        other => panic!("unexpected job result response: {other:?}"),
    };
    assert_eq!(result.artifacts.len(), 1);
    assert_eq!(result.artifacts[0].artifact.kind, ArtifactKind::Thumbnail);
    let report = result
        .import_report
        .as_ref()
        .expect("local import must register an ImportReport");
    assert_eq!(report.source_kind, ImportSourceKind::LocalFile);
    assert_eq!(report.source_name, "frame_720p.png");
    assert!(report.requested_url.is_empty());
    assert!(report.final_url.is_empty());
    let format = report
        .format_report
        .as_ref()
        .expect("local import must register a format support report");
    assert!(format.supported);
    assert_eq!(format.detected_format, "png");
    assert_eq!(format.media_type, "image/png");
    assert!(format.thumbnail_generated);
    assert!(!format.proxy_generated);
    assert_eq!(report.media_type, "image/png");
    assert!(report.byte_len > 0);

    let session = match service.handle(HostRequest::GetImportSession {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::ImportSession(Some(session)) => session,
        other => panic!("unexpected import session response: {other:?}"),
    };
    assert_eq!(session.state, ImportSessionState::Ready);
    assert_eq!(session.source_kind, ImportSourceKind::LocalFile);
    assert_eq!(session.source_name, "frame_720p.png");
    assert_eq!(session.asset_id.as_ref(), Some(&report.asset_id));
    assert_eq!(session.content_hash.as_ref(), Some(&report.content_hash));
    assert_eq!(session.media_type.as_deref(), Some("image/png"));
    assert_eq!(session.byte_len, Some(report.byte_len));

    let detail = match service.handle(HostRequest::GetAsset {
        asset_id: report.asset_id.clone(),
    }) {
        HostResponse::Asset(Some(detail)) => detail,
        other => panic!("unexpected asset response: {other:?}"),
    };
    assert_eq!(detail.asset.kind, AssetKind::SourceAsset);
    assert_eq!(
        detail.asset.original_name.as_deref(),
        Some("frame_720p.png")
    );
    assert_eq!(detail.representations.len(), 2);
    let original = detail
        .representations
        .iter()
        .find(|representation| representation.representation_kind == RepresentationKind::Original)
        .expect("original representation");
    assert!(original.artifact_id.is_none());
    let thumbnail = detail
        .representations
        .iter()
        .find(|representation| representation.representation_kind == RepresentationKind::Thumbnail)
        .expect("thumbnail representation");
    assert!(thumbnail.artifact_id.is_some());
    assert!(detail.usages.is_empty());
    assert!(detail.relations.is_empty());
    let listed = match service.handle(HostRequest::ListAssets) {
        HostResponse::Assets(assets) => assets,
        other => panic!("unexpected asset list response: {other:?}"),
    };
    assert_eq!(listed, vec![detail.asset]);
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    let projects = within_transaction(&mut uow, |repositories| {
        repositories.projects().list_projects(&workspace_id())
    })?;
    assert!(projects.is_empty());
    Ok(())
}

#[test]
fn corrupted_local_import_fails_session_without_asset_or_report(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("local-import-corrupt")?;
    let service = service_with_providers(&directory, local_providers());
    let trusted = trusted_path();
    let corrupt_path = directory.path.join("corrupt.png");
    std::fs::write(&corrupt_path, b"\x89PNG\r\n\x1a\nnot a decodable image")?;
    let plan = create_local_plan(
        &service,
        &trusted,
        local_import_request(&corrupt_path.to_string_lossy(), 1024 * 1024),
    )?;
    let started = start_without_grants(&service, &plan.plan_id, "local-corrupt");
    let job = wait_for_terminal(&service, &started.job_id);
    assert_eq!(job.state, JobState::Failed, "{job:?}");
    let result = match service.handle(HostRequest::GetJobResult {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::JobResult(result) => result,
        other => panic!("unexpected job result response: {other:?}"),
    };
    assert!(result.import_report.is_none());
    assert!(result.artifacts.is_empty());
    let report = match service.handle(HostRequest::GetImportReport {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::ImportReport(report) => report,
        other => panic!("unexpected import report response: {other:?}"),
    };
    assert!(report.is_none());
    let session = match service.handle(HostRequest::GetImportSession {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::ImportSession(Some(session)) => session,
        other => panic!("unexpected import session response: {other:?}"),
    };
    assert_eq!(session.state, ImportSessionState::Failed);
    assert!(session.asset_id.is_none());
    assert!(session.error.is_some());
    assert!(session.closed_at_ms.is_some());
    let listed = match service.handle(HostRequest::ListAssets) {
        HostResponse::Assets(assets) => assets,
        other => panic!("unexpected asset list response: {other:?}"),
    };
    assert!(listed.is_empty());
    Ok(())
}

#[test]
fn oversized_local_import_is_rejected_before_plan_creation(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("local-import-oversized")?;
    let service = service_with_providers(&directory, local_providers());
    let trusted = trusted_path();
    let source_path = fixture_png_path()?.to_string_lossy().into_owned();
    let error = create_local_plan(&service, &trusted, local_import_request(&source_path, 1))
        .expect_err("oversized local import must be rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    Ok(())
}

#[test]
fn local_dataset_import_registers_dataset_asset_and_snapshot(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("dataset-import-success")?;
    let service = service_with_providers(&directory, local_providers());
    let trusted = trusted_path();
    let csv_path = directory.path.join("inventory.csv");
    std::fs::write(
        &csv_path,
        "product_id,price,stock,active\np1,12.5ms,10,true\np2,7ms,3,false\n",
    )?;
    let expected_source_hash = ContentHash::from_bytes(&std::fs::read(&csv_path)?);
    let mut request = local_import_request(&csv_path.to_string_lossy(), 1024 * 1024);
    request.dataset = Some(dataset_spec(2));
    let plan = create_local_plan(&service, &trusted, request)?;
    let started = start_without_grants(&service, &plan.plan_id, "dataset-import");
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
        .expect("dataset import must register an ImportReport");
    assert_eq!(report.media_type, "application/json");
    assert_eq!(report.source_kind, ImportSourceKind::LocalFile);
    assert_eq!(report.source_name, "inventory.csv");
    let format = report.format_report.as_ref().expect("format report");
    assert_eq!(format.detected_format, "csv");
    assert_eq!(format.media_type, "application/json");
    let dataset = report.dataset_report.as_ref().expect("dataset report");
    assert_eq!(dataset.row_count, 2);
    assert_eq!(dataset.source, "inventory");
    assert_eq!(dataset.key, "product_id");
    assert_eq!(dataset.source_hash, expected_source_hash);
    assert!(dataset.diagnostics.is_empty());

    let detail = match service.handle(HostRequest::GetAsset {
        asset_id: report.asset_id.clone(),
    }) {
        HostResponse::Asset(Some(detail)) => detail,
        other => panic!("unexpected asset response: {other:?}"),
    };
    assert_eq!(detail.asset.kind, AssetKind::DatasetAsset);
    assert_eq!(detail.asset.media_type, "application/json");
    assert_eq!(
        detail.asset.original_name.as_deref(),
        Some("inventory.csv.snapshot.json")
    );
    assert_eq!(detail.representations.len(), 1);
    assert_eq!(
        detail.representations[0].representation_kind,
        RepresentationKind::Original
    );
    assert_eq!(detail.representations[0].content_hash, report.content_hash);
    let blobs = FileBlobStore::open(directory.path.join(".autov"))?;
    let snapshot_bytes = std::fs::read(blobs.blobs_dir().join(report.content_hash.as_str()))?;
    let snapshot: DatasetSnapshot = serde_json::from_slice(&snapshot_bytes)?;
    assert_eq!(snapshot.report.row_count, 2);
    assert_eq!(snapshot.rows[0]["product_id"], serde_json::json!("p1"));
    assert_eq!(snapshot.rows[0]["price"], serde_json::json!(12.5));
    assert_eq!(snapshot.rows[1]["active"], serde_json::json!(false));

    let session = match service.handle(HostRequest::GetImportSession {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::ImportSession(Some(session)) => session,
        other => panic!("unexpected session response: {other:?}"),
    };
    assert_eq!(session.state, ImportSessionState::Ready);
    assert_eq!(session.source_name, "inventory.csv");
    assert_eq!(session.asset_id.as_ref(), Some(&report.asset_id));
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    let projects = within_transaction(&mut uow, |repositories| {
        repositories.projects().list_projects(&workspace_id())
    })?;
    assert!(projects.is_empty());
    Ok(())
}

#[test]
fn invalid_dataset_rows_fail_import_session_without_asset_or_report(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("dataset-import-invalid")?;
    let service = service_with_providers(&directory, local_providers());
    let trusted = trusted_path();
    let csv_path = directory.path.join("inventory.csv");
    std::fs::write(&csv_path, "product_id,price,stock,active\np1,NaN,10,true\n")?;
    let mut request = local_import_request(&csv_path.to_string_lossy(), 1024 * 1024);
    request.dataset = Some(dataset_spec(1));
    let plan = create_local_plan(&service, &trusted, request)?;
    let started = start_without_grants(&service, &plan.plan_id, "dataset-invalid");
    let job = wait_for_terminal(&service, &started.job_id);
    assert_eq!(job.state, JobState::Failed, "{job:?}");
    let result = match service.handle(HostRequest::GetJobResult {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::JobResult(result) => result,
        other => panic!("unexpected job result response: {other:?}"),
    };
    assert!(result.import_report.is_none());
    assert!(result.artifacts.is_empty());
    let session = match service.handle(HostRequest::GetImportSession {
        job_id: job.job_id.clone(),
    }) {
        HostResponse::ImportSession(Some(session)) => session,
        other => panic!("unexpected session response: {other:?}"),
    };
    assert_eq!(session.state, ImportSessionState::Failed);
    assert!(session.asset_id.is_none());
    assert!(session
        .error
        .as_deref()
        .is_some_and(|error| error.contains("dataset import failed")));
    let listed = match service.handle(HostRequest::ListAssets) {
        HostResponse::Assets(assets) => assets,
        other => panic!("unexpected asset list response: {other:?}"),
    };
    assert!(listed.is_empty());
    Ok(())
}

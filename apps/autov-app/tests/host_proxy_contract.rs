#![cfg(windows)]

use autov_app::host_connect::connect_or_start;
use autov_app::service::HostService;
use autov_contracts::api::{HostRequest, HostResponse, HOST_PROTOCOL_VERSION};
use autov_contracts::capability::{
    CapabilityId, MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult,
    RenderSpec, RenderedFrames,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::WorkspaceId;
use autov_contracts::observation::{
    CapabilityDisclosure, CapabilityDisclosureBody, CapabilityDisclosureLevel,
    CapabilityDisclosureRequest,
};
use autov_contracts::ports::{
    CancelToken, MediaComposeProvider, MediaProbeProvider, Providers, Scene2DRenderer,
};
use autov_kernel::{HostError, HostServer, HostSession, ServerConfig};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

static NEXT_WORKSPACE: AtomicU64 = AtomicU64::new(0);

struct TempWorkspace {
    path: PathBuf,
}

impl TempWorkspace {
    fn new(label: &str) -> Self {
        let id = NEXT_WORKSPACE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "autov-host-proxy-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp workspace");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempWorkspace {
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
            "host proxy test does not execute render nodes",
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
            "host proxy test does not execute media probe nodes",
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
            "host proxy test does not execute compose nodes",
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

#[test]
fn connect_or_start_reuses_the_live_host_and_keeps_one_writer(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TempWorkspace::new("reuse");
    let session = HostSession::acquire(workspace.path())?;
    let workspace_id = WorkspaceId::default_workspace()?;
    let epoch = session.epoch();
    let service = HostService::new(
        workspace.path().to_path_buf(),
        workspace_id.clone(),
        epoch,
        providers(),
    );
    let server = HostServer::bind(
        session,
        workspace_id.clone(),
        "proxy-test",
        ServerConfig::default(),
    )?;
    assert_eq!(server.epoch(), epoch);
    let shutdown = server.shutdown_handle();
    let server_thread = std::thread::Builder::new()
        .name("host-proxy-test".to_owned())
        .spawn(move || {
            server
                .serve(move |request| service.handle(request))
                .map_err(|error| error.to_string())
        })?;

    let mut client = connect_or_start(workspace.path())?;
    assert_eq!(client.instance_epoch(), epoch);
    match client.request(&HostRequest::Info)? {
        HostResponse::Info(info) => {
            assert_eq!(info.workspace_id, workspace_id);
            assert_eq!(info.protocol_version, HOST_PROTOCOL_VERSION);
            assert_eq!(info.instance_epoch, epoch);
        }
        other => panic!("unexpected info response: {other:?}"),
    }
    let second_writer = HostSession::acquire(workspace.path())
        .expect_err("a proxied client must not allow a second workspace writer");
    assert!(matches!(second_writer, HostError::AlreadyRunning { .. }));

    drop(client);
    shutdown.shutdown()?;
    let result = server_thread.join().expect("join proxy host");
    assert!(result.is_ok(), "proxy host failed: {result:?}");

    let session = HostSession::acquire(workspace.path())?;
    assert_eq!(session.epoch(), epoch + 1);
    drop(session);
    Ok(())
}

#[test]
fn capability_disclosure_host_api_exposes_l0_l1_and_l2() -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TempWorkspace::new("capability-disclosure");
    let service = HostService::new(
        workspace.path().to_path_buf(),
        WorkspaceId::default_workspace()?,
        1,
        providers(),
    );
    let l0 = match service.handle(HostRequest::GetCapabilityDisclosure(
        CapabilityDisclosureRequest {
            capability_id: CapabilityId::SourceFetch,
            level: CapabilityDisclosureLevel::L0,
            expected_version: None,
            expected_build_hash: None,
        },
    )) {
        HostResponse::CapabilityDisclosure(disclosure) => disclosure,
        HostResponse::Error(error) => panic!("L0 disclosure failed: {error}"),
        other => panic!("unexpected L0 response: {other:?}"),
    };
    assert_eq!(l0.contract.capability_id, CapabilityId::SourceFetch);
    assert!(matches!(l0.body, CapabilityDisclosureBody::L0 { .. }));
    let version = l0.contract.version.clone();
    let build_hash = l0.contract.build_hash.clone();

    let l1 = match service.handle(HostRequest::GetCapabilityDisclosure(
        CapabilityDisclosureRequest {
            capability_id: CapabilityId::SourceFetch,
            level: CapabilityDisclosureLevel::L1,
            expected_version: Some(version),
            expected_build_hash: Some(build_hash),
        },
    )) {
        HostResponse::CapabilityDisclosure(disclosure) => disclosure,
        HostResponse::Error(error) => panic!("L1 disclosure failed: {error}"),
        other => panic!("unexpected L1 response: {other:?}"),
    };
    assert!(matches!(l1.body, CapabilityDisclosureBody::L1 { .. }));

    let l2 = match service.handle(HostRequest::GetCapabilityDisclosure(
        CapabilityDisclosureRequest {
            capability_id: CapabilityId::SourceFetch,
            level: CapabilityDisclosureLevel::L2,
            expected_version: None,
            expected_build_hash: None,
        },
    )) {
        HostResponse::CapabilityDisclosure(disclosure) => disclosure,
        HostResponse::Error(error) => panic!("L2 disclosure failed: {error}"),
        other => panic!("unexpected L2 response: {other:?}"),
    };
    let estimated_tokens = |disclosure: &CapabilityDisclosure| -> usize {
        let bytes = serde_json::to_vec(disclosure).expect("serialize capability disclosure");
        bytes.len().div_ceil(4).max(1)
    };
    let l0_tokens = estimated_tokens(&l0);
    let l1_tokens = estimated_tokens(&l1);
    let l2_tokens = estimated_tokens(&l2);
    eprintln!(
        "capability disclosure token estimates: L0={l0_tokens} L1={l1_tokens} L2={l2_tokens}"
    );
    assert!(
        l0_tokens < l1_tokens && l1_tokens < l2_tokens,
        "progressive disclosure must grow only as requested: L0={l0_tokens}, L1={l1_tokens}, L2={l2_tokens}"
    );
    match l2.body {
        CapabilityDisclosureBody::L2 { full_schema } => {
            assert!(full_schema.is_object());
            assert!(full_schema.get("properties").is_some());
        }
        other => panic!("expected L2 body, got {other:?}"),
    }
    Ok(())
}

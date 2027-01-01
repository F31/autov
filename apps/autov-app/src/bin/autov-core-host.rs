use autov_app::service::HostService;
use autov_app::worker_heartbeat::WorkerHeartbeatRegistry;
use autov_app::worker_proxy::{
    worker_providers_with_image_resolver, BlobImageResolver, WorkerProcessClient,
};
use autov_contracts::ids::WorkspaceId;
use autov_kernel::{HostServer, HostSession, ServerConfig};
use autov_providers::{LocalFileImportProvider, SafeSourceFetchProvider};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

const HOST_VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("autov-core-host: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut workspace: Option<PathBuf> = None;
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--workspace" => {
                let value = args.next().ok_or("--workspace requires a path")?;
                workspace = Some(PathBuf::from(value));
            }
            "--help" | "-h" => {
                println!("usage: autov-core-host [--workspace <dir>]");
                return Ok(());
            }
            other => return Err(format!("unknown argument {other:?}").into()),
        }
    }
    let workspace = match workspace {
        Some(path) => path,
        None => std::env::current_dir()?,
    };

    let session = HostSession::acquire(&workspace)?;
    let workspace_id = WorkspaceId::default_workspace()?;
    let workspace_root = session.workspace_dir().to_path_buf();
    let instance_epoch = session.epoch();

    let worker_heartbeats = Arc::new(WorkerHeartbeatRegistry::new());
    let worker_client = Arc::new(
        WorkerProcessClient::from_env()?.with_heartbeat_registry(Arc::clone(&worker_heartbeats)),
    );
    let mut providers = worker_providers_with_image_resolver(
        worker_client,
        Some(Arc::new(BlobImageResolver::new(
            workspace_root.join(".autov"),
        ))),
    );
    match SafeSourceFetchProvider::from_system_roots() {
        Ok(provider) => providers.source_fetch = Some(Arc::new(provider)),
        Err(error) => eprintln!("autov-core-host: source.fetch provider disabled: {error}"),
    }
    providers.local_import = Some(Arc::new(LocalFileImportProvider::from_env()));
    let providers = Arc::new(providers);
    let trusted_approver = {
        let current = std::env::current_exe()?;
        let sibling = current.with_file_name(if cfg!(windows) {
            "autov-approve.exe"
        } else {
            "autov-approve"
        });
        if sibling.is_file() {
            Some(sibling)
        } else {
            eprintln!(
                "autov-core-host: trusted approval executable not found at {}; approval mutations are disabled",
                sibling.display()
            );
            None
        }
    };
    let service = HostService::new_with_worker_heartbeats(
        workspace_root,
        workspace_id.clone(),
        instance_epoch,
        providers,
        worker_heartbeats,
    )
    .with_trusted_approver(trusted_approver);
    service.recover_on_start()?;
    let outbox_service = service.clone();
    std::thread::Builder::new()
        .name("autov-outbox".to_owned())
        .spawn(move || loop {
            if let Err(error) = outbox_service.dispatch_pending_events(64) {
                eprintln!("autov-core-host outbox dispatcher: {error}");
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        })?;
    let lease_service = service.clone();
    std::thread::Builder::new()
        .name("autov-lease".to_owned())
        .spawn(move || loop {
            if let Err(error) = lease_service.heartbeat_active_leases() {
                eprintln!("autov-core-host lease heartbeat: {error}");
            }
            std::thread::sleep(std::time::Duration::from_millis(1_000));
        })?;
    let server = HostServer::bind(session, workspace_id, HOST_VERSION, ServerConfig::default())?;
    eprintln!(
        "autov-core-host ready: workspace={} epoch={} pipe={}",
        server.session().workspace_dir().display(),
        server.epoch(),
        server.pipe_name()
    );
    server.serve_with_context(move |request, context| {
        service.handle_for_client(request, context.client_image_path.as_deref())
    })?;
    Ok(())
}

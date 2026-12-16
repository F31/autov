use autov_app::service::HostService;
use autov_contracts::ids::WorkspaceId;
use autov_contracts::ports::{
    MediaComposeProvider, MediaProbeProvider, Providers, Scene2DRenderer,
};
use autov_kernel::{HostServer, HostSession, ServerConfig};
use autov_providers::{FfmpegMediaProvider, SkiaSceneRenderer};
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

    let renderer: Arc<dyn Scene2DRenderer> = Arc::new(SkiaSceneRenderer::new());
    let probe: Arc<dyn MediaProbeProvider> = Arc::new(FfmpegMediaProvider::from_env()?);
    let compose: Arc<dyn MediaComposeProvider> = Arc::new(FfmpegMediaProvider::from_env()?);
    let providers = Arc::new(Providers {
        renderer,
        media_probe: probe,
        media_compose: compose,
        source_fetch: None,
    });
    let service = HostService::new(
        workspace_root,
        workspace_id.clone(),
        instance_epoch,
        providers,
    );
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
    server.serve(move |request| service.handle(request))?;
    Ok(())
}

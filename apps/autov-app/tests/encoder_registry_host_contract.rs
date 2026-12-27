use autov_app::service::HostService;
use autov_app::worker_proxy::{worker_providers, WorkerProcessClient};
use autov_contracts::api::{HostRequest, HostResponse};
use autov_contracts::capability::CapabilityId;
use autov_contracts::ids::WorkspaceId;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn probe_video_encoders_persists_registry_report() {
    if std::env::var_os("AUTOV_FFMPEG").is_none()
        || std::env::var_os("AUTOV_FFPROBE").is_none()
    {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE are not set");
        return;
    }
    let dir = TestDir::new("encoder-registry-host").expect("temp dir");
    let client = Arc::new(WorkerProcessClient::with_command(
        env!("CARGO_BIN_EXE_autov-worker"),
        Vec::new(),
        Duration::from_secs(120),
    ));
    let providers = Arc::new(worker_providers(client));
    let service = HostService::new(
        dir.path.clone(),
        WorkspaceId::new("default").expect("workspace id"),
        1,
        providers,
    );
    let report = match service.handle(HostRequest::ProbeVideoEncoders) {
        HostResponse::VideoEncoderCapabilities(report) => report,
        HostResponse::Error(error) => panic!("encoder probe failed: {error:?}"),
        other => panic!("unexpected encoder probe response: {other:?}"),
    };
    assert_eq!(report.software_default, "libopenh264");
    assert!(report.software_listed);
    assert!(report.software_probe_ok);
    let snapshots = match service.handle(HostRequest::ListCapabilitySnapshots) {
        HostResponse::CapabilitySnapshots(snapshots) => snapshots,
        HostResponse::Error(error) => panic!("list registry failed: {error:?}"),
        other => panic!("unexpected registry response: {other:?}"),
    };
    let persisted = snapshots
        .iter()
        .rev()
        .flat_map(|snapshot| snapshot.entries.iter())
        .find(|entry| entry.capability_id == CapabilityId::MediaOps)
        .expect("persisted media.ops entry");
    assert_eq!(persisted.video_encoders.as_ref(), Some(&report));
}

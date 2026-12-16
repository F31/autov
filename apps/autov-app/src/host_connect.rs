//! Shared local discovery/auto-start helper for Host-backed command binaries.

use autov_contracts::api::{HostHandshakeRequest, HOST_PROTOCOL_VERSION};
use autov_contracts::ids::WorkspaceId;
use autov_kernel::{ClientConfig, HostClient, TransportError};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub fn connect_or_start(workspace: &Path) -> Result<HostClient, Box<dyn std::error::Error>> {
    std::fs::create_dir_all(workspace)?;
    let handshake = HostHandshakeRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        protocol_version: HOST_PROTOCOL_VERSION,
        expected_instance_epoch: None,
    };
    let config = ClientConfig {
        connect_timeout: Duration::from_millis(400),
        ..ClientConfig::default()
    };
    match HostClient::connect(workspace, &handshake, config) {
        Ok(client) => Ok(client),
        Err(error) => {
            if std::env::var_os("AUTOV_NO_AUTOSTART").is_some() {
                return Err(Box::new(error));
            }
            let can_retry = !matches!(
                error,
                TransportError::HandshakeRejected(_)
                    | TransportError::InvalidMessage(_)
                    | TransportError::InvalidInput(_)
                    | TransportError::FrameTooLarge { .. }
            );
            if !can_retry {
                return Err(Box::new(error));
            }
            spawn_host(workspace)?;
            let deadline = Instant::now() + Duration::from_secs(20);
            loop {
                match HostClient::connect(workspace, &handshake, config) {
                    Ok(client) => return Ok(client),
                    Err(last_error) => {
                        if Instant::now() >= deadline {
                            return Err(format!(
                                "could not connect to autov Core Host: {last_error}"
                            )
                            .into());
                        }
                        std::thread::sleep(Duration::from_millis(250));
                    }
                }
            }
        }
    }
}

fn spawn_host(workspace: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let host = match std::env::var_os("AUTOV_CORE_HOST") {
        Some(path) => PathBuf::from(path),
        None => {
            let current = std::env::current_exe()?;
            let sibling = current
                .parent()
                .ok_or("could not determine the executable directory")?
                .join(if cfg!(windows) {
                    "autov-core-host.exe"
                } else {
                    "autov-core-host"
                });
            if !sibling.is_file() {
                return Err(format!(
                    "autov-core-host was not found at {}; start the Core Host manually or set AUTOV_CORE_HOST",
                    sibling.display()
                )
                .into());
            }
            sibling
        }
    };
    let child = Command::new(&host)
        .arg("--workspace")
        .arg(workspace)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("could not start Core Host at {}: {error}", host.display()))?;
    drop(child);
    Ok(())
}

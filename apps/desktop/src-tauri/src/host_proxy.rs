//! Tauri command surface for the workbench.
//!
//! The desktop process never opens SQLite or the Blob store. Every business
//! request is forwarded to the single-writer Core Host through the existing
//! typed HostClient. The workspace path comes only from process startup
//! (`AUTOV_WORKSPACE` or the current directory), never from a webview argument.

use autov_app::host_connect::connect_or_start;
use autov_contracts::api::{HostRequest, HostResponse};
use autov_contracts::ids::WorkspaceId;
use serde::Serialize;
use std::path::PathBuf;

pub struct DesktopState {
    workspace: PathBuf,
    actor_id: String,
    workspace_id: String,
}

impl DesktopState {
    pub fn workspace(&self) -> &PathBuf {
        &self.workspace
    }

    pub fn from_environment() -> Result<Self, String> {
        let workspace = match std::env::var_os("AUTOV_WORKSPACE") {
            Some(path) => PathBuf::from(path),
            None => std::env::current_dir().map_err(|error| {
                format!("could not determine workspace directory for desktop: {error}")
            })?,
        };
        let actor_id = std::env::var("AUTOV_ACTOR").unwrap_or_else(|_| "local-user".to_owned());
        if actor_id.trim().is_empty() {
            return Err("AUTOV_ACTOR must not be empty".to_owned());
        }
        let workspace_id = WorkspaceId::default_workspace()
            .map_err(|error| format!("could not resolve default workspace id: {error}"))?;
        Ok(Self {
            workspace,
            actor_id,
            workspace_id: workspace_id.as_str().to_owned(),
        })
    }
}

#[derive(Debug, Serialize)]
pub struct WorkbenchContext {
    pub workspace_id: String,
    pub actor_id: String,
}

#[tauri::command]
pub fn workbench_context(state: tauri::State<'_, DesktopState>) -> WorkbenchContext {
    WorkbenchContext {
        workspace_id: state.workspace_id.clone(),
        actor_id: state.actor_id.clone(),
    }
}

/// The only generic Host bridge exposed to the webview. Request scope and
/// permissions are validated by the Core Host application service; the
/// webview never receives filesystem, SQLite, shell or process APIs.
#[tauri::command]
pub fn host_request(
    state: tauri::State<'_, DesktopState>,
    request: HostRequest,
) -> Result<HostResponse, String> {
    let mut client = connect_or_start(&state.workspace)
        .map_err(|error| format!("could not connect to Core Host: {error}"))?;
    client
        .request(&request)
        .map_err(|error| format!("Core Host transport failed: {error}"))
}

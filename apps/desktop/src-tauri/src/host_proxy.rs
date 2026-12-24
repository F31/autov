//! Tauri command surface for the workbench.
//!
//! The desktop process never opens SQLite or the Blob store. Every business
//! request is forwarded to the single-writer Core Host through the existing
//! typed HostClient. The workspace path comes only from process startup
//! (`AUTOV_WORKSPACE` or the current directory), never from a webview argument.

use autov_app::files::font_resource;
use autov_app::host_connect::connect_or_start;
use autov_contracts::api::{HostRequest, HostResponse};
use autov_contracts::capability::FontResource;
use autov_contracts::ids::WorkspaceId;
use serde::Serialize;
use std::path::PathBuf;

pub struct DesktopState {
    workspace: PathBuf,
    actor_id: String,
    workspace_id: String,
    preview_fonts: Vec<FontResource>,
}

fn preview_font_specs() -> Vec<(String, PathBuf)> {
    let fonts_dir = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts");
    let mut specs: Vec<(String, PathBuf)> = vec![
        ("Microsoft YaHei".to_owned(), fonts_dir.join("msyh.ttc")),
        ("Noto Sans SC".to_owned(), fonts_dir.join("NotoSansSC-VF.ttf")),
        ("Segoe UI".to_owned(), fonts_dir.join("segoeui.ttf")),
        ("Arial".to_owned(), fonts_dir.join("arial.ttf")),
    ];
    if let Some(path) = std::env::var_os("AUTOV_FONT_PATH") {
        let path = PathBuf::from(path);
        if path.is_file() {
            let family = std::env::var("AUTOV_FONT_FAMILY")
                .ok()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "Noto Sans SC".to_owned());
            specs.retain(|(existing, _)| existing != &family);
            specs.insert(0, (family, path));
        }
    }
    specs
}

fn preview_font_resources() -> Vec<FontResource> {
    let mut fonts = Vec::new();
    for (family, path) in preview_font_specs() {
        if !path.is_file() {
            continue;
        }
        if let Ok(resource) = font_resource(&family, &path.to_string_lossy()) {
            fonts.push(resource);
        }
    }
    fonts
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
        let preview_fonts = preview_font_resources();
        Ok(Self {
            workspace,
            actor_id,
            workspace_id: workspace_id.as_str().to_owned(),
            preview_fonts,
        })
    }
}

#[derive(Debug, Serialize)]
pub struct WorkbenchContext {
    pub workspace_id: String,
    pub actor_id: String,
    pub fonts: Vec<FontResource>,
}

#[tauri::command]
pub fn workbench_context(state: tauri::State<'_, DesktopState>) -> WorkbenchContext {
    WorkbenchContext {
        workspace_id: state.workspace_id.clone(),
        actor_id: state.actor_id.clone(),
        fonts: state.preview_fonts.clone(),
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

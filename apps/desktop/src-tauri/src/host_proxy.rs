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
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MAX_FONT_REGISTRY_ENTRIES: usize = 64;

#[derive(Debug, Deserialize)]
struct FontRegistryEntry {
    family: String,
    path: String,
}

pub struct DesktopState {
    workspace: PathBuf,
    actor_id: String,
    workspace_id: String,
    preview_fonts: Vec<FontResource>,
}

fn merge_registry_specs(specs: &mut Vec<(String, PathBuf)>, entries: Vec<(String, PathBuf)>) {
    for (family, path) in entries
        .into_iter()
        .take(MAX_FONT_REGISTRY_ENTRIES)
        .filter(|(_, path)| path.is_file())
    {
        specs.retain(|(existing, _)| existing != &family);
        specs.insert(0, (family, path));
    }
}

fn read_font_registry(path: &Path) -> Vec<(String, PathBuf)> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(entries) = serde_json::from_str::<Vec<FontRegistryEntry>>(&text) else {
        eprintln!(
            "autov-desktop: ignoring invalid preview font registry {}; expected [{{family,path}}]",
            path.display()
        );
        return Vec::new();
    };
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    entries
        .into_iter()
        .filter_map(|entry| {
            let family = entry.family.trim();
            let raw = entry.path.trim();
            if family.is_empty() || raw.is_empty() {
                return None;
            }
            let path = PathBuf::from(raw);
            let path = if path.is_absolute() { path } else { parent.join(path) };
            if !path.is_file() {
                return None;
            }
            Some((family.to_owned(), path))
        })
        .collect()
}

fn preview_font_specs(workspace: &Path) -> Vec<(String, PathBuf)> {
    let fonts_dir = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts");
    let mut specs: Vec<(String, PathBuf)> = vec![
        ("Microsoft YaHei".to_owned(), fonts_dir.join("msyh.ttc")),
        ("Noto Sans SC".to_owned(), fonts_dir.join("NotoSansSC-VF.ttf")),
        ("Segoe UI".to_owned(), fonts_dir.join("segoeui.ttf")),
        ("Segoe UI Emoji".to_owned(), fonts_dir.join("seguiemj.ttf")),
        ("Segoe UI Symbol".to_owned(), fonts_dir.join("seguisym.ttf")),
        ("Arial".to_owned(), fonts_dir.join("arial.ttf")),
    ];
    let registry_path = std::env::var_os("AUTOV_FONT_REGISTRY")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| {
            let local = workspace.join(".autov").join("font-registry.json");
            local.is_file().then_some(local)
        });
    if let Some(path) = registry_path {
        merge_registry_specs(&mut specs, read_font_registry(&path));
    }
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

fn preview_font_resources(workspace: &Path) -> Vec<FontResource> {
    let mut fonts = Vec::new();
    for (family, path) in preview_font_specs(workspace) {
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
        let preview_fonts = preview_font_resources(&workspace);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_registry_reads_relative_paths_and_overrides_family_once() {
        let dir = std::env::temp_dir().join(format!("autov-font-registry-{}", std::process::id()));
        let fonts = dir.join("fonts");
        std::fs::create_dir_all(&fonts).expect("font test dir");
        let custom = fonts.join("custom.ttf");
        std::fs::write(&custom, b"not-a-real-font-but-a-file").expect("font fixture");
        let registry = dir.join("registry.json");
        std::fs::write(
            &registry,
            r#"[{"family":"Custom","path":"fonts/custom.ttf"},{"family":" ","path":"bad.ttf"},{"family":"Missing","path":"missing.ttf"}]"#,
        )
        .expect("registry fixture");

        let entries = read_font_registry(&registry);
        assert_eq!(entries, vec![("Custom".to_owned(), custom.clone())]);
        let mut specs = vec![
            ("Custom".to_owned(), PathBuf::from("old.ttf")),
            ("Builtin".to_owned(), PathBuf::from("builtin.ttf")),
        ];
        merge_registry_specs(&mut specs, entries);
        assert_eq!(specs[0], ("Custom".to_owned(), custom));
        assert_eq!(specs.iter().filter(|(family, _)| family == "Custom").count(), 1);
        assert!(specs.iter().any(|(family, path)| family == "Builtin" && path == Path::new("builtin.ttf")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preview_font_specs_include_emoji_fallback_families() {
        let specs = preview_font_specs(Path::new("."));
        for family in ["Microsoft YaHei", "Segoe UI Emoji", "Segoe UI Symbol"] {
            assert!(
                specs.iter().any(|(name, _)| name == family),
                "missing font family {family}"
            );
        }
    }
}

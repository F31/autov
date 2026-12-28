use crate::transaction::within_transaction;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::UnitOfWork;
use autov_contracts::settings::WorkspaceSettings;
use std::path::{Path, PathBuf};

pub fn get_workspace_settings(uow: &mut dyn UnitOfWork) -> CoreResult<WorkspaceSettings> {
    within_transaction(uow, |repositories| {
        Ok(repositories
            .settings()
            .get_workspace_settings()?
            .unwrap_or_default())
    })
}

pub fn update_workspace_settings(
    uow: &mut dyn UnitOfWork,
    settings: &WorkspaceSettings,
    now_ms: i64,
) -> CoreResult<WorkspaceSettings> {
    settings.validate()?;
    if now_ms <= 0 {
        return Err(CoreError::validation(
            "workspace settings update time must be positive",
        ));
    }
    within_transaction(uow, |repositories| {
        repositories
            .settings()
            .upsert_workspace_settings(settings, now_ms)?;
        Ok(settings.clone())
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsDirectoryKind {
    Cache,
    Model,
    Diagnostics,
}

impl SettingsDirectoryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cache => "cache",
            Self::Model => "model",
            Self::Diagnostics => "diagnostics",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedSettingsDirectory {
    pub kind: SettingsDirectoryKind,
    pub configured: Option<String>,
    pub effective_path: PathBuf,
    pub used_fallback: bool,
}

pub fn resolve_workspace_directories(
    settings: &WorkspaceSettings,
    workspace_root: &Path,
) -> CoreResult<Vec<ResolvedSettingsDirectory>> {
    settings.validate()?;
    let fallback_root = workspace_root.join(".autov");
    Ok(vec![
        resolve_one(
            SettingsDirectoryKind::Cache,
            settings.paths.cache_dir.as_deref(),
            fallback_root.join("cache"),
        )?,
        resolve_one(
            SettingsDirectoryKind::Model,
            settings.paths.model_dir.as_deref(),
            fallback_root.join("models"),
        )?,
        resolve_one(
            SettingsDirectoryKind::Diagnostics,
            settings.paths.diagnostics_dir.as_deref(),
            fallback_root.join("diagnostics"),
        )?,
    ])
}

fn resolve_one(
    kind: SettingsDirectoryKind,
    configured: Option<&str>,
    fallback: PathBuf,
) -> CoreResult<ResolvedSettingsDirectory> {
    let configured_path = configured
        .map(PathBuf::from)
        .filter(|candidate| candidate.is_dir());
    let (effective_path, used_fallback) = match configured_path {
        Some(path) => (path, false),
        None => {
            std::fs::create_dir_all(&fallback).map_err(|error| {
                CoreError::new(
                    ErrorCode::Internal,
                    format!(
                        "could not prepare settings fallback directory {}: {error}",
                        fallback.display()
                    ),
                )
                .with_stage("settings.paths")
            })?;
            (fallback, true)
        }
    };
    Ok(ResolvedSettingsDirectory {
        kind,
        configured: configured.map(str::to_owned),
        effective_path,
        used_fallback,
    })
}

pub fn usable_capability_pack_directories(
    settings: &WorkspaceSettings,
) -> CoreResult<Vec<PathBuf>> {
    settings.validate()?;
    Ok(settings
        .capability_pack_dirs
        .iter()
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .collect())
}

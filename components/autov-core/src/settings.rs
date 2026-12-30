use crate::transaction::within_transaction;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::UnitOfWork;
use autov_contracts::settings::{SaveUserPreferenceRequest, UserPreference, WorkspaceSettings};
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

pub fn list_user_preferences(
    uow: &mut dyn UnitOfWork,
    actor_id: Option<&str>,
) -> CoreResult<Vec<UserPreference>> {
    let settings = get_workspace_settings(uow)?;
    let mut preferences: Vec<UserPreference> = settings
        .preferences
        .into_iter()
        .filter(|preference| actor_id.map_or(true, |actor| preference.actor_id == actor))
        .collect();
    preferences.sort_by(|left, right| {
        left.actor_id
            .cmp(&right.actor_id)
            .then(left.key.cmp(&right.key))
    });
    Ok(preferences)
}

pub fn save_user_preference(
    uow: &mut dyn UnitOfWork,
    request: &SaveUserPreferenceRequest,
    now_ms: i64,
) -> CoreResult<UserPreference> {
    request.validate()?;
    if now_ms <= 0 {
        return Err(CoreError::validation(
            "user preference update time must be positive",
        ));
    }
    let mut settings = get_workspace_settings(uow)?;
    let saved = if let Some(index) = settings
        .preferences
        .iter()
        .position(|preference| preference.preference_id == request.preference_id)
    {
        let existing = &settings.preferences[index];
        if existing.actor_id != request.actor_id || existing.key != request.key {
            return Err(CoreError::validation(
                "an existing user preference id cannot change actor or key",
            ));
        }
        if now_ms < existing.created_at_ms {
            return Err(CoreError::validation(
                "user preference update time must not precede creation",
            ));
        }
        let updated = UserPreference {
            preference_id: request.preference_id.clone(),
            actor_id: request.actor_id.clone(),
            key: request.key.clone(),
            value: request.value.clone(),
            enabled: request.enabled,
            created_at_ms: existing.created_at_ms,
            updated_at_ms: now_ms,
        };
        settings.preferences[index] = updated.clone();
        updated
    } else {
        if settings.preferences.iter().any(|preference| {
            preference.actor_id == request.actor_id && preference.key == request.key
        }) {
            return Err(CoreError::validation(
                "an actor/key preference already exists; update it by preference_id",
            ));
        }
        let created = UserPreference {
            preference_id: request.preference_id.clone(),
            actor_id: request.actor_id.clone(),
            key: request.key.clone(),
            value: request.value.clone(),
            enabled: request.enabled,
            created_at_ms: now_ms,
            updated_at_ms: now_ms,
        };
        settings.preferences.push(created.clone());
        created
    };
    update_workspace_settings(uow, &settings, now_ms)?;
    Ok(saved)
}

pub fn delete_user_preference(
    uow: &mut dyn UnitOfWork,
    preference_id: &str,
    now_ms: i64,
) -> CoreResult<bool> {
    if now_ms <= 0 {
        return Err(CoreError::validation(
            "user preference removal time must be positive",
        ));
    }
    let mut settings = get_workspace_settings(uow)?;
    let before = settings.preferences.len();
    settings
        .preferences
        .retain(|preference| preference.preference_id != preference_id);
    if before == settings.preferences.len() {
        return Ok(false);
    }
    update_workspace_settings(uow, &settings, now_ms)?;
    Ok(true)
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

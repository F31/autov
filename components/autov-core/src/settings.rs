use crate::transaction::within_transaction;
use autov_contracts::error::{CoreError, CoreResult};
use autov_contracts::ports::UnitOfWork;
use autov_contracts::settings::WorkspaceSettings;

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

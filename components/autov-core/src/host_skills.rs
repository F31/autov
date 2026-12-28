use crate::transaction::within_transaction;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::pack_lifecycle::{CapabilityPackLifecycleState, HostSkillInstallRecord};
use autov_contracts::ports::UnitOfWork;

pub fn install_host_skill(
    uow: &mut dyn UnitOfWork,
    skill: HostSkillInstallRecord,
) -> CoreResult<HostSkillInstallRecord> {
    skill.validate()?;
    within_transaction(uow, |repositories| {
        if let Some(existing) = repositories
            .content()
            .get_host_skill(&skill.skill_id, &skill.version)?
        {
            if existing.content_hash != skill.content_hash {
                return Err(CoreError::new(
                    ErrorCode::AlreadyExists,
                    format!(
                        "host skill {}@{} is already installed with different content",
                        skill.skill_id, skill.version
                    ),
                ));
            }
            return Ok(existing);
        }
        repositories.content().insert_host_skill(&skill)?;
        Ok(skill)
    })
}

pub fn get_host_skill(
    uow: &mut dyn UnitOfWork,
    skill_id: &str,
    version: &str,
) -> CoreResult<Option<HostSkillInstallRecord>> {
    within_transaction(uow, |repositories| {
        repositories.content().get_host_skill(skill_id, version)
    })
}

pub fn list_host_skills(uow: &mut dyn UnitOfWork) -> CoreResult<Vec<HostSkillInstallRecord>> {
    within_transaction(uow, |repositories| {
        repositories.content().list_host_skills()
    })
}

pub fn transition_host_skill_lifecycle(
    uow: &mut dyn UnitOfWork,
    skill_id: &str,
    version: &str,
    next: CapabilityPackLifecycleState,
    now_ms: i64,
) -> CoreResult<HostSkillInstallRecord> {
    if now_ms <= 0 {
        return Err(CoreError::validation(
            "host skill lifecycle time must be positive",
        ));
    }
    within_transaction(uow, |repositories| {
        let mut skill = repositories
            .content()
            .get_host_skill(skill_id, version)?
            .ok_or_else(|| {
                CoreError::not_found(format!("host skill {skill_id}@{version} is not installed"))
            })?;
        skill.transition(next, now_ms)?;
        repositories.content().update_host_skill_lifecycle(&skill)?;
        Ok(skill)
    })
}

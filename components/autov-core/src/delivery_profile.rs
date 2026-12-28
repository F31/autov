use crate::transaction::within_transaction;
use autov_contracts::delivery_profile::{
    DeliveryProfile, DeliveryRevision, DeliveryVariantOverride,
};
use autov_contracts::error::{CoreError, CoreResult};
use autov_contracts::ids::{ProjectId, RevisionId};
use autov_contracts::ports::UnitOfWork;

pub fn save_delivery_profile(
    uow: &mut dyn UnitOfWork,
    profile: &DeliveryProfile,
    now_ms: i64,
) -> CoreResult<autov_contracts::content::ContentHash> {
    within_transaction(uow, |repositories| {
        repositories
            .delivery()
            .insert_delivery_profile(profile, now_ms)
    })
}

pub fn get_delivery_profile(
    uow: &mut dyn UnitOfWork,
    profile_id: &str,
    version: &str,
) -> CoreResult<Option<DeliveryProfile>> {
    within_transaction(uow, |repositories| {
        repositories
            .delivery()
            .get_delivery_profile(profile_id, version)
    })
}

#[allow(clippy::too_many_arguments)]
pub fn create_delivery_revision(
    uow: &mut dyn UnitOfWork,
    delivery_revision_id: String,
    project_id: ProjectId,
    revision_id: RevisionId,
    profile_id: &str,
    profile_version: &str,
    variant: &DeliveryVariantOverride,
    now_ms: i64,
) -> CoreResult<DeliveryRevision> {
    within_transaction(uow, |repositories| {
        let profile = repositories
            .delivery()
            .get_delivery_profile(profile_id, profile_version)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "delivery profile {profile_id}@{profile_version} was not found"
                ))
            })?;
        let revision = DeliveryRevision::from_profile(
            delivery_revision_id,
            project_id,
            revision_id,
            &profile,
            variant,
            now_ms,
        )?;
        repositories
            .delivery()
            .insert_delivery_revision(&revision)?;
        Ok(revision)
    })
}

pub fn get_delivery_revision(
    uow: &mut dyn UnitOfWork,
    delivery_revision_id: &str,
) -> CoreResult<Option<DeliveryRevision>> {
    within_transaction(uow, |repositories| {
        repositories
            .delivery()
            .get_delivery_revision(delivery_revision_id)
    })
}

pub fn update_delivery_revision(
    uow: &mut dyn UnitOfWork,
    revision: &DeliveryRevision,
) -> CoreResult<DeliveryRevision> {
    within_transaction(uow, |repositories| {
        repositories.delivery().update_delivery_revision(revision)?;
        Ok(revision.clone())
    })
}

pub fn list_delivery_revisions(
    uow: &mut dyn UnitOfWork,
    project_id: &ProjectId,
    revision_id: &RevisionId,
) -> CoreResult<Vec<DeliveryRevision>> {
    within_transaction(uow, |repositories| {
        repositories
            .delivery()
            .list_delivery_revisions(project_id, revision_id)
    })
}

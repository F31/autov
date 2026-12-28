use crate::transaction::within_transaction;
use autov_contracts::analysis::{AnalysisArtifactKind, AnalysisArtifactRecord};
use autov_contracts::error::CoreResult;
use autov_contracts::ports::UnitOfWork;

pub fn get_analysis_artifact(
    uow: &mut dyn UnitOfWork,
    analysis_version: &str,
    kind: AnalysisArtifactKind,
) -> CoreResult<Option<AnalysisArtifactRecord>> {
    within_transaction(uow, |repositories| {
        repositories
            .analysis()
            .get_analysis_artifact(analysis_version, kind)
    })
}

pub fn list_analysis_artifacts(
    uow: &mut dyn UnitOfWork,
) -> CoreResult<Vec<AnalysisArtifactRecord>> {
    within_transaction(uow, |repositories| {
        repositories.analysis().list_analysis_artifacts()
    })
}

pub fn store_analysis_artifact(
    uow: &mut dyn UnitOfWork,
    record: &AnalysisArtifactRecord,
) -> CoreResult<AnalysisArtifactRecord> {
    record.validate()?;
    within_transaction(uow, |repositories| {
        repositories.analysis().insert_analysis_artifact(record)?;
        Ok(record.clone())
    })
}

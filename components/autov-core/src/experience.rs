use crate::transaction::within_transaction;
use autov_contracts::content::{KnowledgeKind, KnowledgeStatus};
use autov_contracts::delivery::DeliveryStatus;
use autov_contracts::error::{CoreError, CoreResult};
use autov_contracts::experience::{
    ExperienceProviderStat, ExperienceStatistics, ExperienceStatisticsRequest,
};
use autov_contracts::job::JobState;
use autov_contracts::ports::UnitOfWork;
use std::collections::BTreeMap;

pub fn derive_experience_statistics(
    uow: &mut dyn UnitOfWork,
    request: &ExperienceStatisticsRequest,
) -> CoreResult<ExperienceStatistics> {
    within_transaction(uow, |repositories| {
        repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "experience project {} was not found",
                    request.project_id
                ))
            })?;
        let mut job_ids = Vec::new();
        let mut total_jobs = 0_u64;
        let mut succeeded_jobs = 0_u64;
        let mut failed_jobs = 0_u64;
        let mut cancelled_jobs = 0_u64;
        let mut other_jobs = 0_u64;
        let mut execution_records = 0_u64;
        let mut providers: BTreeMap<String, ExperienceProviderStat> = BTreeMap::new();
        for job in repositories.jobs().list_jobs()? {
            let Some(plan) = repositories.plans().get_plan(&job.plan_id)? else {
                continue;
            };
            if plan.contract.scope.project_id() != Some(&request.project_id) {
                continue;
            }
            job_ids.push(job.job_id.clone());
            total_jobs += 1;
            match job.state {
                JobState::Succeeded => succeeded_jobs += 1,
                JobState::Failed => failed_jobs += 1,
                JobState::Cancelled => cancelled_jobs += 1,
                _ => other_jobs += 1,
            }
            for record in repositories
                .execution_records()
                .list_execution_records(&job.job_id)?
            {
                execution_records += 1;
                let entry = providers
                    .entry(record.actual_provider.clone())
                    .or_insert_with(|| ExperienceProviderStat {
                        provider_id: record.actual_provider.clone(),
                        execution_records: 0,
                        cache_hits: 0,
                        cost_unknown_records: 0,
                        cache_undeclared_records: 0,
                    });
                entry.execution_records += 1;
                if record.actual_cache_hit {
                    entry.cache_hits += 1;
                }
                if record.cost_unknown {
                    entry.cost_unknown_records += 1;
                }
                if record.cache_undeclared {
                    entry.cache_undeclared_records += 1;
                }
            }
        }
        let mut acceptance_reports = 0_u64;
        let mut accepted_reports = 0_u64;
        let mut ready_for_review_reports = 0_u64;
        let mut blocked_reports = 0_u64;
        for report in repositories.delivery().list_acceptance_reports()? {
            if report.project_id.as_ref() != Some(&request.project_id) {
                continue;
            }
            acceptance_reports += 1;
            match report.delivery_status {
                DeliveryStatus::Accepted => accepted_reports += 1,
                DeliveryStatus::ReadyForReview => ready_for_review_reports += 1,
                DeliveryStatus::Blocked => blocked_reports += 1,
            }
        }
        let mut reviewed_experience = Vec::new();
        for entry in repositories.content().list_all_knowledge_entries()? {
            if entry.status != KnowledgeStatus::Reviewed {
                continue;
            }
            if !matches!(
                entry.kind,
                KnowledgeKind::ToolPlaybook | KnowledgeKind::Experience
            ) {
                continue;
            }
            if !entry.visible_to(Some(&request.project_id)) {
                continue;
            }
            reviewed_experience.push(entry);
        }
        Ok(ExperienceStatistics {
            project_id: request.project_id.clone(),
            job_ids,
            total_jobs,
            succeeded_jobs,
            failed_jobs,
            cancelled_jobs,
            other_jobs,
            execution_records,
            providers: providers.into_values().collect(),
            acceptance_reports,
            accepted_reports,
            ready_for_review_reports,
            blocked_reports,
            reviewed_experience,
        })
    })
}

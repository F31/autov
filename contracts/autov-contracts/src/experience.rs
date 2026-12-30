//! Read-only experience statistics derived from real job, execution and
//! acceptance evidence.
//!
//! These are display/audit facts only. They never change routing, templates,
//! policy or capability verification, and they never persist a second state.

use crate::content::KnowledgeEntry;
use crate::ids::{JobId, ProjectId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExperienceStatisticsRequest {
    pub project_id: ProjectId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExperienceProviderStat {
    pub provider_id: String,
    pub execution_records: u64,
    pub cache_hits: u64,
    pub cost_unknown_records: u64,
    pub cache_undeclared_records: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExperienceStatistics {
    pub project_id: ProjectId,
    pub job_ids: Vec<JobId>,
    pub total_jobs: u64,
    pub succeeded_jobs: u64,
    pub failed_jobs: u64,
    pub cancelled_jobs: u64,
    pub other_jobs: u64,
    pub execution_records: u64,
    pub providers: Vec<ExperienceProviderStat>,
    pub acceptance_reports: u64,
    pub accepted_reports: u64,
    pub ready_for_review_reports: u64,
    pub blocked_reports: u64,
    pub reviewed_experience: Vec<KnowledgeEntry>,
}

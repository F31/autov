use autov_contracts::canonical::sha256_hex;
use autov_contracts::error::CoreResult;
use autov_contracts::ids::{
    ArtifactId, AssetId, DraftId, ImportSessionId, JobId, LeaseId, NamedVersionId, NodeId, PlanId,
    ProjectId, ProposalId, RevisionId,
};
use std::sync::atomic::{AtomicU64, Ordering};

static PROPOSAL_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static RESTORED_PROJECT_SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub(crate) fn short_hash(parts: &[&str], hex_chars: usize) -> String {
    let joined = parts.join("\u{1f}");
    sha256_hex(joined.as_bytes())
        .chars()
        .take(hex_chars)
        .collect()
}

pub fn revision_id_for(project_id: &ProjectId, revision_number: u64) -> CoreResult<RevisionId> {
    RevisionId::new(format!(
        "rev-{}-{revision_number}",
        short_hash(&[project_id.as_str()], 12)
    ))
}

pub fn copied_project_id_for(
    source_project_id: &ProjectId,
    source_revision_id: &RevisionId,
    actor: &str,
    now_ms: i64,
) -> CoreResult<ProjectId> {
    let timestamp = now_ms.to_string();
    ProjectId::new(format!(
        "project-copy-{}",
        short_hash(
            &[
                source_project_id.as_str(),
                source_revision_id.as_str(),
                actor,
                timestamp.as_str()
            ],
            24
        )
    ))
}

pub fn named_version_id_for(
    project_id: &ProjectId,
    revision_id: &RevisionId,
    label: &str,
    created_by: &str,
    now_ms: i64,
) -> CoreResult<NamedVersionId> {
    let timestamp = now_ms.to_string();
    NamedVersionId::new(format!(
        "version-{}",
        short_hash(
            &[
                project_id.as_str(),
                revision_id.as_str(),
                label,
                created_by,
                timestamp.as_str()
            ],
            24
        )
    ))
}

pub fn draft_id_for(
    workspace_id: &str,
    project_id: &ProjectId,
    actor_id: &str,
    request_key: &str,
    now_ms: i64,
) -> CoreResult<DraftId> {
    let timestamp = now_ms.to_string();
    DraftId::new(format!(
        "draft-{}",
        short_hash(
            &[
                workspace_id,
                project_id.as_str(),
                actor_id,
                request_key,
                timestamp.as_str()
            ],
            24
        )
    ))
}

pub fn proposal_id_for(
    project_id: &ProjectId,
    actor_id: &str,
    base_revision_id: &RevisionId,
    command_digest: &str,
    now_ms: i64,
) -> CoreResult<ProposalId> {
    let timestamp = now_ms.to_string();
    let sequence = PROPOSAL_SEQUENCE
        .fetch_add(1, Ordering::Relaxed)
        .to_string();
    ProposalId::new(format!(
        "proposal-{}",
        short_hash(
            &[
                project_id.as_str(),
                actor_id,
                base_revision_id.as_str(),
                command_digest,
                timestamp.as_str(),
                sequence.as_str(),
            ],
            24
        )
    ))
}

pub fn restored_project_id_for(
    source_project_id: &ProjectId,
    actor_id: &str,
    now_ms: i64,
) -> CoreResult<ProjectId> {
    let timestamp = now_ms.to_string();
    let sequence = RESTORED_PROJECT_SEQUENCE
        .fetch_add(1, Ordering::Relaxed)
        .to_string();
    ProjectId::new(format!(
        "project-restore-{}",
        short_hash(
            &[
                source_project_id.as_str(),
                actor_id,
                timestamp.as_str(),
                sequence.as_str(),
            ],
            24
        )
    ))
}

pub fn plan_id_for_hash(hash: &str) -> CoreResult<PlanId> {
    PlanId::new(format!(
        "plan-{}",
        hash.chars().take(24).collect::<String>()
    ))
}

pub fn job_id_for(
    workspace_id: &str,
    project_id: Option<&str>,
    actor: &str,
    idempotency_key: &str,
) -> CoreResult<JobId> {
    JobId::new(format!(
        "job-{}",
        short_hash(
            &[
                workspace_id,
                project_id.unwrap_or(""),
                actor,
                idempotency_key
            ],
            24
        )
    ))
}

pub fn lease_id_for(
    job_id: &JobId,
    node_id: &NodeId,
    attempt_no: u32,
    lease_epoch: u64,
) -> CoreResult<LeaseId> {
    let attempt = attempt_no.to_string();
    let epoch = lease_epoch.to_string();
    LeaseId::new(format!(
        "lease-{}",
        short_hash(&[job_id.as_str(), node_id.as_str(), &attempt, &epoch], 24)
    ))
}

pub fn artifact_id_for(
    job_id: &JobId,
    node_id: &NodeId,
    attempt_no: u32,
    suffix: &str,
) -> CoreResult<ArtifactId> {
    let attempt = attempt_no.to_string();
    ArtifactId::new(format!(
        "artifact-{}",
        short_hash(&[job_id.as_str(), node_id.as_str(), &attempt, suffix], 24)
    ))
}

pub fn asset_id_for(
    job_id: &JobId,
    node_id: &NodeId,
    attempt_no: u32,
    suffix: &str,
) -> CoreResult<AssetId> {
    let attempt = attempt_no.to_string();
    AssetId::new(format!(
        "asset-{}",
        short_hash(&[job_id.as_str(), node_id.as_str(), &attempt, suffix], 24)
    ))
}

pub fn import_session_id_for(
    job_id: &JobId,
    node_id: &NodeId,
    attempt_no: u32,
) -> CoreResult<ImportSessionId> {
    let attempt = attempt_no.to_string();
    ImportSessionId::new(format!(
        "import-{}",
        short_hash(&[job_id.as_str(), node_id.as_str(), &attempt], 24)
    ))
}

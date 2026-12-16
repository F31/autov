//! Delivery acceptance state. A successful Job is only technical evidence;
//! review and delivery acceptance are separate explicit states.

use crate::content::{ArtifactKind, ArtifactRef, ContentHash};
use crate::error::{CoreError, CoreResult};
use crate::ids::{
    AcceptanceId, ArtifactId, ExportId, JobId, NodeId, PlanId, ProjectId, ReviewId, RevisionId,
};
use crate::project::VideoGoalSpec;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TechnicalStatus {
    Pending,
    Passed,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyStatus {
    NotRequired,
    Satisfied,
    Missing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewStatus {
    Pending,
    Accepted,
    Rejected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryStatus {
    Blocked,
    ReadyForReview,
    Accepted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewDecision {
    Accept,
    Reject,
}

impl ReviewDecision {
    pub const fn status(self) -> ReviewStatus {
        match self {
            Self::Accept => ReviewStatus::Accepted,
            Self::Reject => ReviewStatus::Rejected,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequiredOutput {
    pub node_id: NodeId,
    pub media_type: String,
    pub artifact_kind: ArtifactKind,
    pub satisfied: bool,
    #[serde(default)]
    pub artifacts: Vec<ArtifactRef>,
}

impl RequiredOutput {
    fn validate(&self) -> CoreResult<()> {
        if self.media_type.trim().is_empty() {
            return Err(CoreError::validation(
                "acceptance required output media type must not be empty",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewRecord {
    pub review_id: ReviewId,
    pub acceptance_id: AcceptanceId,
    pub decision: ReviewDecision,
    pub actor: String,
    #[serde(default)]
    pub note: Option<String>,
    pub reviewed_at_ms: i64,
}

impl ReviewRecord {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor.trim().is_empty() {
            return Err(CoreError::validation(
                "acceptance review actor must not be empty",
            ));
        }
        if self
            .note
            .as_deref()
            .is_some_and(|note| note.trim().is_empty())
        {
            return Err(CoreError::validation(
                "acceptance review note must not be empty when present",
            ));
        }
        if self.reviewed_at_ms <= 0 {
            return Err(CoreError::validation(
                "acceptance review timestamp must be positive",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcceptanceReport {
    pub acceptance_id: AcceptanceId,
    pub job_id: JobId,
    pub plan_id: PlanId,
    pub plan_hash: ContentHash,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    #[serde(default)]
    pub revision_id: Option<RevisionId>,
    #[serde(default)]
    pub goal: Option<VideoGoalSpec>,
    #[serde(default)]
    pub required_outputs: Vec<RequiredOutput>,
    pub technical_status: TechnicalStatus,
    pub policy_status: PolicyStatus,
    pub review_status: ReviewStatus,
    pub delivery_status: DeliveryStatus,
    #[serde(default)]
    pub losses: Vec<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub evidence_refs: Vec<ContentHash>,
    #[serde(default)]
    pub review: Option<ReviewRecord>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

impl AcceptanceReport {
    pub fn validate(&self) -> CoreResult<()> {
        if self.created_at_ms <= 0 || self.updated_at_ms <= 0 {
            return Err(CoreError::validation(
                "acceptance report timestamps must be positive",
            ));
        }
        if self.updated_at_ms < self.created_at_ms {
            return Err(CoreError::validation(
                "acceptance report updated_at_ms must not precede created_at_ms",
            ));
        }
        for output in &self.required_outputs {
            output.validate()?;
        }
        match (&self.review_status, &self.review) {
            (ReviewStatus::Pending, None) => {}
            (ReviewStatus::Pending, Some(_)) => {
                return Err(CoreError::validation(
                    "pending acceptance report must not contain a review record",
                ))
            }
            (ReviewStatus::Accepted | ReviewStatus::Rejected, None) => {
                return Err(CoreError::validation(
                    "reviewed acceptance report requires a review record",
                ))
            }
            (status, Some(review)) => {
                review.validate()?;
                if review.acceptance_id != self.acceptance_id {
                    return Err(CoreError::validation(
                        "review record does not belong to this acceptance report",
                    ));
                }
                if review.decision.status() != *status {
                    return Err(CoreError::validation(
                        "review decision and report review status disagree",
                    ));
                }
            }
        }
        let technical_passed = matches!(self.technical_status, TechnicalStatus::Passed);
        let policy_ok = matches!(
            self.policy_status,
            PolicyStatus::NotRequired | PolicyStatus::Satisfied
        );
        let expected_delivery = if !technical_passed || !policy_ok {
            DeliveryStatus::Blocked
        } else {
            match self.review_status {
                ReviewStatus::Pending => DeliveryStatus::ReadyForReview,
                ReviewStatus::Accepted => DeliveryStatus::Accepted,
                ReviewStatus::Rejected => DeliveryStatus::Blocked,
            }
        };
        if self.delivery_status != expected_delivery {
            return Err(CoreError::validation(
                "acceptance report delivery status is inconsistent with its states",
            ));
        }
        Ok(())
    }

    pub fn recompute_delivery_status(&mut self) {
        let technical_passed = matches!(self.technical_status, TechnicalStatus::Passed);
        let policy_ok = matches!(
            self.policy_status,
            PolicyStatus::NotRequired | PolicyStatus::Satisfied
        );
        self.delivery_status = if !technical_passed || !policy_ok {
            DeliveryStatus::Blocked
        } else {
            match self.review_status {
                ReviewStatus::Pending => DeliveryStatus::ReadyForReview,
                ReviewStatus::Accepted => DeliveryStatus::Accepted,
                ReviewStatus::Rejected => DeliveryStatus::Blocked,
            }
        };
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportReceipt {
    pub receipt_id: ExportId,
    pub job_id: JobId,
    pub acceptance_id: AcceptanceId,
    pub artifact_id: ArtifactId,
    pub content_hash: ContentHash,
    pub byte_len: u64,
    /// External destination with the user's home prefix replaced by `~`.
    /// This is the only representation persisted in the receipt.
    pub target_redacted: String,
    pub overwritten: bool,
    pub actor: String,
    pub exported_at_ms: i64,
}

impl ExportReceipt {
    pub fn validate(&self) -> CoreResult<()> {
        if self.target_redacted.trim().is_empty() {
            return Err(CoreError::validation(
                "export receipt target must not be empty",
            ));
        }
        if self.actor.trim().is_empty() {
            return Err(CoreError::validation(
                "export receipt actor must not be empty",
            ));
        }
        if self.exported_at_ms <= 0 {
            return Err(CoreError::validation(
                "export receipt timestamp must be positive",
            ));
        }
        if self.byte_len == 0 {
            return Err(CoreError::validation(
                "export receipt byte length must be positive",
            ));
        }
        Ok(())
    }
}

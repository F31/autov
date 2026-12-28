use crate::content::ContentHash;
use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaimBasis {
    Measured,
    Sourced,
    Illustrative,
}

impl ClaimBasis {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Sourced => "sourced",
            Self::Illustrative => "illustrative",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceEvidenceRef {
    pub evidence_id: String,
    pub basis: ClaimBasis,
    #[serde(default)]
    pub source_hash: Option<ContentHash>,
    #[serde(default)]
    pub note: Option<String>,
}

impl SourceEvidenceRef {
    pub fn validate(&self) -> CoreResult<()> {
        non_empty(&self.evidence_id, 128, "source evidence id")?;
        if matches!(self.basis, ClaimBasis::Measured | ClaimBasis::Sourced)
            && self.source_hash.is_none()
        {
            return Err(CoreError::validation(
                "measured or sourced evidence requires a source hash",
            ));
        }
        if let Some(note) = &self.note {
            non_empty(note, 500, "source evidence note")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimLocation {
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub segment_id: Option<String>,
    #[serde(default)]
    pub timecode_ms: Option<u64>,
}

impl ClaimLocation {
    pub fn validate(&self) -> CoreResult<()> {
        if self.page.is_none() && self.segment_id.is_none() && self.timecode_ms.is_none() {
            return Err(CoreError::validation(
                "claim location requires page, segment id, or timecode",
            ));
        }
        if self.page == Some(0) {
            return Err(CoreError::validation(
                "claim page location must be one-based",
            ));
        }
        if let Some(segment_id) = &self.segment_id {
            non_empty(segment_id, 128, "claim segment id")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaimReviewStatus {
    Pending,
    Accepted,
    NeedsCorrection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimRecord {
    pub claim_id: String,
    pub text: String,
    pub basis: ClaimBasis,
    #[serde(default)]
    pub evidence_refs: Vec<SourceEvidenceRef>,
    pub location: ClaimLocation,
    pub review_status: ClaimReviewStatus,
}

impl ClaimRecord {
    pub fn validate(&self) -> CoreResult<()> {
        non_empty(&self.claim_id, 128, "claim id")?;
        non_empty(&self.text, 2_000, "claim text")?;
        self.location.validate()?;
        for evidence in &self.evidence_refs {
            evidence.validate()?;
        }
        if matches!(self.basis, ClaimBasis::Measured | ClaimBasis::Sourced)
            && !self
                .evidence_refs
                .iter()
                .any(|evidence| evidence.basis == self.basis && evidence.source_hash.is_some())
        {
            return Err(CoreError::validation(
                "measured/sourced claim requires matching evidence with a source hash",
            ));
        }
        Ok(())
    }

    /// Editorial acceptance is deliberately ignored: accepting a claim never
    /// turns illustrative or unsourced material into a verified fact.
    pub fn is_fact_verified(&self) -> bool {
        self.validate().is_ok()
            && matches!(self.basis, ClaimBasis::Measured | ClaimBasis::Sourced)
            && self
                .evidence_refs
                .iter()
                .any(|evidence| evidence.basis == self.basis && evidence.source_hash.is_some())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewBurnInStrategy {
    None,
    PendingClaimsOnly,
    IllustrativeOnly,
    PendingAndIllustrative,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewMarkingPolicy {
    pub strategy: ReviewBurnInStrategy,
}

impl ReviewMarkingPolicy {
    pub fn should_burn_in(&self, claim: &ClaimRecord) -> bool {
        let pending = claim.review_status == ClaimReviewStatus::Pending;
        let illustrative = claim.basis == ClaimBasis::Illustrative;
        match self.strategy {
            ReviewBurnInStrategy::None => false,
            ReviewBurnInStrategy::PendingClaimsOnly => pending,
            ReviewBurnInStrategy::IllustrativeOnly => illustrative,
            ReviewBurnInStrategy::PendingAndIllustrative => pending || illustrative,
        }
    }

    pub fn mark_text(&self, claim: &ClaimRecord) -> Option<String> {
        if !self.should_burn_in(claim) {
            return None;
        }
        Some(format!(
            "[{}] {} · {}",
            claim.basis.as_str(),
            claim.claim_id,
            match claim.review_status {
                ClaimReviewStatus::Pending => "待核查",
                ClaimReviewStatus::Accepted => "已人工接受",
                ClaimReviewStatus::NeedsCorrection => "待修订",
            }
        ))
    }
}

fn non_empty(value: &str, max_len: usize, label: &str) -> CoreResult<()> {
    if value.trim().is_empty() || value.len() > max_len || value.contains('\0') {
        return Err(CoreError::validation(format!(
            "{label} must be bounded and non-empty"
        )));
    }
    Ok(())
}

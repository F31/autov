//! Pure contracts for progressive capability disclosure and compact structured
//! observations. These are views over existing capabilities and reports; they
//! do not define a new observation service, log copy or second state machine.

use crate::capability::{CapabilityHealth, CapabilityId};
use crate::content::ContentHash;
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::{JobId, ProjectId, WorkspaceId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityDisclosureLevel {
    L0,
    L1,
    L2,
}

/// Identity and freshness of one reviewed capability contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityContractRef {
    pub capability_id: CapabilityId,
    pub version: String,
    pub build_hash: ContentHash,
    pub health: CapabilityHealth,
}

impl CapabilityContractRef {
    pub fn validate(&self) -> CoreResult<()> {
        if self.version.trim().is_empty() || self.version.len() > 128 {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "capability contract version must be a non-empty bounded string",
                "invalid_version",
            ));
        }
        Ok(())
    }
}

/// Level-specific data, never a substitute for the full ToolGateway contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "level", rename_all = "snake_case", deny_unknown_fields)]
pub enum CapabilityDisclosureBody {
    L0 {
        purpose: String,
    },
    L1 {
        summary: String,
        input_type: String,
        output_type: String,
        supports_cancel: bool,
    },
    L2 {
        full_schema: serde_json::Value,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityDisclosure {
    pub contract: CapabilityContractRef,
    pub body: CapabilityDisclosureBody,
}

impl CapabilityDisclosure {
    pub fn level(&self) -> CapabilityDisclosureLevel {
        match self.body {
            CapabilityDisclosureBody::L0 { .. } => CapabilityDisclosureLevel::L0,
            CapabilityDisclosureBody::L1 { .. } => CapabilityDisclosureLevel::L1,
            CapabilityDisclosureBody::L2 { .. } => CapabilityDisclosureLevel::L2,
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        self.contract.validate()?;
        match &self.body {
            CapabilityDisclosureBody::L0 { purpose } => {
                validate_text(purpose, "L0 purpose", "invalid_purpose")?;
            }
            CapabilityDisclosureBody::L1 {
                summary,
                input_type,
                output_type,
                ..
            } => {
                validate_text(summary, "L1 summary", "invalid_summary")?;
                validate_text(input_type, "L1 input type", "invalid_input_type")?;
                validate_text(output_type, "L1 output type", "invalid_output_type")?;
            }
            CapabilityDisclosureBody::L2 { full_schema } => {
                if !full_schema.is_object() {
                    return Err(rejected(
                        ErrorCode::ValidationFailed,
                        "L2 capability disclosure must carry an object schema",
                        "invalid_full_schema",
                    ));
                }
            }
        }
        Ok(())
    }
}

/// Requests one disclosure level and optionally pins the contract version/hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityDisclosureRequest {
    pub capability_id: CapabilityId,
    pub level: CapabilityDisclosureLevel,
    #[serde(default)]
    pub expected_version: Option<String>,
    #[serde(default)]
    pub expected_build_hash: Option<ContentHash>,
}

impl CapabilityDisclosureRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self
            .expected_version
            .as_deref()
            .is_some_and(|version| version.trim().is_empty() || version.len() > 128)
        {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "expected capability version must be a non-empty bounded string",
                "invalid_expected_version",
            ));
        }
        Ok(())
    }

    pub fn validate_against(&self, disclosure: &CapabilityDisclosure) -> CoreResult<()> {
        self.validate()?;
        disclosure.validate()?;
        if self.capability_id != disclosure.contract.capability_id
            || self.level != disclosure.level()
        {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "capability disclosure does not satisfy the requested capability and level",
                "disclosure_mismatch",
            ));
        }
        if self
            .expected_version
            .as_deref()
            .is_some_and(|version| version != disclosure.contract.version)
        {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "capability contract version changed; refetch the contract",
                "stale_version",
            ));
        }
        if self
            .expected_build_hash
            .as_ref()
            .is_some_and(|hash| hash != &disclosure.contract.build_hash)
        {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "capability build hash changed; refetch the contract",
                "stale_build_hash",
            ));
        }
        Ok(())
    }
}

/// Actor and workspace scope used to project existing state without copying it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationScope {
    pub actor: String,
    pub workspace_id: WorkspaceId,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
}

impl ObservationScope {
    pub fn validate(&self) -> CoreResult<()> {
        validate_text(&self.actor, "observation actor", "invalid_actor")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservationSubjectKind {
    Job,
    ExecutionRecord,
    IssueRecord,
    ChangeImpactPreview,
    ArtifactManifest,
    ImportReport,
    AcceptanceReport,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationIssue {
    pub code: String,
    pub message: String,
}

impl ObservationIssue {
    pub fn validate(&self) -> CoreResult<()> {
        validate_text(&self.code, "observation issue code", "invalid_issue_code")?;
        validate_text(
            &self.message,
            "observation issue message",
            "invalid_issue_message",
        )
    }
}

/// A compact projection of one existing domain report. Truncation never removes
/// blocking errors, authorization/check gaps or pending review state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompactObservation {
    pub scope: ObservationScope,
    pub subject_kind: ObservationSubjectKind,
    pub subject_id: String,
    pub domain_status: String,
    pub summary: String,
    #[serde(default)]
    pub object_refs: Vec<String>,
    #[serde(default)]
    pub blocking_issues: Vec<ObservationIssue>,
    #[serde(default)]
    pub authorization_gaps: Vec<String>,
    #[serde(default)]
    pub unchecked_gaps: Vec<String>,
    #[serde(default)]
    pub review_state: Option<String>,
    #[serde(default)]
    pub evidence_refs: Vec<String>,
    #[serde(default)]
    pub full_report_ref: Option<String>,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub omitted_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobObservationRequest {
    pub scope: ObservationScope,
    pub job_id: JobId,
    #[serde(default)]
    pub max_evidence_refs: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcceptanceObservationRequest {
    pub scope: ObservationScope,
    pub job_id: JobId,
    #[serde(default)]
    pub max_evidence_refs: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportObservationRequest {
    pub scope: ObservationScope,
    pub job_id: JobId,
    #[serde(default)]
    pub max_evidence_refs: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionObservationRequest {
    pub scope: ObservationScope,
    pub job_id: JobId,
    #[serde(default)]
    pub max_evidence_refs: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewObservationRequest {
    pub scope: ObservationScope,
    pub proposal_id: crate::ids::ProposalId,
    #[serde(default)]
    pub max_evidence_refs: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IssueObservationRequest {
    pub scope: ObservationScope,
    #[serde(default)]
    pub revision_id: Option<crate::ids::RevisionId>,
    #[serde(default)]
    pub scopes: Vec<crate::checks::CheckScope>,
    #[serde(default)]
    pub max_evidence_refs: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactObservationRequest {
    pub scope: ObservationScope,
    pub job_id: JobId,
    #[serde(default)]
    pub max_evidence_refs: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationDetailRequest {
    pub scope: ObservationScope,
    pub subject_kind: ObservationSubjectKind,
    pub subject_id: String,
    #[serde(default)]
    pub revision_id: Option<crate::ids::RevisionId>,
    #[serde(default)]
    pub scopes: Vec<crate::checks::CheckScope>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ObservationDetailBody {
    Job {
        job: crate::job::Job,
    },
    ExecutionRecords {
        records: Vec<crate::job::ExecutionRecord>,
    },
    CheckSnapshot {
        snapshot: crate::checks::CheckSnapshot,
    },
    ChangeImpactPreview {
        proposal: crate::proposal::ProposalRecord,
    },
    ArtifactManifest {
        job: crate::job::Job,
        references: Vec<crate::content::ArtifactRef>,
        artifacts: Vec<crate::content::Artifact>,
    },
    ImportReport {
        report: crate::content::ImportReport,
    },
    AcceptanceReport {
        report: crate::delivery::AcceptanceReport,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationDetail {
    pub scope: ObservationScope,
    pub subject_kind: ObservationSubjectKind,
    pub subject_id: String,
    pub detail: ObservationDetailBody,
}

impl CompactObservation {
    pub fn validate(&self) -> CoreResult<()> {
        self.scope.validate()?;
        validate_text(
            &self.subject_id,
            "observation subject id",
            "invalid_subject",
        )?;
        validate_text(
            &self.domain_status,
            "observation domain status",
            "invalid_status",
        )?;
        validate_text(&self.summary, "observation summary", "invalid_summary")?;
        validate_text_list(
            &self.object_refs,
            "observation object ref",
            "invalid_object_ref",
        )?;
        for issue in &self.blocking_issues {
            issue.validate()?;
        }
        validate_text_list(
            &self.authorization_gaps,
            "observation authorization gap",
            "invalid_authorization_gap",
        )?;
        validate_text_list(
            &self.unchecked_gaps,
            "observation unchecked gap",
            "invalid_unchecked_gap",
        )?;
        if let Some(state) = &self.review_state {
            validate_text(state, "observation review state", "invalid_review_state")?;
        }
        validate_text_list(
            &self.evidence_refs,
            "observation evidence ref",
            "invalid_evidence_ref",
        )?;
        if let Some(report_ref) = &self.full_report_ref {
            validate_text(
                report_ref,
                "observation full report ref",
                "invalid_report_ref",
            )?;
        }
        if self.truncated {
            if self.omitted_count == 0 || self.full_report_ref.is_none() {
                return Err(rejected(
                    ErrorCode::ValidationFailed,
                    "truncated observations need omitted_count and a full report reference",
                    "incomplete_truncation",
                ));
            }
        } else if self.omitted_count != 0 {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "non-truncated observations must not report omitted items",
                "inconsistent_truncation",
            ));
        }
        Ok(())
    }
}

fn validate_text(value: &str, field: &str, reason: &str) -> CoreResult<()> {
    if value.trim().is_empty() || value.len() > 2048 {
        return Err(rejected(
            ErrorCode::ValidationFailed,
            &format!("{field} must be a non-empty bounded string"),
            reason,
        ));
    }
    Ok(())
}

fn validate_text_list(values: &[String], field: &str, reason: &str) -> CoreResult<()> {
    for value in values {
        validate_text(value, field, reason)?;
    }
    Ok(())
}

fn rejected(code: ErrorCode, message: &str, reason: &str) -> CoreError {
    CoreError::new(code, message)
        .with_stage("observation")
        .with_details(serde_json::json!({ "reason": reason }))
}

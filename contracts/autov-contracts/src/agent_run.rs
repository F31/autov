use crate::error::{CoreError, CoreResult};
use crate::ids::{JobId, ProjectId, RevisionId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentRunMode {
    Manual,
    Assisted,
    Automatic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentRunStatus {
    Running,
    Interrupted,
    Stopped,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentRunStopReason {
    MaxSteps,
    MaxElapsedMs,
    MaxCostUnits,
    ConsecutiveFailures,
    Cancelled,
    PermissionDenied,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentRunLimits {
    pub max_steps: u32,
    pub max_elapsed_ms: u64,
    pub max_cost_units: u64,
    pub max_consecutive_failures: u32,
}

impl AgentRunLimits {
    pub fn validate(&self) -> CoreResult<()> {
        if self.max_steps == 0
            || self.max_elapsed_ms == 0
            || self.max_cost_units == 0
            || self.max_consecutive_failures == 0
        {
            return Err(CoreError::validation(
                "agent run limits must all be positive",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentRunUsage {
    pub steps: u32,
    pub elapsed_ms: u64,
    pub cost_units: u64,
    pub consecutive_failures: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentRunRecord {
    pub run_id: String,
    pub project_id: ProjectId,
    pub revision_id: RevisionId,
    pub mode: AgentRunMode,
    pub status: AgentRunStatus,
    pub limits: AgentRunLimits,
    pub usage: AgentRunUsage,
    #[serde(default)]
    pub tool_calls: Vec<AgentRunToolCallAudit>,
    pub authorized_job_ids: Vec<JobId>,
    #[serde(default)]
    pub stop_reason: Option<AgentRunStopReason>,
    #[serde(default)]
    pub pending_items: Vec<AgentRunPendingItem>,
    pub started_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentRunStepRequest {
    pub run_id: String,
    pub succeeded: bool,
    #[serde(default)]
    pub elapsed_delta_ms: u64,
    #[serde(default)]
    pub cost_delta_units: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentRunToolCallAudit {
    pub tool_name: String,
    pub succeeded: bool,
    pub elapsed_ms: u64,
    pub cost_units: u64,
    #[serde(default)]
    pub error_code: Option<String>,
    #[serde(default)]
    pub proposal_id: Option<crate::ids::ProposalId>,
    #[serde(default)]
    pub revision_id: Option<crate::ids::RevisionId>,
}

/// A structured work item the user or operator still has to resolve after the
/// agent run stopped safely. Pending items never authorize anything and never
/// replace the Job/Proposal records they reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AgentRunPendingItem {
    AuthorizationRequired { tool_name: String },
    ProposalAdoption { proposal_id: crate::ids::ProposalId },
}

pub const MAX_AGENT_RUN_PENDING_ITEMS: usize = 256;

impl AgentRunPendingItem {
    fn validate(&self) -> CoreResult<()> {
        match self {
            Self::AuthorizationRequired { tool_name } => {
                if tool_name.trim().is_empty() || tool_name.len() > 128 {
                    return Err(CoreError::validation(
                        "pending authorization item requires a bounded tool name",
                    ));
                }
            }
            Self::ProposalAdoption { proposal_id } => {
                if proposal_id.as_str().trim().is_empty() {
                    return Err(CoreError::validation(
                        "pending proposal item requires a proposal id",
                    ));
                }
            }
        }
        Ok(())
    }
}

impl AgentRunToolCallAudit {
    pub fn validate(&self) -> CoreResult<()> {
        if self.tool_name.trim().is_empty() || self.tool_name.len() > 128 {
            return Err(CoreError::validation(
                "agent run tool audit requires a bounded tool name",
            ));
        }
        if self
            .error_code
            .as_deref()
            .is_some_and(|code| code.trim().is_empty() || code.len() > 128)
        {
            return Err(CoreError::validation(
                "agent run tool audit error code must be a non-empty bounded string",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentToolCallOutcome {
    pub response: Box<crate::api::HostResponse>,
    pub run: AgentRunRecord,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentRunRecovery {
    pub must_reload_current_revision: bool,
    pub must_reload_authorization: bool,
    pub must_reload_job_state: bool,
    pub preserved_job_ids: Vec<JobId>,
    pub cancel_job_ids: Vec<JobId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentRunInterruptOutcome {
    pub run: AgentRunRecord,
    pub recovery: AgentRunRecovery,
}

impl AgentRunRecord {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        run_id: String,
        project_id: ProjectId,
        revision_id: RevisionId,
        mode: AgentRunMode,
        limits: AgentRunLimits,
        authorized_job_ids: Vec<JobId>,
        now_ms: i64,
    ) -> CoreResult<Self> {
        if run_id.trim().is_empty() || run_id.len() > 128 || now_ms <= 0 {
            return Err(CoreError::validation(
                "agent run requires bounded id and positive time",
            ));
        }
        limits.validate()?;
        Ok(Self {
            run_id,
            project_id,
            revision_id,
            mode,
            status: AgentRunStatus::Running,
            limits,
            usage: AgentRunUsage::default(),
            tool_calls: Vec::new(),
            authorized_job_ids,
            stop_reason: None,
            pending_items: Vec::new(),
            started_at_ms: now_ms,
            updated_at_ms: now_ms,
        })
    }

    pub fn record_step(
        &mut self,
        succeeded: bool,
        elapsed_delta_ms: u64,
        cost_delta: u64,
        now_ms: i64,
    ) -> CoreResult<Option<AgentRunStopReason>> {
        self.ensure_running(now_ms)?;
        self.usage.steps = self
            .usage
            .steps
            .checked_add(1)
            .ok_or_else(|| CoreError::validation("agent run step counter overflow"))?;
        self.usage.elapsed_ms = self
            .usage
            .elapsed_ms
            .checked_add(elapsed_delta_ms)
            .ok_or_else(|| CoreError::validation("agent run elapsed time overflow"))?;
        self.usage.cost_units = self
            .usage
            .cost_units
            .checked_add(cost_delta)
            .ok_or_else(|| CoreError::validation("agent run cost counter overflow"))?;
        self.usage.consecutive_failures = if succeeded {
            0
        } else {
            self.usage
                .consecutive_failures
                .checked_add(1)
                .ok_or_else(|| CoreError::validation("agent run failure counter overflow"))?
        };
        self.updated_at_ms = now_ms;
        let reason = if self.usage.steps >= self.limits.max_steps {
            Some(AgentRunStopReason::MaxSteps)
        } else if self.usage.elapsed_ms >= self.limits.max_elapsed_ms {
            Some(AgentRunStopReason::MaxElapsedMs)
        } else if self.usage.cost_units >= self.limits.max_cost_units {
            Some(AgentRunStopReason::MaxCostUnits)
        } else if self.usage.consecutive_failures >= self.limits.max_consecutive_failures {
            Some(AgentRunStopReason::ConsecutiveFailures)
        } else {
            None
        };
        if let Some(reason) = reason {
            self.status = AgentRunStatus::Stopped;
            self.stop_reason = Some(reason);
        }
        Ok(reason)
    }

    /// Stops a running agent run without cancelling any authorized Job and
    /// records the structured work items that remain for the user/operator.
    pub fn stop_for_pending(
        &mut self,
        reason: AgentRunStopReason,
        pending: Vec<AgentRunPendingItem>,
        now_ms: i64,
    ) -> CoreResult<()> {
        self.ensure_running(now_ms)?;
        Self::validate_pending(&pending)?;
        self.status = AgentRunStatus::Stopped;
        self.stop_reason = Some(reason);
        self.pending_items = pending;
        self.updated_at_ms = now_ms;
        Ok(())
    }

    /// Attaches additional pending items to an already stopped run (for
    /// example a proposal created by the step that exhausted the budget).
    pub fn attach_pending_items(
        &mut self,
        pending: Vec<AgentRunPendingItem>,
        now_ms: i64,
    ) -> CoreResult<()> {
        if self.status != AgentRunStatus::Stopped {
            return Err(CoreError::validation(
                "pending agent run items are only valid after a safe stop",
            ));
        }
        if now_ms < self.updated_at_ms || now_ms <= 0 {
            return Err(CoreError::validation(
                "agent run timestamp must not go backwards",
            ));
        }
        Self::validate_pending(&pending)?;
        if self.pending_items.len().saturating_add(pending.len()) > MAX_AGENT_RUN_PENDING_ITEMS {
            return Err(CoreError::validation(
                "agent run pending items exceed the bounded count",
            ));
        }
        for item in pending {
            if !self.pending_items.contains(&item) {
                self.pending_items.push(item);
            }
        }
        self.updated_at_ms = now_ms;
        Ok(())
    }

    fn validate_pending(pending: &[AgentRunPendingItem]) -> CoreResult<()> {
        if pending.len() > MAX_AGENT_RUN_PENDING_ITEMS {
            return Err(CoreError::validation(
                "agent run pending items exceed the bounded count",
            ));
        }
        for item in pending {
            item.validate()?;
        }
        Ok(())
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.run_id.trim().is_empty()
            || self.run_id.len() > 128
            || self.started_at_ms <= 0
            || self.updated_at_ms < self.started_at_ms
        {
            return Err(CoreError::validation(
                "agent run record has invalid id or timestamps",
            ));
        }
        self.limits.validate()?;
        if self.status == AgentRunStatus::Stopped && self.stop_reason.is_none() {
            return Err(CoreError::validation(
                "stopped agent run must record a stop reason",
            ));
        }
        if self.status != AgentRunStatus::Stopped && self.stop_reason.is_some() {
            return Err(CoreError::validation(
                "non-stopped agent run must not retain a stop reason",
            ));
        }
        if !self.pending_items.is_empty() && self.status != AgentRunStatus::Stopped {
            return Err(CoreError::validation(
                "pending agent run items are only valid after a safe stop",
            ));
        }
        if self.pending_items.len() > MAX_AGENT_RUN_PENDING_ITEMS {
            return Err(CoreError::validation(
                "agent run pending items exceed the bounded count",
            ));
        }
        for item in &self.pending_items {
            item.validate()?;
        }
        if self.tool_calls.len() > 4_096 {
            return Err(CoreError::validation(
                "agent run tool call audit exceeds the bounded count",
            ));
        }
        for audit in &self.tool_calls {
            audit.validate()?;
        }
        Ok(())
    }

    pub fn cancel(&mut self, now_ms: i64) -> CoreResult<()> {
        if self.status != AgentRunStatus::Running {
            return Err(CoreError::validation(
                "only a running agent run can be cancelled",
            ));
        }
        if now_ms < self.updated_at_ms || now_ms <= 0 {
            return Err(CoreError::validation(
                "agent run timestamp must not go backwards",
            ));
        }
        self.status = AgentRunStatus::Stopped;
        self.stop_reason = Some(AgentRunStopReason::Cancelled);
        self.updated_at_ms = now_ms;
        Ok(())
    }

    /// Marks a still-running agent run as completed after the runtime produced
    /// a final assistant answer. Usage/audit fields are preserved; completion
    /// never grants permissions or rewrites referenced proposal/job records.
    pub fn complete(&mut self, now_ms: i64) -> CoreResult<()> {
        if self.status != AgentRunStatus::Running {
            return Err(CoreError::validation(
                "only a running agent run can complete",
            ));
        }
        if now_ms < self.updated_at_ms || now_ms <= 0 {
            return Err(CoreError::validation(
                "agent run timestamp must not go backwards",
            ));
        }
        self.status = AgentRunStatus::Completed;
        self.updated_at_ms = now_ms;
        Ok(())
    }

    pub fn interrupt(&mut self, now_ms: i64) -> CoreResult<AgentRunRecovery> {
        if self.status != AgentRunStatus::Running {
            return Err(CoreError::validation(
                "only a running agent run can be interrupted",
            ));
        }
        if now_ms < self.updated_at_ms || now_ms <= 0 {
            return Err(CoreError::validation(
                "agent run timestamp must not go backwards",
            ));
        }
        self.status = AgentRunStatus::Interrupted;
        self.updated_at_ms = now_ms;
        Ok(AgentRunRecovery {
            must_reload_current_revision: true,
            must_reload_authorization: true,
            must_reload_job_state: true,
            preserved_job_ids: self.authorized_job_ids.clone(),
            cancel_job_ids: Vec::new(),
        })
    }

    pub fn resume_after_reload(&mut self, now_ms: i64) -> CoreResult<()> {
        if self.status != AgentRunStatus::Interrupted {
            return Err(CoreError::validation(
                "only an interrupted agent run can resume after reload",
            ));
        }
        if now_ms < self.updated_at_ms {
            return Err(CoreError::validation(
                "agent run timestamp must not go backwards",
            ));
        }
        self.status = AgentRunStatus::Running;
        self.updated_at_ms = now_ms;
        Ok(())
    }

    fn ensure_running(&mut self, now_ms: i64) -> CoreResult<()> {
        if self.status != AgentRunStatus::Running {
            return Err(CoreError::validation("agent run is not running"));
        }
        if now_ms < self.updated_at_ms || now_ms <= 0 {
            return Err(CoreError::validation(
                "agent run timestamp must not go backwards",
            ));
        }
        Ok(())
    }
}

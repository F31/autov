use crate::capability::CapabilityId;
use crate::content::ContentHash;
use crate::error::{CoreError, CoreResult};
use crate::ids::{ProjectId, RevisionId};
use serde::{Deserialize, Serialize};

pub const CONTEXT_BUNDLE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ContextAuthority {
    Goal,
    Revision,
    Policy,
    ExplicitPreference,
    PlaybookSkill,
    ScenarioKit,
    Knowledge,
    CapabilitySummary,
    ToolSchema,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContextSourceRef {
    pub source_kind: ContextAuthority,
    pub source_id: String,
    pub version: String,
    pub reason: String,
    pub content_hash: ContentHash,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    #[serde(default)]
    pub trust_tier: Option<crate::content::KnowledgeTrustTier>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContextCandidate {
    pub item_id: String,
    pub source: ContextSourceRef,
    pub content: String,
    pub token_count: u32,
    pub hard_constraint: bool,
    #[serde(default)]
    pub authorized: bool,
    #[serde(default)]
    pub priority: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BuildContextBundleRequest {
    pub project_id: ProjectId,
    pub revision_id: RevisionId,
    pub token_budget: u32,
    pub candidates: Vec<ContextCandidate>,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub tool_schema_candidates: Vec<CapabilityId>,
    #[serde(default)]
    pub actor_id: Option<String>,
}

impl BuildContextBundleRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self
            .query
            .as_deref()
            .is_some_and(|query| query.len() > 200 || query.contains('\0'))
        {
            return Err(CoreError::validation(
                "context knowledge query must be bounded and free of NUL",
            ));
        }
        if self.tool_schema_candidates.len() > 64 {
            return Err(CoreError::validation(
                "context tool schema candidates exceed 64",
            ));
        }
        if self.actor_id.as_deref().is_some_and(|actor| {
            actor.trim().is_empty() || actor.len() > 128 || actor.contains('\0')
        }) {
            return Err(CoreError::validation(
                "context actor id must be a non-empty bounded string",
            ));
        }
        Ok(())
    }

    pub fn build(&self) -> CoreResult<ContextBundle> {
        self.validate()?;
        if self.candidates.len() > 10_000 {
            return Err(CoreError::validation(
                "context bundle candidate count exceeds 10000",
            ));
        }
        build_context_bundle(
            self.project_id.clone(),
            self.revision_id.clone(),
            self.token_budget,
            self.candidates.clone(),
        )
    }
}

impl ContextCandidate {
    pub fn validate(&self) -> CoreResult<()> {
        if self.item_id.trim().is_empty()
            || self.item_id.len() > 128
            || self.source.source_id.trim().is_empty()
            || self.source.version.trim().is_empty()
            || self.source.reason.trim().is_empty()
            || self.token_count == 0
            || self.content.is_empty()
        {
            return Err(CoreError::validation(
                "context candidate requires id, source/version/reason, content and positive tokens",
            ));
        }
        if self.hard_constraint && !self.authorized {
            return Err(CoreError::validation(
                "unauthorized hard constraint must not enter a context bundle",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContextItem {
    pub item_id: String,
    pub source: ContextSourceRef,
    pub content: String,
    pub token_count: u32,
    pub hard_constraint: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContextBundle {
    pub schema_version: u32,
    pub project_id: ProjectId,
    pub revision_id: RevisionId,
    pub token_budget: u32,
    pub used_tokens: u32,
    pub items: Vec<ContextItem>,
    pub omitted_authorized_items: u32,
    pub excluded_unauthorized_items: u32,
    pub truncated: bool,
    pub hard_constraints_preserved: bool,
}

impl ContextBundle {
    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != CONTEXT_BUNDLE_SCHEMA_VERSION
            || self.token_budget == 0
            || self.used_tokens > self.token_budget
            || !self.hard_constraints_preserved
            || self.truncated != (self.omitted_authorized_items > 0)
        {
            return Err(CoreError::validation(
                "context bundle budget/truncation/hard-constraint invariants are invalid",
            ));
        }
        let actual: u32 = self.items.iter().map(|item| item.token_count).sum();
        if actual != self.used_tokens {
            return Err(CoreError::validation(
                "context bundle used_tokens does not match items",
            ));
        }
        Ok(())
    }
}

pub fn build_context_bundle(
    project_id: ProjectId,
    revision_id: RevisionId,
    token_budget: u32,
    candidates: Vec<ContextCandidate>,
) -> CoreResult<ContextBundle> {
    if token_budget == 0 {
        return Err(CoreError::validation(
            "context token budget must be positive",
        ));
    }
    let mut authorized = Vec::new();
    let mut excluded_unauthorized_items = 0_u32;
    for candidate in candidates {
        candidate.validate()?;
        let in_project = candidate.source.project_id.as_ref() == Some(&project_id);
        if !candidate.authorized || !in_project {
            excluded_unauthorized_items += 1;
            continue;
        }
        authorized.push(candidate);
    }
    let hard_tokens: u32 = authorized
        .iter()
        .filter(|candidate| candidate.hard_constraint)
        .map(|candidate| candidate.token_count)
        .sum();
    if hard_tokens > token_budget {
        return Err(CoreError::validation(
            "hard constraints exceed token budget and must not be truncated",
        ));
    }
    let mut items = Vec::new();
    for candidate in authorized
        .iter()
        .filter(|candidate| candidate.hard_constraint)
    {
        items.push(to_item(candidate));
    }
    let mut used_tokens = hard_tokens;
    let mut omitted_authorized_items = 0_u32;
    let mut optional: Vec<&ContextCandidate> = authorized
        .iter()
        .filter(|candidate| !candidate.hard_constraint)
        .collect();
    optional.sort_by(|left, right| {
        right
            .priority
            .cmp(&left.priority)
            .then_with(|| left.item_id.cmp(&right.item_id))
    });
    for candidate in optional {
        if used_tokens.saturating_add(candidate.token_count) <= token_budget {
            used_tokens += candidate.token_count;
            items.push(to_item(candidate));
        } else {
            omitted_authorized_items += 1;
        }
    }
    let bundle = ContextBundle {
        schema_version: CONTEXT_BUNDLE_SCHEMA_VERSION,
        project_id,
        revision_id,
        token_budget,
        used_tokens,
        items,
        omitted_authorized_items,
        excluded_unauthorized_items,
        truncated: omitted_authorized_items > 0,
        hard_constraints_preserved: true,
    };
    bundle.validate()?;
    Ok(bundle)
}

fn to_item(candidate: &ContextCandidate) -> ContextItem {
    ContextItem {
        item_id: candidate.item_id.clone(),
        source: candidate.source.clone(),
        content: candidate.content.clone(),
        token_count: candidate.token_count,
        hard_constraint: candidate.hard_constraint,
    }
}

use crate::api::{HostRequest, StartJobRequest};
use crate::content::ContentHash;
use crate::error::CoreError;
use crate::error::{CoreResult, ErrorCode};
use crate::ids::{JobId, PlanId, ProjectId, RevisionId, WorkspaceId};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub const MCP_MAX_TOOL_ARGUMENT_BYTES: usize = 1024 * 1024;
pub const MCP_PROTOCOL_VERSION: &str = "2025-06-18";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum McpTaskMode {
    JobIdPolling,
    Tasks,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct McpToolDescriptor {
    pub name: String,
    pub summary: String,
    pub mutates: bool,
    pub returns_job: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct McpResourceReference {
    pub uri: String,
    #[serde(default)]
    pub media_type: Option<String>,
    #[serde(default)]
    pub content_hash: Option<ContentHash>,
    #[serde(default)]
    pub byte_len: Option<u64>,
    #[serde(default)]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum McpToolOutcome {
    Data { data: serde_json::Value },
    Job { handle: McpJobPollingHandle },
    Resource { reference: McpResourceReference },
    Error { error: CoreError },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpToolCall {
    pub name: String,
    pub arguments: serde_json::Value,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct JobIdArguments {
    job_id: JobId,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanIdArguments {
    plan_id: PlanId,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RevisionIdArguments {
    revision_id: RevisionId,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectJobsArguments {
    workspace_id: WorkspaceId,
    project_id: ProjectId,
}

impl McpToolCall {
    fn arguments<T: DeserializeOwned>(&self) -> CoreResult<T> {
        serde_json::from_value(self.arguments.clone()).map_err(|error| {
            CoreError::validation(format!("invalid arguments for {}: {error}", self.name))
        })
    }

    pub fn to_host_request(&self) -> CoreResult<HostRequest> {
        let argument_bytes = serde_json::to_vec(&self.arguments)
            .map_err(|error| CoreError::invalid_input(format!("invalid MCP arguments: {error}")))?
            .len();
        if argument_bytes > MCP_MAX_TOOL_ARGUMENT_BYTES {
            return Err(CoreError::invalid_input(format!(
                "MCP tool arguments exceed {MCP_MAX_TOOL_ARGUMENT_BYTES} bytes"
            ))
            .with_suggestion(
                "pass a bounded reference or paginated resource instead of inline large media",
            ));
        }
        match self.name.as_str() {
            "create_import_plan" => Ok(HostRequest::CreateImportPlan(
                self.arguments::<crate::api::CreateImportPlanRequest>()?,
            )),
            "create_local_import_plan" => Ok(HostRequest::CreateLocalImportPlan(
                self.arguments::<crate::api::CreateLocalImportPlanRequest>()?,
            )),
            "get_plan" => {
                let arguments: PlanIdArguments = self.arguments()?;
                Ok(HostRequest::GetPlan {
                    plan_id: arguments.plan_id,
                })
            }
            "get_revision" => {
                let arguments: RevisionIdArguments = self.arguments()?;
                Ok(HostRequest::RevisionGet {
                    revision_id: arguments.revision_id,
                })
            }
            "get_approval_snapshot" => {
                let arguments: PlanIdArguments = self.arguments()?;
                Ok(HostRequest::GetApprovalSnapshot {
                    plan_id: arguments.plan_id,
                })
            }
            "create_acceptance_report" => Ok(HostRequest::CreateAcceptanceReport(
                self.arguments::<crate::api::CreateAcceptanceReportRequest>()?,
            )),
            "get_acceptance_report" => {
                let arguments: JobIdArguments = self.arguments()?;
                Ok(HostRequest::GetAcceptanceReport {
                    job_id: arguments.job_id,
                })
            }
            "create_project" => Ok(HostRequest::ProjectCreate(Box::new(
                self.arguments::<crate::project::CreateProjectRequest>()?,
            ))),
            "save_draft" => Ok(HostRequest::SaveDraft(
                self.arguments::<crate::draft::SaveDraftRequest>()?,
            )),
            "preview_change" => Ok(HostRequest::PreviewChange(
                self.arguments::<crate::proposal::PreviewChangeRequest>()?,
            )),
            "find_recipe_candidates" => Ok(HostRequest::FindRecipeCandidates(
                self.arguments::<crate::recipe::RecipeCandidateQuery>()?,
            )),
            "select_recipe" => Ok(HostRequest::SelectRecipe(
                self.arguments::<crate::recipe::RecipeSelectionRequest>()?,
            )),
            "plan_recipe" => Ok(HostRequest::PlanRecipe(
                self.arguments::<crate::recipe::RecipePlanRequest>()?,
            )),
            "recipe_preparation_requirements" => Ok(HostRequest::RecipePreparation(
                self.arguments::<crate::recipe::RecipePreparationRequest>()?,
            )),
            "resolve_recipe_slots" => Ok(HostRequest::ResolveRecipeSlots(
                self.arguments::<crate::recipe::RecipeSlotResolutionRequest>()?,
            )),
            "preview_recipe_proposal" => Ok(HostRequest::PreviewRecipeProposal(
                self.arguments::<crate::recipe::RecipeProposalRequest>()?,
            )),
            "adopt_proposal" => Ok(HostRequest::AdoptProposal(
                self.arguments::<crate::proposal::AdoptProposalRequest>()?,
            )),
            "list_projects" => Ok(HostRequest::ListProjects(
                self.arguments::<crate::project_cards::ListProjectsRequest>()?,
            )),
            "resume_project" => Ok(HostRequest::ResumeProject(
                self.arguments::<crate::project_cards::ResumeProjectRequest>()?,
            )),
            "apply_commands" => Ok(HostRequest::ApplyCommands(
                self.arguments::<crate::project::ApplyCommandsRequest>()?,
            )),
            "list_checks" => Ok(HostRequest::ListChecks(
                self.arguments::<crate::checks::ListChecksRequest>()?,
            )),
            "recheck" => Ok(HostRequest::Recheck(
                self.arguments::<crate::checks::RecheckRequest>()?,
            )),
            "build_context_bundle" => Ok(HostRequest::BuildProjectContextBundle(
                self.arguments::<crate::context_builder::BuildContextBundleRequest>()?,
            )),
            "resolve_semantic_target" => Ok(HostRequest::ResolveSemanticTarget(
                self.arguments::<crate::semantic::ResolveSemanticTargetRequest>()?,
            )),
            "resolve_component_semantic_target" => Ok(HostRequest::ResolveComponentSemanticTarget(
                self.arguments::<crate::semantic::ResolveComponentSemanticTargetRequest>()?,
            )),
            "compare_component_semantic_versions" => {
                Ok(HostRequest::CompareComponentSemanticVersions(
                    self.arguments::<crate::semantic::CompareComponentSemanticVersionsRequest>()?,
                ))
            }
            "get_job_observation" => Ok(HostRequest::GetJobObservation(
                self.arguments::<crate::observation::JobObservationRequest>()?,
            )),
            "get_acceptance_observation" => Ok(HostRequest::GetAcceptanceObservation(
                self.arguments::<crate::observation::AcceptanceObservationRequest>()?,
            )),
            "get_import_observation" => Ok(HostRequest::GetImportObservation(
                self.arguments::<crate::observation::ImportObservationRequest>()?,
            )),
            "get_execution_observation" => Ok(HostRequest::GetExecutionObservation(
                self.arguments::<crate::observation::ExecutionObservationRequest>()?,
            )),
            "get_preview_observation" => Ok(HostRequest::GetPreviewObservation(
                self.arguments::<crate::observation::PreviewObservationRequest>()?,
            )),
            "get_issue_observation" => Ok(HostRequest::GetIssueObservation(
                self.arguments::<crate::observation::IssueObservationRequest>()?,
            )),
            "get_artifact_observation" => Ok(HostRequest::GetArtifactObservation(
                self.arguments::<crate::observation::ArtifactObservationRequest>()?,
            )),
            "get_observation_detail" => Ok(HostRequest::GetObservationDetail(
                self.arguments::<crate::observation::ObservationDetailRequest>()?,
            )),
            "list_user_preferences" => Ok(HostRequest::ListUserPreferences(
                self.arguments::<crate::settings::ListUserPreferencesRequest>()?,
            )),
            "save_user_preference" => Ok(HostRequest::SaveUserPreference(
                self.arguments::<crate::settings::SaveUserPreferenceRequest>()?,
            )),
            "delete_user_preference" => Ok(HostRequest::DeleteUserPreference(
                self.arguments::<crate::settings::DeleteUserPreferenceRequest>()?,
            )),
            "get_experience_statistics" => Ok(HostRequest::GetExperienceStatistics(
                self.arguments::<crate::experience::ExperienceStatisticsRequest>()?,
            )),
            "create_probe_plan" => Ok(HostRequest::CreateProbePlan(
                self.arguments::<crate::api::CreateProbePlanRequest>()?,
            )),
            "create_production_plan" => Ok(HostRequest::CreateProductionPlan(
                self.arguments::<crate::api::CreateProductionPlanRequest>()?,
            )),
            "create_media_op_plan" => Ok(HostRequest::CreateMediaOpPlan(
                self.arguments::<crate::api::CreateMediaOpPlanRequest>()?,
            )),
            "get_artifact_reference" => Ok(HostRequest::GetArtifact(
                self.arguments::<crate::api::ArtifactViewRequest>()?,
            )),
            "get_capability_disclosure" => Ok(HostRequest::GetCapabilityDisclosure(
                self.arguments::<crate::observation::CapabilityDisclosureRequest>()?,
            )),
            "start_production" => {
                let request: StartJobRequest = self.arguments()?;
                Ok(HostRequest::StartProduction(request))
            }
            "start_job" => {
                let request: StartJobRequest = self.arguments()?;
                Ok(HostRequest::StartJob(request))
            }
            "get_job" => {
                let arguments: JobIdArguments = self.arguments()?;
                Ok(HostRequest::GetJob {
                    job_id: arguments.job_id,
                })
            }
            "list_project_jobs" => {
                let arguments: ProjectJobsArguments = self.arguments()?;
                Ok(HostRequest::ListProjectJobs {
                    workspace_id: arguments.workspace_id,
                    project_id: arguments.project_id,
                })
            }
            "get_job_result" => {
                let arguments: JobIdArguments = self.arguments()?;
                Ok(HostRequest::GetJobResult {
                    job_id: arguments.job_id,
                })
            }
            "cancel_job" => {
                let arguments: JobIdArguments = self.arguments()?;
                Ok(HostRequest::CancelJob {
                    job_id: arguments.job_id,
                })
            }
            "inspect" | "execute" => Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                "inspect/execute escape tools are not part of the stable MCP catalog",
            )),
            other => Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                format!("MCP tool {other:?} is not mapped by this Host adapter yet"),
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct McpJobPollingHandle {
    pub job_id: JobId,
    pub task_mode: McpTaskMode,
    pub poll_after_ms: u64,
    pub query_tool: String,
    pub result_tool: String,
}

impl McpJobPollingHandle {
    pub fn polling(job_id: JobId) -> Self {
        Self {
            job_id,
            task_mode: McpTaskMode::JobIdPolling,
            poll_after_ms: 1_000,
            query_tool: "get_job".to_owned(),
            result_tool: "get_job_result".to_owned(),
        }
    }
}

pub fn mcp_high_level_tool_catalog() -> Vec<McpToolDescriptor> {
    vec![
        tool(
            "list_projects",
            "List projects in the active workspace",
            false,
            false,
        ),
        tool(
            "resume_project",
            "Resume a project and inspect its current revision",
            false,
            false,
        ),
        tool(
            "create_project",
            "Create a project from a goal",
            true,
            false,
        ),
        tool(
            "save_draft",
            "Save an actor-scoped draft with expected sequence",
            true,
            false,
        ),
        tool(
            "preview_change",
            "Preview a command change as a proposal",
            true,
            false,
        ),
        tool(
            "adopt_proposal",
            "Adopt a reviewed proposal as a new revision",
            true,
            false,
        ),
        tool(
            "apply_commands",
            "Apply reviewed commands as a new revision",
            true,
            false,
        ),
        tool("list_checks", "List current project checks", false, false),
        tool("recheck", "Re-run current project checks", true, false),
        tool(
            "build_context_bundle",
            "Build a permission-scoped token-budgeted context bundle",
            false,
            false,
        ),
        tool(
            "resolve_semantic_target",
            "Resolve one finite declared semantic target in a fixed revision",
            false,
            false,
        ),
        tool(
            "resolve_component_semantic_target",
            "Resolve a component semantic target from trusted ComponentPack declarations pinned by a fixed revision",
            false,
            false,
        ),
        tool(
            "compare_component_semantic_versions",
            "Compare reviewed semantic mappings between two versions of a component pack",
            false,
            false,
        ),
        tool(
            "get_job_observation",
            "Read a compact job observation without hiding blocking or unchecked state",
            false,
            false,
        ),
        tool(
            "get_acceptance_observation",
            "Read a compact acceptance observation preserving review and blocking state",
            false,
            false,
        ),
        tool(
            "get_import_observation",
            "Read a compact import observation with evidence and rights gaps",
            false,
            false,
        ),
        tool(
            "get_execution_observation",
            "Read compact execution records with provider and cost gaps",
            false,
            false,
        ),
        tool(
            "get_preview_observation",
            "Read a compact proposal change impact preview without treating it as evidence",
            false,
            false,
        ),
        tool(
            "get_issue_observation",
            "Read compact issue records preserving blocking errors and coverage gaps",
            false,
            false,
        ),
        tool(
            "get_artifact_observation",
            "Read a compact artifact manifest preserving missing-artifact gaps",
            false,
            false,
        ),
        tool(
            "get_observation_detail",
            "Revalidate scope and read the raw domain report behind a compact observation",
            false,
            false,
        ),
        tool(
            "create_probe_plan",
            "Create a probe plan for a local media source",
            true,
            false,
        ),
        tool(
            "create_production_plan",
            "Create a production plan",
            true,
            false,
        ),
        tool(
            "create_media_op_plan",
            "Create a media operation plan",
            true,
            false,
        ),
        tool(
            "create_import_plan",
            "Create a source import plan",
            true,
            false,
        ),
        tool(
            "create_local_import_plan",
            "Create a local source import plan",
            true,
            false,
        ),
        tool("get_plan", "Read a plan by id", false, false),
        tool("get_revision", "Read a revision by id", false, false),
        tool(
            "get_approval_snapshot",
            "Read an approval snapshot for a plan",
            false,
            false,
        ),
        tool(
            "start_production",
            "Start an approved production job",
            true,
            true,
        ),
        tool(
            "start_job",
            "Start an approved operation, preparation, or production job",
            true,
            true,
        ),
        tool("get_job", "Query a job by id", false, false),
        tool("list_project_jobs", "List jobs for a project", false, false),
        tool(
            "cancel_job",
            "Request cancellation of a non-terminal job",
            true,
            false,
        ),
        tool(
            "get_job_result",
            "Read the result reference for a completed job",
            false,
            false,
        ),
        tool(
            "get_artifact_reference",
            "Return a permission-scoped artifact reference instead of inline media",
            false,
            false,
        ),
        tool(
            "create_acceptance_report",
            "Create an acceptance report for a job",
            true,
            false,
        ),
        tool(
            "get_acceptance_report",
            "Read an acceptance report for a job",
            false,
            false,
        ),
        tool(
            "get_capability_disclosure",
            "Query L0/L1/L2 capability disclosure",
            false,
            false,
        ),
        tool(
            "list_user_preferences",
            "List explicit user preferences for an actor",
            false,
            false,
        ),
        tool(
            "save_user_preference",
            "Save or disable an explicit user preference (not an authorization)",
            true,
            false,
        ),
        tool(
            "delete_user_preference",
            "Delete an explicit user preference",
            true,
            false,
        ),
        tool(
            "get_experience_statistics",
            "Read read-only experience statistics derived from real jobs, execution and acceptance evidence",
            false,
            false,
        ),
        tool(
            "find_recipe_candidates",
            "Find reviewed recipe candidates with structured gaps for available inputs and features",
            false,
            false,
        ),
        tool(
            "select_recipe",
            "Select one ready reviewed recipe using fixed ordering and explicit actor preference",
            false,
            false,
        ),
        tool(
            "plan_recipe",
            "Select a ready recipe, resolve slots and preview a fixed-topology proposal only when ready",
            true,
            false,
        ),
        tool(
            "recipe_preparation_requirements",
            "List only missing inputs, features, components and required slots for one reviewed recipe",
            false,
            false,
        ),
        tool(
            "resolve_recipe_slots",
            "Resolve recipe component slots with reviewed defaults and missing-slot gaps",
            false,
            false,
        ),
        tool(
            "preview_recipe_proposal",
            "Preview a fixed-topology recipe proposal through the proposal service",
            true,
            false,
        ),
    ]
}

fn tool(name: &str, summary: &str, mutates: bool, returns_job: bool) -> McpToolDescriptor {
    McpToolDescriptor {
        name: name.to_owned(),
        summary: summary.to_owned(),
        mutates,
        returns_job,
    }
}

pub fn mcp_catalog_has_duplicate_names(tools: &[McpToolDescriptor]) -> bool {
    let mut names = std::collections::BTreeSet::new();
    tools.iter().any(|tool| !names.insert(tool.name.as_str()))
}

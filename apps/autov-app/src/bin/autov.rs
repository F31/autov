use autov_app::agent_runtime::{
    run_agent_loop, AgentRuntimeConfig, DEFAULT_AGENT_CONTEXT_TOKENS, DEFAULT_AGENT_TIMEOUT_MS,
};
use autov_app::files::font_resource;
use autov_app::host_connect::connect_or_start;
use autov_contracts::agent_run::{AgentRunLimits, AgentRunMode, AgentRunRecord};
use autov_contracts::api::{
    CreateProbePlanRequest, CreateProductionPlanRequest, HostRequest, HostResponse,
    PreviewFrameRequest, SearchKnowledgeRequest, StartJobRequest,
};
use autov_contracts::canonical::sha256_hex;
use autov_contracts::capability::{CapabilityId, FontResource};
use autov_contracts::checks::{
    CheckScope, CheckTarget, ListChecksRequest, RecheckRequest, RevalidateCheckIssueRequest,
};
use autov_contracts::content::{AssetRef, ContentHash};
use autov_contracts::content_library::{
    AssetAccessScope, AssetReferencePurpose, AttachAssetRequest, DetachAssetRequest,
    ListProjectAssetsRequest, RevokeAssetAccessRequest, SearchAssetLibraryRequest,
    SetAssetAccessScopeRequest,
};
use autov_contracts::draft::{DraftKind, DraftTarget, SaveDraftRequest};
use autov_contracts::editor::{EditorSelection, EditorView, SaveResumePositionRequest};
use autov_contracts::error::{CoreError, ErrorCode};
use autov_contracts::export_binding::{ConfirmExportRequest, PrepareExportRequest};
use autov_contracts::ids::{
    AssetId, DraftId, JobId, KnowledgeEntryId, NamedVersionId, PackId, PlanId, ProjectId,
    ProposalId, RevisionId, WorkspaceId,
};
use autov_contracts::job::{Job, JobState};
use autov_contracts::observation::{
    CapabilityDisclosureLevel, CapabilityDisclosureRequest, ObservationSubjectKind,
};
use autov_contracts::pack_document::{PackDocumentKind, UpgradePackRequest};
use autov_contracts::project::{
    ApplyCommandsRequest, CompositionCommand, CreateProjectRequest, ForkProjectRequest,
    NameRevisionRequest, PreviewCommandsRequest, ProjectState, RenameProjectRequest,
    RestoreNamedVersionRequest, SetProjectStateRequest, UndoLastCommandRequest, VideoGoalSpec,
};
use autov_contracts::project_backup::{
    ProjectBackup, ProjectBackupRequest, RestoreProjectBackupRequest,
};
use autov_contracts::project_cards::{ListProjectsRequest, ResumeProjectRequest};
use autov_contracts::proposal::{
    AdoptProposalRequest, DismissProposalRequest, PreviewChangeRequest,
};
use autov_contracts::time::Fps;
use autov_kernel::HostClient;
use serde::{de::DeserializeOwned, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const VALUE_FLAGS: &[&str] = &[
    "--workspace",
    "--name",
    "--id",
    "--title",
    "--project",
    "--proposal",
    "--base",
    "--key",
    "--actor",
    "--commands",
    "--revision",
    "--fps",
    "--frame",
    "--font",
    "--codec",
    "--source",
    "--timeout-ms",
    "--plan",
    "--grant-id",
    "--query",
    "--reference",
    "--level",
    "--version",
    "--build-hash",
    "--state",
    "--draft",
    "--output",
    "--file",
    "--kind",
    "--subject",
    "--target",
    "--targets",
    "--payload",
    "--payload-file",
    "--asset-ref",
    "--input-draft",
    "--expected-input-drafts",
    "--expected",
    "--expected-seq",
    "--label",
    "--value",
    "--view",
    "--selection",
    "--playhead",
    "--asset",
    "--job",
    "--max-evidence-refs",
    "--hash",
    "--purpose",
    "--scope",
    "--query",
    "--expected-head",
    "--run",
    "--mode",
    "--max-steps",
    "--max-elapsed-ms",
    "--max-cost-units",
    "--max-consecutive-failures",
    "--authorized-job",
    "--endpoint",
    "--model",
    "--session",
    "--prompt",
    "--allow-tool",
    "--max-tokens",
    "--temperature",
    "--context-tokens",
];
const BOOL_FLAGS: &[&str] = &[
    "--no-wait",
    "--drafts-only",
    "--include-unavailable",
    "--continue-with-drafts",
    "--disabled",
    "--help",
    "-h",
    "--resume",
    "--force-initial-tool",
];
const DEFAULT_WAIT_TIMEOUT_MS: u64 = 300_000;
const POLL_INTERVAL: Duration = Duration::from_millis(200);
const DEFAULT_ACTOR: &str = "cli";

struct Parsed {
    options: BTreeMap<String, Vec<String>>,
    positionals: Vec<String>,
}

impl Parsed {
    fn flag(&self, name: &str) -> bool {
        self.options.contains_key(name)
    }

    fn single(&self, name: &str) -> Result<Option<&str>, Box<dyn std::error::Error>> {
        match self.options.get(name) {
            None => Ok(None),
            Some(values) if values.len() == 1 => Ok(Some(values[0].as_str())),
            Some(_) => Err(format!("{name} may be provided only once").into()),
        }
    }

    fn required(&self, name: &str) -> Result<&str, Box<dyn std::error::Error>> {
        self.single(name)?
            .ok_or_else(|| format!("missing required option {name}").into())
    }

    fn values(&self, name: &str) -> &[String] {
        self.options.get(name).map(Vec::as_slice).unwrap_or(&[])
    }

    fn positional(&self, index: usize) -> Option<&str> {
        self.positionals.get(index).map(String::as_str)
    }
}

fn parse(args: Vec<String>) -> Result<Parsed, Box<dyn std::error::Error>> {
    let mut options: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut positionals = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let argument = &args[index];
        if VALUE_FLAGS.contains(&argument.as_str()) {
            let value = args
                .get(index + 1)
                .ok_or_else(|| format!("{argument} requires a value"))?;
            options
                .entry(argument.clone())
                .or_default()
                .push(value.clone());
            index += 2;
        } else if BOOL_FLAGS.contains(&argument.as_str()) {
            options.entry(argument.clone()).or_default();
            index += 1;
        } else if argument.starts_with('-') {
            return Err(format!("unknown option {argument}").into());
        } else {
            positionals.push(argument.clone());
            index += 1;
        }
    }
    Ok(Parsed {
        options,
        positionals,
    })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("autov: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let parsed = parse(std::env::args().skip(1).collect())?;
    if parsed.flag("--help") || parsed.flag("-h") || parsed.positionals.is_empty() {
        print_help();
        return Ok(ExitCode::SUCCESS);
    }
    let command = parsed.positional(0).unwrap_or_default();
    if command == "help" {
        print_help();
        return Ok(ExitCode::SUCCESS);
    }
    let workspace = match parsed.single("--workspace")? {
        Some(path) => PathBuf::from(path),
        None => match std::env::var_os("AUTOV_WORKSPACE") {
            Some(path) => PathBuf::from(path),
            None => std::env::current_dir()?,
        },
    };
    let mut client = connect_or_start(&workspace)?;
    execute(&mut client, &parsed, command)
}

fn execute(
    client: &mut HostClient,
    parsed: &Parsed,
    command: &str,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match command {
        "info" => {
            let response = client.request(&HostRequest::Info)?;
            print_response(response)
        }
        "project" => execute_project(client, parsed),
        "revision" => execute_revision(client, parsed),
        "draft" => execute_draft(client, parsed),
        "proposal" => execute_proposal(client, parsed),
        "resume" => execute_resume(client, parsed),
        "checks" => execute_checks(client, parsed),
        "export" => execute_export(client, parsed),
        "delivery" => execute_delivery(client, parsed),
        "jobs" => execute_jobs(client, parsed),
        "apply" => execute_apply(client, parsed),
        "pack" => execute_pack(client, parsed),
        "undo" => execute_undo_command(client, parsed),
        "render" => execute_render(client, parsed),
        "preview" => execute_preview(client, parsed),
        "probe" => execute_probe(client, parsed),
        "start" => execute_start(client, parsed),
        "start-preparation" => execute_typed_start(client, parsed, StartMode::Preparation),
        "start-production" => execute_typed_start(client, parsed, StartMode::Production),
        "import" => execute_import(client, parsed),
        "asset" => execute_asset(client, parsed),
        "component-pack" => execute_component_pack(client, parsed),
        "knowledge" => execute_knowledge(client, parsed),
        "preference" => execute_preference(client, parsed),
        "content" => execute_content(client, parsed),
        "policy" => execute_policy(client, parsed),
        "plan" => execute_plan(client, parsed),
        "capabilities" => {
            let response = client.request(&HostRequest::GetCapabilityRegistry)?;
            print_response(response)
        }
        "capability-disclosure" => execute_capability_disclosure(client, parsed),
        "experience-statistics" => execute_experience_statistics(client, parsed),
        "capability-snapshots" => {
            let response = client.request(&HostRequest::ListCapabilitySnapshots)?;
            print_response(response)
        }
        "semantic-resolve" => {
            let request: autov_contracts::semantic::ResolveSemanticTargetRequest =
                parse_json_file(parsed.required("--file")?)?;
            let response = client.request(&HostRequest::ResolveSemanticTarget(request))?;
            print_response(response)
        }
        "semantic-resolve-component" => {
            let request: autov_contracts::semantic::ResolveComponentSemanticTargetRequest =
                parse_json_file(parsed.required("--file")?)?;
            let response = client.request(&HostRequest::ResolveComponentSemanticTarget(request))?;
            print_response(response)
        }
        "observation" => execute_observation(client, parsed),
        "agent-run" => execute_agent_run(client, parsed),
        "acceptance" => execute_acceptance(client, parsed),
        "exports" => execute_exports(client, parsed),
        "job" => execute_job(client, parsed),
        other => Err(format!("unknown command {other:?}").into()),
    }
}

fn execute_capability_disclosure(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let capability_id = parsed
        .positional(1)
        .ok_or("usage: autov capability-disclosure <capability-id> --level l0|l1|l2 [--version <version>] [--build-hash <sha256>]")?
        .parse::<CapabilityId>()?;
    let level = match parsed.required("--level")?.to_ascii_lowercase().as_str() {
        "l0" => CapabilityDisclosureLevel::L0,
        "l1" => CapabilityDisclosureLevel::L1,
        "l2" => CapabilityDisclosureLevel::L2,
        other => return Err(format!("unknown capability disclosure level {other:?}").into()),
    };
    let expected_version = parsed.single("--version")?.map(str::to_owned);
    let expected_build_hash = parsed
        .single("--build-hash")?
        .map(str::to_owned)
        .map(ContentHash::new)
        .transpose()?;
    let response = client.request(&HostRequest::GetCapabilityDisclosure(
        CapabilityDisclosureRequest {
            capability_id,
            level,
            expected_version,
            expected_build_hash,
        },
    ))?;
    print_response(response)
}

fn execute_experience_statistics(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let request = HostRequest::GetExperienceStatistics(
        autov_contracts::experience::ExperienceStatisticsRequest {
            project_id: project_option(parsed)?,
        },
    );
    let response = client.request(&request)?;
    print_response(response)
}

fn execute_agent_run(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match parsed.positional(1) {
        Some("create") => {
            let now_ms = current_time_ms()?;
            let run_id = parsed
                .single("--run")?
                .map(str::to_owned)
                .unwrap_or_else(|| format!("run-{now_ms}"));
            let mut authorized_job_ids = Vec::new();
            for job_id in parsed.values("--authorized-job") {
                authorized_job_ids.push(JobId::new(job_id)?);
            }
            let run = AgentRunRecord::new(
                run_id,
                project_option(parsed)?,
                RevisionId::new(parsed.required("--revision")?)?,
                parse_agent_run_mode(parsed)?,
                AgentRunLimits {
                    max_steps: required_u32(parsed, "--max-steps")?,
                    max_elapsed_ms: required_u64(parsed, "--max-elapsed-ms")?,
                    max_cost_units: required_u64(parsed, "--max-cost-units")?,
                    max_consecutive_failures: required_u32(parsed, "--max-consecutive-failures")?,
                },
                authorized_job_ids,
                now_ms,
            )?;
            let response = client.request(&HostRequest::CreateAgentRun(Box::new(run)))?;
            print_response(response)
        }
        Some("get") => {
            let response = client.request(&HostRequest::GetAgentRun {
                run_id: parsed.required("--run")?.to_owned(),
            })?;
            print_response(response)
        }
        Some("list") => {
            let response = client.request(&HostRequest::ListProjectAgentRuns {
                project_id: project_option(parsed)?,
            })?;
            print_response(response)
        }
        Some("interrupt") => {
            let response = client.request(&HostRequest::InterruptAgentRun {
                run_id: parsed.required("--run")?.to_owned(),
            })?;
            print_response(response)
        }
        Some("resume") => {
            let response = client.request(&HostRequest::ResumeAgentRun {
                run_id: parsed.required("--run")?.to_owned(),
            })?;
            print_response(response)
        }
        Some("cancel") => {
            let response = client.request(&HostRequest::CancelAgentRun {
                run_id: parsed.required("--run")?.to_owned(),
            })?;
            print_response(response)
        }
        Some("run") => {
            let run_id = parsed.required("--run")?.to_owned();
            let endpoint = parsed.required("--endpoint")?.to_owned();
            let model = parsed.required("--model")?.to_owned();
            let workspace = match parsed.single("--workspace")? {
                Some(path) => PathBuf::from(path),
                None => match std::env::var_os("AUTOV_WORKSPACE") {
                    Some(path) => PathBuf::from(path),
                    None => std::env::current_dir()?,
                },
            };
            let session_path = match parsed.single("--session")? {
                Some(path) => PathBuf::from(path),
                None => workspace
                    .join(".autov")
                    .join("agent-runtime")
                    .join(format!("{run_id}.json")),
            };
            let allow_tools = parsed.values("--allow-tool");
            let mut config = AgentRuntimeConfig::new(endpoint, model, session_path);
            if !allow_tools.is_empty() {
                config.allowed_tools = Some(allow_tools.to_vec());
            }
            config.force_initial_tool_call = parsed.flag("--force-initial-tool");
            config.max_response_tokens =
                match parsed.single("--max-tokens")? {
                    Some(value) => Some(value.parse::<u32>().map_err(|_| {
                        format!("--max-tokens must be a positive integer: {value}")
                    })?),
                    None => None,
                };
            config.temperature = match parsed.single("--temperature")? {
                Some(value) => Some(
                    value
                        .parse::<f32>()
                        .map_err(|_| format!("--temperature must be a number: {value}"))?,
                ),
                None => Some(0.0),
            };
            config.context_token_budget = match parsed.single("--context-tokens")? {
                Some(value) => value
                    .parse::<u32>()
                    .map_err(|_| format!("--context-tokens must be a positive integer: {value}"))?,
                None => DEFAULT_AGENT_CONTEXT_TOKENS,
            };
            config.actor_id = parsed.single("--actor")?.map(str::to_owned);
            config.timeout_ms = match parsed.single("--timeout-ms")? {
                Some(value) => value
                    .parse::<u64>()
                    .map_err(|_| format!("--timeout-ms must be a positive integer: {value}"))?,
                None => DEFAULT_AGENT_TIMEOUT_MS,
            };
            config.resume = parsed.flag("--resume");
            let prompt = parsed.single("--prompt")?;
            let host_client = client;
            let mut host = |request: HostRequest| {
                host_client.request(&request).map_err(|error| {
                    CoreError::new(
                        ErrorCode::Internal,
                        format!("host transport error while running agent: {error}"),
                    )
                })
            };
            let outcome = run_agent_loop(&mut host, &run_id, prompt, &config)?;
            println!("{}", serde_json::to_string_pretty(&outcome)?);
            Ok(ExitCode::SUCCESS)
        }
        _ => Err(
            "usage: autov agent-run create|get|list|run|interrupt|resume|cancel <options>".into(),
        ),
    }
}

fn parse_agent_run_mode(parsed: &Parsed) -> Result<AgentRunMode, Box<dyn std::error::Error>> {
    match parsed.required("--mode")?.to_ascii_lowercase().as_str() {
        "manual" => Ok(AgentRunMode::Manual),
        "assisted" => Ok(AgentRunMode::Assisted),
        "automatic" => Ok(AgentRunMode::Automatic),
        other => Err(format!("unknown agent run mode {other:?}").into()),
    }
}

fn required_u32(parsed: &Parsed, name: &str) -> Result<u32, Box<dyn std::error::Error>> {
    parse_optional_u32(parsed, name)?
        .ok_or_else(|| format!("missing required option {name}").into())
}

fn required_u64(parsed: &Parsed, name: &str) -> Result<u64, Box<dyn std::error::Error>> {
    match parsed.single(name)? {
        Some(value) => value
            .parse::<u64>()
            .map_err(|_| format!("{name} must be a non-negative integer: {value}").into()),
        None => Err(format!("missing required option {name}").into()),
    }
}

fn current_time_ms() -> Result<i64, Box<dyn std::error::Error>> {
    let millis = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    i64::try_from(millis).map_err(|_| "current time exceeds i64 milliseconds".into())
}

fn execute_asset(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match parsed.positional(1) {
        Some("list") => {
            let response = client.request(&HostRequest::ListAssets)?;
            print_response(response)
        }
        Some("get") => {
            let id = parsed
                .positional(2)
                .ok_or("asset get requires an asset id")?;
            let response = client.request(&HostRequest::GetAsset {
                asset_id: AssetId::new(id)?,
            })?;
            print_response(response)
        }
        Some("search") => {
            let project_id = project_option(parsed)?;
            let response = client.request(&HostRequest::SearchAssetLibrary(
                SearchAssetLibraryRequest {
                    workspace_id: WorkspaceId::default_workspace()?,
                    project_id,
                    query: parsed.single("--query")?.unwrap_or_default().to_owned(),
                    include_unavailable: parsed.flag("--include-unavailable"),
                },
            ))?;
            print_response(response)
        }
        Some("attach") => {
            let request = AttachAssetRequest {
                workspace_id: WorkspaceId::default_workspace()?,
                project_id: project_option(parsed)?,
                asset_id: AssetId::new(parsed.required("--asset")?)?,
                content_hash: ContentHash::new(parsed.required("--hash")?)?,
                purpose: parse_asset_reference_purpose(parsed.required("--purpose")?)?,
                actor: actor_arg(parsed)?,
                request_key: parsed.required("--key")?.to_owned(),
            };
            let response = client.request(&HostRequest::AttachAsset(request))?;
            print_response(response)
        }
        Some("detach") => {
            let request = DetachAssetRequest {
                workspace_id: WorkspaceId::default_workspace()?,
                project_id: project_option(parsed)?,
                asset_id: AssetId::new(parsed.required("--asset")?)?,
                content_hash: ContentHash::new(parsed.required("--hash")?)?,
                purpose: parse_asset_reference_purpose(parsed.required("--purpose")?)?,
                actor: actor_arg(parsed)?,
            };
            let response = client.request(&HostRequest::DetachAsset(request))?;
            print_response(response)
        }
        Some("project") => {
            let project_id = positional_project(parsed, "asset project")?;
            let response = client.request(&HostRequest::ListProjectAssets(
                ListProjectAssetsRequest {
                    workspace_id: WorkspaceId::default_workspace()?,
                    project_id,
                },
            ))?;
            print_response(response)
        }
        Some("scope") => {
            let scope = match parsed.required("--scope")? {
                "workspace" => AssetAccessScope::Workspace,
                "project" => AssetAccessScope::Project,
                other => return Err(format!("unknown asset access scope {other:?}").into()),
            };
            let owner_project_id = parsed
                .single("--project")?
                .map(ProjectId::new)
                .transpose()?;
            let request = SetAssetAccessScopeRequest {
                workspace_id: WorkspaceId::default_workspace()?,
                asset_id: AssetId::new(parsed.required("--asset")?)?,
                scope,
                owner_project_id,
                actor: actor_arg(parsed)?,
            };
            let response = client.request(&HostRequest::SetAssetAccessScope(request))?;
            print_response(response)
        }
        Some("revoke") => {
            let request = RevokeAssetAccessRequest {
                workspace_id: WorkspaceId::default_workspace()?,
                asset_id: AssetId::new(parsed.required("--asset")?)?,
                actor: actor_arg(parsed)?,
            };
            let response = client.request(&HostRequest::RevokeAssetAccess(request))?;
            print_response(response)
        }
        _ => Err(
            "usage: autov asset <list|get <asset-id>|search --project <id> [--query <text>] [--include-unavailable]|attach --project <id> --asset <id> --hash <content-hash> --purpose <editing|production> --key <key> [--actor <actor>]|detach --project <id> --asset <id> --hash <content-hash> --purpose <editing|production> [--actor <actor>]|project <project-id>|scope --asset <id> --scope <workspace|project> [--project <id>]|revoke --asset <id>>".into(),
        ),
    }
}

fn execute_component_pack(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match parsed.positional(1) {
        Some("list") => {
            let response = client.request(&HostRequest::ListComponentPacks)?;
            print_response(response)
        }
        Some("get") => {
            let pack_id = parsed
                .positional(2)
                .ok_or("component-pack get requires a pack id and version")?;
            let version = parsed
                .positional(3)
                .ok_or("component-pack get requires a pack id and version")?;
            let response = client.request(&HostRequest::GetComponentPack {
                pack_id: PackId::new(pack_id)?,
                version: version.to_owned(),
            })?;
            print_response(response)
        }
        _ => Err("usage: autov component-pack <list|get <pack-id> <version>>".into()),
    }
}

fn execute_knowledge(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let project_id = parsed
        .single("--project")?
        .map(ProjectId::new)
        .transpose()?;
    match parsed.positional(1) {
        Some("search") => {
            let query = parsed.single("--query")?.unwrap_or_default().to_owned();
            let reference = parsed.single("--reference")?.map(str::to_owned);
            let response = client.request(&HostRequest::SearchKnowledge(SearchKnowledgeRequest {
                query,
                reference,
                project_id,
            }))?;
            print_response(response)
        }
        Some("get") => {
            let id = parsed
                .positional(2)
                .ok_or("knowledge get requires a knowledge id")?;
            let response = client.request(&HostRequest::GetKnowledgeEntry {
                knowledge_id: KnowledgeEntryId::new(id)?,
                project_id,
            })?;
            print_response(response)
        }
        Some("rebuild-index") => {
            let response = client.request(&HostRequest::RebuildKnowledgeIndex)?;
            print_response(response)
        }
        _ => Err("usage: autov knowledge <search --query <text> [--reference <ref>]|get <knowledge-id>|rebuild-index> [--project <project-id>]".into()),
    }
}

fn execute_content(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match parsed.positional(1) {
        Some("gc-preview") => {
            let response = client.request(&HostRequest::PreviewContentGc)?;
            print_response(response)
        }
        Some("retention") => {
            let response = client.request(&HostRequest::ListContentRetentionRoots)?;
            print_response(response)
        }
        _ => Err("usage: autov content <gc-preview|retention>".into()),
    }
}

fn execute_policy(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match parsed.positional(1) {
        Some("epoch") => {
            let response = client.request(&HostRequest::GetPolicyEpoch)?;
            print_response(response)
        }
        _ => Err("usage: autov policy epoch".into()),
    }
}

fn execute_plan(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let plan_id = PlanId::new(
        parsed
            .positional(2)
            .ok_or("usage: autov plan estimate|estimates|route|routes|approvals <plan-id>")?,
    )?;
    let request = match parsed.positional(1) {
        Some("estimate") => HostRequest::RefreshPlanEstimate { plan_id },
        Some("estimates") => HostRequest::ListPlanEstimates { plan_id },
        Some("route") => HostRequest::DiagnosePlanRoute { plan_id },
        Some("routes") => HostRequest::ListRouteDecisions { plan_id },
        Some("approvals") => HostRequest::GetApprovalSnapshot { plan_id },
        _ => {
            return Err(
                "usage: autov plan estimate|estimates|route|routes|approvals <plan-id>".into(),
            )
        }
    };
    let response = client.request(&request)?;
    print_response(response)
}

fn execute_acceptance(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let job_id = JobId::new(
        parsed
            .positional(2)
            .ok_or("usage: autov acceptance get|create <job-id>")?,
    )?;
    let request = match parsed.positional(1) {
        Some("get") => HostRequest::GetAcceptanceReport { job_id },
        Some("create") => HostRequest::CreateAcceptanceReport(
            autov_contracts::api::CreateAcceptanceReportRequest { job_id },
        ),
        _ => return Err("usage: autov acceptance get|create <job-id>".into()),
    };
    let response = client.request(&request)?;
    print_response(response)
}

fn execute_exports(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let job_id = JobId::new(
        parsed
            .positional(1)
            .ok_or("usage: autov exports <job-id>")?,
    )?;
    let response = client.request(&HostRequest::ListExportReceipts { job_id })?;
    print_response(response)
}

fn execute_project(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match parsed.positional(1) {
        Some("create") => {
            let name = parsed.required("--name")?;
            let title = parsed.single("--title")?.unwrap_or(name);
            let project_id = match parsed.single("--id")? {
                Some(id) => Some(ProjectId::new(id)?),
                None => None,
            };
            let actor = parsed.single("--actor")?.unwrap_or(DEFAULT_ACTOR);
            let request = CreateProjectRequest {
                workspace_id: WorkspaceId::default_workspace()?,
                project_id,
                name: name.to_owned(),
                goal: VideoGoalSpec::new(title),
                initial_composition: None,
                actor: actor.to_owned(),
            };
            let response = client.request(&HostRequest::ProjectCreate(Box::new(request)))?;
            print_response(response)
        }
        Some("list") => {
            let states = parsed
                .values("--state")
                .iter()
                .map(|value| parse_project_state(value))
                .collect::<Result<Vec<_>, _>>()?;
            let response = client.request(&HostRequest::ListProjects(ListProjectsRequest {
                workspace_id: WorkspaceId::default_workspace()?,
                actor_id: actor_arg(parsed)?,
                states,
                drafts_only: parsed.flag("--drafts-only"),
            }))?;
            print_response(response)
        }
        Some("get") => {
            let id = parsed
                .positional(2)
                .ok_or("project get requires a project id")?;
            let response = client.request(&HostRequest::ProjectGet {
                project_id: ProjectId::new(id)?,
            })?;
            print_response(response)
        }
        Some("resume") => {
            let project_id = positional_project(parsed, "project resume")?;
            let response = client.request(&HostRequest::ResumeProject(ResumeProjectRequest {
                workspace_id: WorkspaceId::default_workspace()?,
                project_id,
                actor_id: actor_arg(parsed)?,
            }))?;
            print_response(response)
        }
        Some("rename") => {
            let project_id = positional_project(parsed, "project rename")?;
            let expected_metadata_version: u64 = parsed.required("--expected")?.parse()?;
            let response = client.request(&HostRequest::RenameProject(RenameProjectRequest {
                project_id,
                expected_metadata_version,
                name: parsed.required("--name")?.to_owned(),
                actor: actor_arg(parsed)?,
            }))?;
            print_response(response)
        }
        Some("state") => {
            let project_id = positional_project(parsed, "project state")?;
            let expected_metadata_version: u64 = parsed.required("--expected")?.parse()?;
            let response = client.request(&HostRequest::SetProjectState(
                SetProjectStateRequest {
                    project_id,
                    expected_metadata_version,
                    target_state: parse_project_state(parsed.required("--state")?)?,
                    actor: actor_arg(parsed)?,
                },
            ))?;
            print_response(response)
        }
        Some("name") => {
            let project_id = positional_project(parsed, "project name")?;
            let revision_id = parsed
                .single("--revision")?
                .map(RevisionId::new)
                .transpose()?;
            let response = client.request(&HostRequest::NameRevision(NameRevisionRequest {
                project_id,
                revision_id,
                label: parsed.required("--label")?.to_owned(),
                actor: actor_arg(parsed)?,
            }))?;
            print_response(response)
        }
        Some("versions") => {
            let project_id = positional_project(parsed, "project versions")?;
            let response = client.request(&HostRequest::ListNamedVersions { project_id })?;
            print_response(response)
        }
        Some("origin") => {
            let project_id = positional_project(parsed, "project origin")?;
            let response = client.request(&HostRequest::GetProjectOrigin { project_id })?;
            print_response(response)
        }
        Some("fork") => {
            let source_project_id = positional_project(parsed, "project fork")?;
            let source_revision_id = parsed
                .single("--revision")?
                .map(RevisionId::new)
                .transpose()?;
            let project_id = parsed
                .single("--id")?
                .map(ProjectId::new)
                .transpose()?;
            let response = client.request(&HostRequest::ForkProject(ForkProjectRequest {
                workspace_id: WorkspaceId::default_workspace()?,
                source_project_id,
                source_revision_id,
                project_id,
                name: parsed.single("--name")?.map(str::to_owned),
                actor: actor_arg(parsed)?,
            }))?;
            print_response(response)
        }
        Some("restore-version") => {
            let source_project_id = positional_project(parsed, "project restore-version")?;
            let version_id = NamedVersionId::new(parsed.required("--version")?)?;
            let project_id = parsed
                .single("--id")?
                .map(ProjectId::new)
                .transpose()?;
            let response = client.request(&HostRequest::RestoreNamedVersion(
                RestoreNamedVersionRequest {
                    workspace_id: WorkspaceId::default_workspace()?,
                    source_project_id,
                    version_id,
                    project_id,
                    name: parsed.single("--name")?.map(str::to_owned),
                    actor: actor_arg(parsed)?,
                },
            ))?;
            print_response(response)
        }
        Some("backup") => {
            let project_id = positional_project(parsed, "project backup")?;
            let selected_draft_ids = parsed
                .values("--draft")
                .iter()
                .map(DraftId::new)
                .collect::<Result<Vec<_>, _>>()?;
            let response = client.request(&HostRequest::CreateProjectBackup(
                ProjectBackupRequest {
                    workspace_id: WorkspaceId::default_workspace()?,
                    project_id,
                    selected_draft_ids,
                    actor: actor_arg(parsed)?,
                },
            ))?;
            if let Some(path) = parsed.single("--output")? {
                if let HostResponse::ProjectBackup(backup) = &response {
                    std::fs::write(path, serde_json::to_vec_pretty(&backup)?)?;
                }
            }
            print_response(response)
        }
        Some("restore-backup") => {
            let backup: ProjectBackup = parse_json_file(parsed.required("--file")?)?;
            let project_id = parsed
                .single("--id")?
                .map(ProjectId::new)
                .transpose()?;
            let response = client.request(&HostRequest::RestoreProjectBackup(Box::new(
                RestoreProjectBackupRequest {
                    workspace_id: WorkspaceId::default_workspace()?,
                    backup,
                    project_id,
                    name: parsed.single("--name")?.map(str::to_owned),
                    actor: actor_arg(parsed)?,
                },
            )))?;
            print_response(response)
        }
        _ => Err(
            "usage: autov project <create|list|get|resume|rename|state|name|versions|origin|fork|restore-version|backup|restore-backup>".into(),
        ),
    }
}

fn execute_revision(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match parsed.positional(1) {
        Some("get") => {
            let id = parsed
                .positional(2)
                .ok_or("revision get requires a revision id")?;
            let response = client.request(&HostRequest::RevisionGet {
                revision_id: RevisionId::new(id)?,
            })?;
            print_response(response)
        }
        _ => Err("usage: autov revision get <revision-id>".into()),
    }
}

fn execute_draft(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match parsed.positional(1) {
        Some("save") => {
            let payload: serde_json::Value = parse_draft_payload(parsed)?;
            let asset_refs = parsed
                .values("--asset-ref")
                .iter()
                .map(|value| parse_json_arg::<AssetRef>(value))
                .collect::<Result<Vec<_>, _>>()?;
            let request = SaveDraftRequest {
                workspace_id: WorkspaceId::default_workspace()?,
                project_id: project_option(parsed)?,
                actor_id: actor_arg(parsed)?,
                kind: parse_draft_kind(parsed.required("--kind")?)?,
                target: parse_json_arg(parsed.required("--target")?)?,
                base_revision_id: RevisionId::new(parsed.required("--base")?)?,
                expected_seq: parsed.required("--expected-seq")?.parse()?,
                payload,
                asset_refs,
                request_key: parsed.required("--key")?.to_owned(),
            };
            let response = client.request(&HostRequest::SaveDraft(request))?;
            print_response(response)
        }
        Some("list") => {
            let response = client.request(&HostRequest::ListEditingDrafts {
                workspace_id: WorkspaceId::default_workspace()?,
                project_id: project_option(parsed)?,
                actor_id: actor_arg(parsed)?,
            })?;
            print_response(response)
        }
        _ => Err(
            "usage: autov draft save <--project> --kind <kind> --target <json> --base <rev> --expected-seq <n> --payload <json>|--payload-file <file> --key <key> [--asset-ref <json>...] [--actor <actor>]; autov draft list --project <id> [--actor <actor>]".into(),
        ),
    }
}

fn execute_proposal(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match parsed.positional(1) {
        Some("preview") => {
            let targets: Vec<DraftTarget> = parse_json_arg(parsed.required("--targets")?)?;
            let commands: Vec<CompositionCommand> =
                parse_json_file(parsed.required("--commands")?)?;
            let input_drafts = parsed
                .values("--input-draft")
                .iter()
                .map(DraftId::new)
                .collect::<Result<Vec<_>, _>>()?;
            let request = PreviewChangeRequest {
                workspace_id: WorkspaceId::default_workspace()?,
                project_id: project_option(parsed)?,
                actor_id: actor_arg(parsed)?,
                base_revision_id: RevisionId::new(parsed.required("--base")?)?,
                targets,
                input_drafts,
                commands,
            };
            let response = client.request(&HostRequest::PreviewChange(request))?;
            print_response(response)
        }
        Some("adopt") => {
            let proposal_id = ProposalId::new(
                parsed
                    .positional(2)
                    .ok_or("proposal adopt requires a proposal id")?,
            )?;
            let expected_input_drafts: Vec<autov_contracts::proposal::ProposalInputDraft> =
                match parsed.single("--expected-input-drafts")? {
                    Some(value) => parse_json_arg(value)?,
                    None => Vec::new(),
                };
            let request = AdoptProposalRequest {
                workspace_id: WorkspaceId::default_workspace()?,
                project_id: project_option(parsed)?,
                actor_id: actor_arg(parsed)?,
                proposal_id,
                expected_base_revision_id: RevisionId::new(parsed.required("--base")?)?,
                expected_input_drafts,
                idempotency_key: parsed.required("--key")?.to_owned(),
            };
            let response = client.request(&HostRequest::AdoptProposal(request))?;
            print_response(response)
        }
        Some("dismiss") => {
            let proposal_id = ProposalId::new(
                parsed
                    .positional(2)
                    .ok_or("proposal dismiss requires a proposal id")?,
            )?;
            let request = DismissProposalRequest {
                workspace_id: WorkspaceId::default_workspace()?,
                project_id: project_option(parsed)?,
                actor_id: actor_arg(parsed)?,
                proposal_id,
            };
            let response = client.request(&HostRequest::DismissProposal(request))?;
            print_response(response)
        }
        _ => Err(
            "usage: autov proposal preview --project <id> --targets <json> --commands <file> --base <rev> [--input-draft <id>...] [--actor <actor>]; autov proposal adopt <proposal-id> --project <id> --base <rev> --key <key> [--expected-input-drafts <json>] [--actor <actor>]; autov proposal dismiss <proposal-id> --project <id> [--actor <actor>]".into(),
        ),
    }
}

fn execute_resume(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match parsed.positional(1) {
        Some("get") => {
            let response = client.request(&HostRequest::GetResumePosition {
                workspace_id: WorkspaceId::default_workspace()?,
                project_id: project_option(parsed)?,
                actor_id: actor_arg(parsed)?,
            })?;
            print_response(response)
        }
        Some("save") => {
            let selection: EditorSelection = parse_json_arg(parsed.required("--selection")?)?;
            let playhead: autov_contracts::time::RationalTime =
                parse_json_arg(parsed.required("--playhead")?)?;
            let request = SaveResumePositionRequest {
                workspace_id: WorkspaceId::default_workspace()?,
                project_id: project_option(parsed)?,
                actor_id: actor_arg(parsed)?,
                revision_id: RevisionId::new(parsed.required("--revision")?)?,
                view: parse_editor_view(parsed.required("--view")?)?,
                selection,
                playhead,
            };
            let response = client.request(&HostRequest::SaveResumePosition(request))?;
            print_response(response)
        }
        _ => Err(
            "usage: autov resume get --project <id> [--actor <actor>]; autov resume save --project <id> --revision <rev> --view <brief|storyboard|animation|timeline> --selection <json> --playhead <json> [--actor <actor>]".into(),
        ),
    }
}

fn execute_checks(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let revision_id = parsed
        .single("--revision")?
        .map(RevisionId::new)
        .transpose()?;
    let scopes = parsed
        .values("--scope")
        .iter()
        .map(|value| parse_check_scope(value))
        .collect::<Result<Vec<_>, _>>()?;
    let workspace_id = WorkspaceId::default_workspace()?;
    let request = match parsed.positional(1) {
        Some("detail") => HostRequest::RevalidateCheckIssue(RevalidateCheckIssueRequest {
            workspace_id,
            project_id: project_option(parsed)?,
            actor_id: actor_arg(parsed)?,
            revision_id,
            issue_id: parsed.required("--issue")?.to_owned(),
            target: serde_json::from_str::<CheckTarget>(parsed.required("--target")?)?,
        }),
        Some("list") => HostRequest::ListChecks(ListChecksRequest {
            workspace_id,
            project_id: project_option(parsed)?,
            actor_id: actor_arg(parsed)?,
            revision_id,
            scopes,
        }),
        Some("recheck") => HostRequest::Recheck(RecheckRequest {
            workspace_id,
            project_id: project_option(parsed)?,
            actor_id: actor_arg(parsed)?,
            revision_id,
            scopes,
        }),
        _ => {
            return Err(
                "usage: autov checks <list|recheck|detail> --project <id> [--revision <revision-id>] [--scope <...> ...] [--issue <issue-id> --target <json>] [--actor <actor>]".into(),
            )
        }
    };
    let response = client.request(&request)?;
    print_response(response)
}

fn execute_observation(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let max_evidence_refs = parse_optional_u32(parsed, "--max-evidence-refs")?;
    let scope = autov_contracts::observation::ObservationScope {
        actor: actor_arg(parsed)?,
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: parsed
            .single("--project")?
            .map(ProjectId::new)
            .transpose()?,
    };
    let job_id = |parsed: &Parsed| -> Result<JobId, Box<dyn std::error::Error>> {
        Ok(JobId::new(parsed.required("--job")?)?)
    };
    let request = match parsed.positional(1) {
        Some("job") => HostRequest::GetJobObservation(
            autov_contracts::observation::JobObservationRequest {
                scope,
                job_id: job_id(parsed)?,
                max_evidence_refs,
            },
        ),
        Some("acceptance") => HostRequest::GetAcceptanceObservation(
            autov_contracts::observation::AcceptanceObservationRequest {
                scope,
                job_id: job_id(parsed)?,
                max_evidence_refs,
            },
        ),
        Some("import") => HostRequest::GetImportObservation(
            autov_contracts::observation::ImportObservationRequest {
                scope,
                job_id: job_id(parsed)?,
                max_evidence_refs,
            },
        ),
        Some("execution") => HostRequest::GetExecutionObservation(
            autov_contracts::observation::ExecutionObservationRequest {
                scope,
                job_id: job_id(parsed)?,
                max_evidence_refs,
            },
        ),
        Some("preview") => HostRequest::GetPreviewObservation(
            autov_contracts::observation::PreviewObservationRequest {
                scope,
                proposal_id: autov_contracts::ids::ProposalId::new(
                    parsed.required("--proposal")?,
                )?,
                max_evidence_refs,
            },
        ),
        Some("issues") => {
            let revision_id = parsed
                .single("--revision")?
                .map(RevisionId::new)
                .transpose()?;
            let scopes = parsed
                .values("--scope")
                .iter()
                .map(|value| parse_check_scope(value))
                .collect::<Result<Vec<_>, _>>()?;
            HostRequest::GetIssueObservation(
                autov_contracts::observation::IssueObservationRequest {
                    scope,
                    revision_id,
                    scopes,
                    max_evidence_refs,
                },
            )
        }
        Some("artifacts") => HostRequest::GetArtifactObservation(
            autov_contracts::observation::ArtifactObservationRequest {
                scope,
                job_id: job_id(parsed)?,
                max_evidence_refs,
            },
        ),
        Some("detail") => {
            let revision_id = parsed
                .single("--revision")?
                .map(RevisionId::new)
                .transpose()?;
            let scopes = parsed
                .values("--scope")
                .iter()
                .map(|value| parse_check_scope(value))
                .collect::<Result<Vec<_>, _>>()?;
            HostRequest::GetObservationDetail(
                autov_contracts::observation::ObservationDetailRequest {
                    scope,
                    subject_kind: parse_observation_subject_kind(parsed.required("--kind")?)?,
                    subject_id: parsed.required("--subject")?.to_owned(),
                    revision_id,
                    scopes,
                },
            )
        }
        _ => {
            return Err(
                "usage: autov observation <job|acceptance|import|execution|artifacts> --job <job-id> | observation preview --proposal <proposal-id> | observation issues --project <project-id> [--revision <revision-id>] [--scope <...> ...] [--actor <actor>] [--max-evidence-refs <n>] | observation detail --kind <kind> --subject <subject-id> [--revision <revision-id>] [--scope <...> ...]".into(),
            )
        }
    };
    let response = client.request(&request)?;
    print_response(response)
}

fn execute_export(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let workspace_id = WorkspaceId::default_workspace()?;
    let request = match parsed.positional(1) {
        Some("prepare") => HostRequest::PrepareExport(PrepareExportRequest {
            workspace_id,
            project_id: project_option(parsed)?,
            actor_id: actor_arg(parsed)?,
        }),
        Some("confirm") => HostRequest::ConfirmExport(ConfirmExportRequest {
            workspace_id,
            project_id: project_option(parsed)?,
            actor_id: actor_arg(parsed)?,
            revision_id: RevisionId::new(parsed.required("--revision")?)?,
            expected_head_revision_id: RevisionId::new(parsed.required("--expected-head")?)?,
            continue_with_drafts: parsed.flag("--continue-with-drafts"),
        }),
        _ => {
            return Err(
                "usage: autov export prepare --project <id> [--actor <actor>]; autov export confirm --project <id> --revision <revision-id> --expected-head <revision-id> [--continue-with-drafts] [--actor <actor>]".into(),
            )
        }
    };
    let response = client.request(&request)?;
    print_response(response)
}

fn execute_preference(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let request = match parsed.positional(1) {
        Some("list") => HostRequest::ListUserPreferences(
            autov_contracts::settings::ListUserPreferencesRequest {
                actor_id: parsed.single("--actor")?.map(str::to_owned),
            },
        ),
        Some("save") => HostRequest::SaveUserPreference(
            autov_contracts::settings::SaveUserPreferenceRequest {
                preference_id: parsed.required("--id")?.to_owned(),
                actor_id: actor_arg(parsed)?,
                key: parsed.required("--key")?.to_owned(),
                value: parsed.required("--value")?.to_owned(),
                enabled: !parsed.flag("--disabled"),
            },
        ),
        Some("delete") => HostRequest::DeleteUserPreference(
            autov_contracts::settings::DeleteUserPreferenceRequest {
                preference_id: parsed.required("--id")?.to_owned(),
            },
        ),
        _ => {
            return Err(
                "usage: autov preference list [--actor <actor>] | preference save --id <preference-id> --key <key> --value <value> [--actor <actor>] [--disabled] | preference delete --id <preference-id>".into(),
            )
        }
    };
    let response = client.request(&request)?;
    print_response(response)
}

fn execute_delivery(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match parsed.positional(1) {
        Some("list") => {
            let response = client.request(&HostRequest::ListProjectAcceptanceReports {
                workspace_id: WorkspaceId::default_workspace()?,
                project_id: project_option(parsed)?,
            })?;
            print_response(response)
        }
        _ => Err("usage: autov delivery list --project <project-id>".into()),
    }
}

fn execute_jobs(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match parsed.positional(1) {
        Some("list") => {
            let response = client.request(&HostRequest::ListProjectJobs {
                workspace_id: WorkspaceId::default_workspace()?,
                project_id: project_option(parsed)?,
            })?;
            print_response(response)
        }
        _ => Err("usage: autov jobs list --project <project-id>".into()),
    }
}

fn execute_pack(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match parsed.positional(1) {
        Some("upgrade") => execute_pack_upgrade(client, parsed),
        _ => Err("usage: autov pack upgrade --project <id> --kind <template|brand|scenario-kit> --pack <pack-id> --to <version> [--base <rev>] [--key <key>] [--actor <actor>]".into()),
    }
}

fn execute_pack_upgrade(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let project = ProjectId::new(parsed.required("--project")?)?;
    let kind = match parsed.required("--kind")? {
        "template" => PackDocumentKind::Template,
        "brand" => PackDocumentKind::Brand,
        "scenario-kit" | "scenario_kit" => PackDocumentKind::ScenarioKit,
        "recipe" => PackDocumentKind::Recipe,
        other => return Err(format!("unsupported pack document kind {other:?}").into()),
    };
    let pack_id = PackId::new(parsed.required("--pack")?)?;
    let to_version = parsed.required("--to")?.to_owned();
    let base_revision_id = match parsed.single("--base")? {
        Some(base) => RevisionId::new(base)?,
        None => match client.request(&HostRequest::ProjectGet {
            project_id: project.clone(),
        })? {
            HostResponse::Project(Some(project)) => project.head_revision_id,
            HostResponse::Project(None) => {
                return Err(format!("project {project} not found").into())
            }
            other => return reject_unexpected(other),
        },
    };
    let actor = parsed.single("--actor")?.unwrap_or(DEFAULT_ACTOR);
    let key = match parsed.single("--key")? {
        Some(key) => key.to_owned(),
        None => {
            let input = format!(
                "{}:{}:{}:{}:{}:{}",
                project.as_str(),
                kind.as_str(),
                pack_id.as_str(),
                to_version,
                base_revision_id.as_str(),
                actor
            );
            format!("pack-upgrade-{}", &sha256_hex(input.as_bytes())[..16])
        }
    };
    let response = client.request(&HostRequest::UpgradePack(UpgradePackRequest {
        project_id: project,
        base_revision_id,
        idempotency_key: key,
        kind,
        pack_id,
        to_version,
        actor: actor.to_owned(),
    }))?;
    print_response(response)
}

fn execute_apply(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let project = ProjectId::new(parsed.required("--project")?)?;
    let commands_path = parsed.required("--commands")?;
    let commands_bytes = std::fs::read(commands_path)?;
    let commands: Vec<CompositionCommand> = serde_json::from_slice(&commands_bytes)?;
    let base_revision_id = match parsed.single("--base")? {
        Some(base) => RevisionId::new(base)?,
        None => {
            let response = client.request(&HostRequest::ProjectGet {
                project_id: project.clone(),
            })?;
            match response {
                HostResponse::Project(Some(project)) => project.head_revision_id,
                HostResponse::Project(None) => {
                    return Err(format!("project {project} not found").into())
                }
                other => return reject_unexpected(other),
            }
        }
    };
    let actor = parsed.single("--actor")?.unwrap_or(DEFAULT_ACTOR);
    if parsed.flag("--preview") {
        let response = client.request(&HostRequest::PreviewCommands(PreviewCommandsRequest {
            project_id: project,
            base_revision_id,
            commands,
        }))?;
        return print_response(response);
    }
    let key = match parsed.single("--key")? {
        Some(key) => key.to_owned(),
        None => {
            let mut hasher_input = commands_bytes;
            key_input(
                &mut hasher_input,
                project.as_str(),
                base_revision_id.as_str(),
            );
            format!("apply-{}", &sha256_hex(&hasher_input)[..16])
        }
    };
    let request = ApplyCommandsRequest {
        project_id: project,
        base_revision_id,
        idempotency_key: key,
        commands,
        actor: actor.to_owned(),
    };
    let response = client.request(&HostRequest::ApplyCommands(request))?;
    print_response(response)
}

fn execute_undo_command(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let project = ProjectId::new(parsed.required("--project")?)?;
    let base_revision_id = match parsed.single("--base")? {
        Some(base) => RevisionId::new(base)?,
        None => {
            let response = client.request(&HostRequest::ProjectGet {
                project_id: project.clone(),
            })?;
            match response {
                HostResponse::Project(Some(project)) => project.head_revision_id,
                HostResponse::Project(None) => {
                    return Err(format!("project {project} not found").into())
                }
                other => return reject_unexpected(other),
            }
        }
    };
    let actor = parsed.single("--actor")?.unwrap_or(DEFAULT_ACTOR);
    let key = match parsed.single("--key")? {
        Some(key) => key.to_owned(),
        None => {
            let input = format!(
                "{}:{}:{}",
                project.as_str(),
                base_revision_id.as_str(),
                actor
            );
            format!("undo-{}", &sha256_hex(input.as_bytes())[..16])
        }
    };
    let response = client.request(&HostRequest::UndoLastCommand(UndoLastCommandRequest {
        project_id: project,
        base_revision_id,
        idempotency_key: key,
        actor: actor.to_owned(),
    }))?;
    print_response(response)
}

fn execute_render(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let project = ProjectId::new(parsed.required("--project")?)?;
    let revision_id = match parsed.single("--revision")? {
        Some(revision) => Some(RevisionId::new(revision)?),
        None => None,
    };
    let fps = match parsed.single("--fps")? {
        Some(value) => parse_fps(value)?,
        None => Fps::new(30, 1)?,
    };
    let mut fonts: Vec<FontResource> = Vec::new();
    for value in parsed.values("--font") {
        let (family, path) = value
            .split_once('=')
            .ok_or("--font must use family=path syntax")?;
        fonts.push(font_resource(family, path)?);
    }
    let request = CreateProductionPlanRequest {
        project_id: project,
        revision_id,
        fps,
        fonts,
        video_codec: parsed.single("--codec")?.map(str::to_owned),
    };
    let plan = match client.request(&HostRequest::CreateProductionPlan(request))? {
        HostResponse::Plan(plan) => plan,
        other => return reject_unexpected(other),
    };
    let key = match parsed.single("--key")? {
        Some(key) => key.to_owned(),
        None => format!("cli-render:{}", plan.plan_id),
    };
    start_and_finish(client, plan.plan_id, parsed, key, StartMode::Production)
}

fn execute_preview(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match parsed.positional(1) {
        Some("frame") => execute_preview_frame(client, parsed),
        _ => Err("usage: autov preview frame --project <id> --revision <revision-id> --frame <index> [--fps <fps>] --font <family>=<path> [--font ...] [--actor <actor>] [--key <key>] [--no-wait]".into()),
    }
}

fn execute_preview_frame(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let project = ProjectId::new(parsed.required("--project")?)?;
    let revision = RevisionId::new(parsed.required("--revision")?)?;
    let frame_index: u64 = parsed.required("--frame")?.parse()?;
    let fps = match parsed.single("--fps")? {
        Some(value) => parse_fps(value)?,
        None => Fps::new(30, 1)?,
    };
    let mut fonts: Vec<FontResource> = Vec::new();
    for value in parsed.values("--font") {
        let (family, path) = value
            .split_once('=')
            .ok_or("--font must use family=path syntax")?;
        fonts.push(font_resource(family, path)?);
    }
    let actor = parsed.single("--actor")?.unwrap_or(DEFAULT_ACTOR);
    let key = match parsed.single("--key")? {
        Some(key) => key.to_owned(),
        None => format!("cli-preview:{revision}:{frame_index}"),
    };
    let request = PreviewFrameRequest {
        project_id: project,
        revision_id: revision,
        frame_index,
        fps,
        fonts,
        actor_id: actor.to_owned(),
        request_key: key,
    };
    let started = match client.request(&HostRequest::PreviewFrame(request))? {
        HostResponse::PreviewFrameStarted(started) => started,
        other => return reject_unexpected(other),
    };
    if parsed.flag("--no-wait") {
        return print_response(HostResponse::PreviewFrameStarted(started));
    }
    finish_job(client, &started.job.job_id, parsed)
}

fn execute_probe(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let source = parsed.required("--source")?;
    let request = CreateProbePlanRequest {
        source_path: source.to_owned(),
    };
    let plan = match client.request(&HostRequest::CreateProbePlan(request))? {
        HostResponse::Plan(plan) => plan,
        other => return reject_unexpected(other),
    };
    let key = match parsed.single("--key")? {
        Some(key) => key.to_owned(),
        None => format!("cli-probe:{}", plan.plan_id),
    };
    start_and_finish(client, plan.plan_id, parsed, key, StartMode::Any)
}

fn execute_start(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let plan_id = PlanId::new(parsed.required("--plan")?)?;
    let key = match parsed.single("--key")? {
        Some(key) => key.to_owned(),
        None => format!("cli-start:{plan_id}"),
    };
    start_and_finish(client, plan_id, parsed, key, StartMode::Any)
}

fn execute_typed_start(
    client: &mut HostClient,
    parsed: &Parsed,
    mode: StartMode,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let plan_id = PlanId::new(parsed.required("--plan")?)?;
    let key = match parsed.single("--key")? {
        Some(key) => key.to_owned(),
        None => format!("cli-{}-{plan_id}", mode.label()),
    };
    start_and_finish(client, plan_id, parsed, key, mode)
}

#[derive(Clone, Copy)]
enum StartMode {
    Any,
    Preparation,
    Production,
}

impl StartMode {
    const fn label(self) -> &'static str {
        match self {
            Self::Any => "start",
            Self::Preparation => "start-preparation",
            Self::Production => "start-production",
        }
    }
}

fn start_and_finish(
    client: &mut HostClient,
    plan_id: autov_contracts::ids::PlanId,
    parsed: &Parsed,
    key: String,
    mode: StartMode,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let actor = parsed.single("--actor")?.unwrap_or(DEFAULT_ACTOR);
    let grant_ids = parsed
        .values("--grant-id")
        .iter()
        .map(autov_contracts::ids::GrantId::new)
        .collect::<Result<Vec<_>, _>>()?;
    let request = StartJobRequest {
        plan_id,
        actor: actor.to_owned(),
        idempotency_key: key,
        grant_ids,
    };
    let host_request = match mode {
        StartMode::Any => HostRequest::StartJob(request),
        StartMode::Preparation => HostRequest::StartPreparation(request),
        StartMode::Production => HostRequest::StartProduction(request),
    };
    let response = client.request(&host_request)?;
    let started = match response {
        HostResponse::JobStarted(started) => started,
        other => return reject_unexpected(other),
    };
    if parsed.flag("--no-wait") {
        return print_response(HostResponse::JobStarted(started));
    }
    finish_job(client, &started.job.job_id, parsed)
}

fn finish_job(
    client: &mut HostClient,
    job_id: &JobId,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let timeout_ms = match parsed.single("--timeout-ms")? {
        Some(value) => value.parse::<u64>()?,
        None => DEFAULT_WAIT_TIMEOUT_MS,
    };
    let job = wait_for_job(client, job_id, timeout_ms)?;
    if job.state == JobState::Succeeded {
        let response = client.request(&HostRequest::GetJobResult {
            job_id: job_id.clone(),
        })?;
        return print_response(response);
    }
    print_json(&HostResponse::Job(Some(job)))?;
    Ok(ExitCode::FAILURE)
}

fn wait_for_job(
    client: &mut HostClient,
    job_id: &JobId,
    timeout_ms: u64,
) -> Result<Job, Box<dyn std::error::Error>> {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms.min(86_400_000));
    loop {
        let response = client.request(&HostRequest::GetJob {
            job_id: job_id.clone(),
        })?;
        match response {
            HostResponse::Job(Some(job)) => {
                if job.state.is_terminal() {
                    return Ok(job);
                }
            }
            HostResponse::Job(None) => {
                return Err(format!("job {job_id} not found").into());
            }
            HostResponse::Error(error) => return Err(Box::new(error)),
            other => {
                return Err(format!(
                    "unexpected host response while waiting for job: {}",
                    serde_json::to_string(&other)?
                )
                .into());
            }
        }
        if Instant::now() >= deadline {
            return Err(format!("timed out waiting for job {job_id}").into());
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

fn execute_job(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match parsed.positional(1) {
        Some("get") => {
            let job_id = JobId::new(parsed.positional(2).ok_or("job get requires a job id")?)?;
            let response = client.request(&HostRequest::GetJob { job_id })?;
            print_response(response)
        }
        Some("result") => {
            let job_id = JobId::new(parsed.positional(2).ok_or("job result requires a job id")?)?;
            let response = client.request(&HostRequest::GetJobResult { job_id })?;
            print_response(response)
        }
        Some("cancel") => {
            let job_id = JobId::new(parsed.positional(2).ok_or("job cancel requires a job id")?)?;
            let response = client.request(&HostRequest::CancelJob { job_id })?;
            print_response(response)
        }
        Some("wait") => {
            let job_id = JobId::new(parsed.positional(2).ok_or("job wait requires a job id")?)?;
            finish_job(client, &job_id, parsed)
        }
        _ => Err("usage: autov job <get|result|cancel|wait> <job-id>".into()),
    }
}

fn execute_import(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match parsed.positional(1) {
        Some("report") => {
            let job_id = JobId::new(
                parsed
                    .positional(2)
                    .ok_or("import report requires a job id")?,
            )?;
            let response = client.request(&HostRequest::GetImportReport { job_id })?;
            print_response(response)
        }
        Some("session") => {
            let job_id = JobId::new(
                parsed
                    .positional(2)
                    .ok_or("import session requires a job id")?,
            )?;
            let response = client.request(&HostRequest::GetImportSession { job_id })?;
            print_response(response)
        }
        _ => Err("usage: autov import <report|session> <job-id>".into()),
    }
}

fn reject_unexpected(response: HostResponse) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let is_error = matches!(response, HostResponse::Error(_));
    print_json(&response)?;
    if is_error {
        Ok(ExitCode::FAILURE)
    } else {
        Err("unexpected host response".into())
    }
}

fn print_response(response: HostResponse) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let is_error = matches!(response, HostResponse::Error(_));
    print_json(&response)?;
    Ok(if is_error {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn print_json<T: Serialize>(value: &T) -> Result<(), Box<dyn std::error::Error>> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

fn parse_fps(value: &str) -> Result<Fps, Box<dyn std::error::Error>> {
    if let Some((num, den)) = value.split_once('/') {
        let num: u64 = num.parse()?;
        let den: u64 = den.parse()?;
        Ok(Fps::new(num, den)?)
    } else {
        let num: u64 = value.parse()?;
        Ok(Fps::new(num, 1)?)
    }
}

fn key_input(buffer: &mut Vec<u8>, project: &str, base_revision: &str) {
    buffer.extend_from_slice(b"\0");
    buffer.extend_from_slice(project.as_bytes());
    buffer.extend_from_slice(b"\0");
    buffer.extend_from_slice(base_revision.as_bytes());
}

fn actor_arg(parsed: &Parsed) -> Result<String, Box<dyn std::error::Error>> {
    Ok(parsed
        .single("--actor")?
        .unwrap_or(DEFAULT_ACTOR)
        .to_owned())
}

fn parse_optional_u32(
    parsed: &Parsed,
    name: &str,
) -> Result<Option<u32>, Box<dyn std::error::Error>> {
    match parsed.single(name)? {
        Some(value) => {
            Ok(Some(value.parse::<u32>().map_err(|_| {
                format!("{name} must be a non-negative integer: {value}")
            })?))
        }
        None => Ok(None),
    }
}

fn project_option(parsed: &Parsed) -> Result<ProjectId, Box<dyn std::error::Error>> {
    Ok(ProjectId::new(parsed.required("--project")?)?)
}

fn positional_project(
    parsed: &Parsed,
    label: &str,
) -> Result<ProjectId, Box<dyn std::error::Error>> {
    let id = parsed
        .positional(2)
        .ok_or_else(|| format!("{label} requires a project id"))?;
    Ok(ProjectId::new(id)?)
}

fn parse_draft_payload(parsed: &Parsed) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    match (
        parsed.single("--payload")?,
        parsed.single("--payload-file")?,
    ) {
        (Some(value), None) => parse_json_arg(value),
        (None, Some(path)) => parse_json_file(path),
        (Some(_), Some(_)) => Err("provide only one of --payload and --payload-file".into()),
        (None, None) => Err("draft save requires --payload or --payload-file".into()),
    }
}

fn parse_draft_kind(value: &str) -> Result<DraftKind, Box<dyn std::error::Error>> {
    match value {
        "brief" => Ok(DraftKind::Brief),
        "script" => Ok(DraftKind::Script),
        "parameters" => Ok(DraftKind::Parameters),
        "storyboard" => Ok(DraftKind::Storyboard),
        other => Err(format!("unknown draft kind {other:?}").into()),
    }
}

fn parse_project_state(value: &str) -> Result<ProjectState, Box<dyn std::error::Error>> {
    match value {
        "active" => Ok(ProjectState::Active),
        "archived" => Ok(ProjectState::Archived),
        "recycled" => Ok(ProjectState::Recycled),
        other => Err(format!("unknown project state {other:?}").into()),
    }
}

fn parse_asset_reference_purpose(
    value: &str,
) -> Result<AssetReferencePurpose, Box<dyn std::error::Error>> {
    match value {
        "editing" => Ok(AssetReferencePurpose::Editing),
        "production" => Ok(AssetReferencePurpose::Production),
        other => Err(format!("unknown asset reference purpose {other:?}").into()),
    }
}

fn parse_check_scope(value: &str) -> Result<CheckScope, Box<dyn std::error::Error>> {
    match value {
        "composition" => Ok(CheckScope::Composition),
        "assets" => Ok(CheckScope::Assets),
        "policy" => Ok(CheckScope::Policy),
        "jobs" => Ok(CheckScope::Jobs),
        "delivery" => Ok(CheckScope::Delivery),
        "drafts" => Ok(CheckScope::Drafts),
        "analysis" => Ok(CheckScope::Analysis),
        other => Err(format!("unknown check scope {other:?}").into()),
    }
}

fn parse_observation_subject_kind(
    value: &str,
) -> Result<ObservationSubjectKind, Box<dyn std::error::Error>> {
    match value {
        "job" => Ok(ObservationSubjectKind::Job),
        "acceptance" => Ok(ObservationSubjectKind::AcceptanceReport),
        "import" => Ok(ObservationSubjectKind::ImportReport),
        "execution" => Ok(ObservationSubjectKind::ExecutionRecord),
        "preview" => Ok(ObservationSubjectKind::ChangeImpactPreview),
        "issues" => Ok(ObservationSubjectKind::IssueRecord),
        "artifacts" => Ok(ObservationSubjectKind::ArtifactManifest),
        other => Err(format!("unknown observation subject kind {other:?}").into()),
    }
}

fn parse_editor_view(value: &str) -> Result<EditorView, Box<dyn std::error::Error>> {
    match value {
        "brief" => Ok(EditorView::Brief),
        "storyboard" => Ok(EditorView::Storyboard),
        "animation" => Ok(EditorView::Animation),
        "timeline" => Ok(EditorView::Timeline),
        other => Err(format!("unknown editor view {other:?}").into()),
    }
}

fn parse_json_arg<T: DeserializeOwned>(value: &str) -> Result<T, Box<dyn std::error::Error>> {
    Ok(serde_json::from_str(value)?)
}

fn parse_json_file<T: DeserializeOwned>(path: &str) -> Result<T, Box<dyn std::error::Error>> {
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}

fn print_help() {
    println!(
        "autov — Base M0 local authoring CLI\n\
         \n\
         Global options:\n\
           --workspace <dir>       Workspace directory (default: AUTOV_WORKSPACE or cwd)\n\
         \n\
         Commands:\n\
           info\n\
           project create --name <name> [--id <id>] [--title <title>] [--actor <actor>]\n\
           project list [--state active|archived|recycled ...] [--drafts-only] [--actor <actor>]\n\
           project get <project-id>\n\
           project resume <project-id> [--actor <actor>]\n\
           project rename <project-id> --name <name> --expected <metadata-version> [--actor <actor>]\n\
           project state <project-id> --state active|archived|recycled --expected <metadata-version> [--actor <actor>]\n\
           project name <project-id> --label <label> [--revision <revision-id>] [--actor <actor>]\n\
           project versions <project-id>\n\
           project origin <project-id>\n\
           project fork <project-id> [--revision <revision-id>] [--id <new-id>] [--name <name>] [--actor <actor>]\n\
           project restore-version <project-id> --version <named-version-id> [--id <new-id>] [--name <name>] [--actor <actor>]\n\
           project backup <project-id> [--draft <draft-id> ...] [--output <file>] [--actor <actor>]\n\
           project restore-backup --file <backup.json> [--id <new-id>] [--name <name>] [--actor <actor>]\n\
           revision get <revision-id>\n\
           draft save --project <id> --kind brief|script|parameters|storyboard --target <json> --base <revision-id> --expected-seq <n> --payload <json>|--payload-file <file> --key <key> [--asset-ref <json> ...] [--actor <actor>]\n\
           draft list --project <id> [--actor <actor>]\n\
           proposal preview --project <id> --targets <json> --commands <file> --base <revision-id> [--input-draft <draft-id> ...] [--actor <actor>]\n\
           proposal adopt <proposal-id> --project <id> --base <revision-id> --key <key> [--expected-input-drafts <json>] [--actor <actor>]\n\
           proposal dismiss <proposal-id> --project <id> [--actor <actor>]\n\
           resume get --project <id> [--actor <actor>]\n\
           resume save --project <id> --revision <revision-id> --view brief|storyboard|animation|timeline --selection <json> --playhead <json> [--actor <actor>]\n\
           checks list|recheck --project <id> [--revision <revision-id>] [--scope <composition|assets|policy|jobs|delivery|drafts|analysis> ...] [--actor <actor>]\n\
           checks detail --project <id> --issue <issue-id> --target <json> [--revision <revision-id>] [--actor <actor>]\n\
           export prepare --project <id> [--actor <actor>]\n\
           export confirm --project <id> --revision <revision-id> --expected-head <revision-id> [--continue-with-drafts] [--actor <actor>]\n\
           delivery list --project <id>\n\
           jobs list --project <id>\n\
           apply --project <id> --commands <commands.json> [--base <revision>] [--key <key>] [--actor <actor>]\n\
           render --project <id> [--revision <rev>] [--fps <fps>] --font <family>=<path> [--font ...] [--codec libopenh264] [--key <key>] [--no-wait]\n\
           preview frame --project <id> --revision <revision-id> --frame <index> [--fps <fps>] --font <family>=<path> [--font ...] [--actor <actor>] [--key <key>] [--no-wait]\n\
           probe --source <path> [--key <key>] [--no-wait]\n\
           start --plan <plan-id> [--grant-id <id> ...] [--actor <actor>] [--key <key>] [--no-wait]\n\
           start-preparation --plan <plan-id> [--grant-id <id> ...] [--actor <actor>] [--key <key>] [--no-wait]\n\
           start-production --plan <plan-id> [--grant-id <id> ...] [--actor <actor>] [--key <key>] [--no-wait]\n\
           import report <job-id>\n\
           import session <job-id>\n\
           asset list|get <asset-id>\n\
           asset search --project <id> [--query <text>] [--include-unavailable]\n\
           asset attach --project <id> --asset <id> --hash <content-hash> --purpose editing|production --key <key> [--actor <actor>]\n\
           asset detach --project <id> --asset <id> --hash <content-hash> --purpose editing|production [--actor <actor>]\n\
           asset project <project-id>\n\
           asset scope --asset <id> --scope workspace|project [--project <id>] [--actor <actor>]\n\
           asset revoke --asset <id> [--actor <actor>]\n\
           component-pack list|get <pack-id> <version>\n\
           knowledge search --query <text> [--reference <ref>] [--project <project-id>]\n\
           knowledge get <knowledge-id> [--project <project-id>]\n\
           knowledge rebuild-index\n\
           content gc-preview\n\
           content retention\n\
           policy epoch\n\
           plan estimate|estimates|route|routes|approvals <plan-id>\n\
           capabilities\n\
           capability-disclosure <capability-id> --level l0|l1|l2 [--version <version>] [--build-hash <sha256>]\n\
           experience-statistics --project <project-id>\n\
           capability-snapshots\n\
           semantic-resolve --file <semantic-request.json>\n\
           semantic-resolve-component --file <component-semantic-request.json>\n\
           observation job|acceptance|import|execution --job <job-id> [--actor <actor>] [--project <project-id>] [--max-evidence-refs <n>]\n\
           observation preview --proposal <proposal-id> [--actor <actor>] [--project <project-id>] [--max-evidence-refs <n>]\n\
           observation issues --project <project-id> [--revision <revision-id>] [--scope <...> ...] [--actor <actor>] [--max-evidence-refs <n>]\n\
           observation artifacts --job <job-id> [--actor <actor>] [--project <project-id>] [--max-evidence-refs <n>]\n\
           observation detail --kind <job|acceptance|import|execution|preview|issues|artifacts> --subject <subject-id> [--revision <revision-id>] [--scope <...> ...] [--actor <actor>] [--project <project-id>]\n\
           agent-run create --project <id> --revision <revision-id> --mode manual|assisted|automatic --max-steps <n> --max-elapsed-ms <n> --max-cost-units <n> --max-consecutive-failures <n> [--run <run-id>] [--authorized-job <job-id> ...]\n\
           agent-run run --run <run-id> --endpoint http://localhost:<port>/v1 --model <model> --prompt <text> [--allow-tool <name> ...] [--session <path>] [--resume] [--force-initial-tool] [--max-tokens <n>] [--temperature <n>] [--context-tokens <n>] [--actor <id>]\n\
           agent-run get|interrupt|resume|cancel --run <run-id>\n\
           agent-run list --project <id>\n\
           preference list [--actor <actor>]\n\
           preference save --id <preference-id> --key <key> --value <value> [--actor <actor>] [--disabled]\n\
           preference delete --id <preference-id>\n\
           acceptance get|create <job-id>\n\
           exports <job-id>\n\
           job get|result|cancel|wait <job-id>\n\
         \n\
         Media operations require a Core Host configured with AUTOV_FFMPEG and optionally AUTOV_FFPROBE.\n\
         The CLI connects to the single-writer Core Host and starts it when it is not running."
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_frame_accepts_frame_option() {
        let parsed = parse(vec![
            "preview".into(),
            "frame".into(),
            "--project".into(),
            "project-1".into(),
            "--revision".into(),
            "revision-1".into(),
            "--frame".into(),
            "12".into(),
            "--fps".into(),
            "30".into(),
        ])
        .expect("preview frame args should parse");
        assert_eq!(parsed.positional(0), Some("preview"));
        assert_eq!(parsed.positional(1), Some("frame"));
        assert_eq!(parsed.required("--frame").unwrap(), "12");
    }

    #[test]
    fn observation_accepts_job_and_actor_options() {
        let parsed = parse(vec![
            "observation".into(),
            "acceptance".into(),
            "--job".into(),
            "job-observation-1".into(),
            "--actor".into(),
            "alice".into(),
            "--project".into(),
            "project-1".into(),
            "--max-evidence-refs".into(),
            "2".into(),
        ])
        .expect("observation args should parse");
        assert_eq!(parsed.positional(0), Some("observation"));
        assert_eq!(parsed.positional(1), Some("acceptance"));
        assert_eq!(parsed.required("--job").unwrap(), "job-observation-1");
        assert_eq!(parsed.required("--actor").unwrap(), "alice");
        assert_eq!(parsed.required("--project").unwrap(), "project-1");
        assert_eq!(
            parse_optional_u32(&parsed, "--max-evidence-refs").unwrap(),
            Some(2)
        );
    }

    #[test]
    fn observation_rejects_invalid_evidence_limit() {
        let parsed = parse(vec![
            "observation".into(),
            "job".into(),
            "--job".into(),
            "job-observation-1".into(),
            "--max-evidence-refs".into(),
            "not-a-number".into(),
        ])
        .expect("observation args should parse");
        assert!(parse_optional_u32(&parsed, "--max-evidence-refs").is_err());
        let parsed = parse(vec![
            "observation".into(),
            "job".into(),
            "--job".into(),
            "job-observation-1".into(),
        ])
        .expect("observation args should parse");
        assert_eq!(
            parse_optional_u32(&parsed, "--max-evidence-refs").unwrap(),
            None
        );
    }

    #[test]
    fn observation_preview_accepts_proposal_option() {
        let parsed = parse(vec![
            "observation".into(),
            "preview".into(),
            "--proposal".into(),
            "proposal-1".into(),
            "--actor".into(),
            "alice".into(),
            "--project".into(),
            "project-1".into(),
            "--max-evidence-refs".into(),
            "3".into(),
        ])
        .expect("preview observation args should parse");
        assert_eq!(parsed.positional(0), Some("observation"));
        assert_eq!(parsed.positional(1), Some("preview"));
        assert_eq!(parsed.required("--proposal").unwrap(), "proposal-1");
        assert_eq!(
            parse_optional_u32(&parsed, "--max-evidence-refs").unwrap(),
            Some(3)
        );
    }

    #[test]
    fn observation_issues_accepts_scope_and_revision_options() {
        let parsed = parse(vec![
            "observation".into(),
            "issues".into(),
            "--project".into(),
            "project-1".into(),
            "--revision".into(),
            "revision-1".into(),
            "--scope".into(),
            "composition".into(),
            "--scope".into(),
            "assets".into(),
            "--max-evidence-refs".into(),
            "4".into(),
        ])
        .expect("issue observation args should parse");
        assert_eq!(parsed.positional(0), Some("observation"));
        assert_eq!(parsed.positional(1), Some("issues"));
        assert_eq!(parsed.required("--project").unwrap(), "project-1");
        assert_eq!(parsed.required("--revision").unwrap(), "revision-1");
        assert_eq!(parsed.values("--scope").len(), 2);
        assert!(matches!(
            parse_check_scope("composition").unwrap(),
            CheckScope::Composition
        ));
        assert_eq!(
            parse_optional_u32(&parsed, "--max-evidence-refs").unwrap(),
            Some(4)
        );
    }

    #[test]
    fn observation_artifacts_accepts_job_option() {
        let parsed = parse(vec![
            "observation".into(),
            "artifacts".into(),
            "--job".into(),
            "job-observation-1".into(),
            "--actor".into(),
            "alice".into(),
            "--project".into(),
            "project-1".into(),
            "--max-evidence-refs".into(),
            "2".into(),
        ])
        .expect("artifact observation args should parse");
        assert_eq!(parsed.positional(0), Some("observation"));
        assert_eq!(parsed.positional(1), Some("artifacts"));
        assert_eq!(parsed.required("--job").unwrap(), "job-observation-1");
        assert_eq!(parsed.required("--actor").unwrap(), "alice");
        assert_eq!(
            parse_optional_u32(&parsed, "--max-evidence-refs").unwrap(),
            Some(2)
        );
    }

    #[test]
    fn observation_detail_accepts_kind_subject_and_scope() {
        let parsed = parse(vec![
            "observation".into(),
            "detail".into(),
            "--kind".into(),
            "issues".into(),
            "--subject".into(),
            "issue-digest".into(),
            "--project".into(),
            "project-1".into(),
            "--revision".into(),
            "revision-1".into(),
            "--scope".into(),
            "assets".into(),
            "--actor".into(),
            "alice".into(),
        ])
        .expect("observation detail args should parse");
        assert_eq!(parsed.positional(0), Some("observation"));
        assert_eq!(parsed.positional(1), Some("detail"));
        assert!(matches!(
            parse_observation_subject_kind(parsed.required("--kind").unwrap()).unwrap(),
            ObservationSubjectKind::IssueRecord
        ));
        assert_eq!(parsed.required("--subject").unwrap(), "issue-digest");
        assert_eq!(parsed.required("--revision").unwrap(), "revision-1");
        assert_eq!(parsed.values("--scope").len(), 1);
        assert!(parse_observation_subject_kind("unknown").is_err());
    }

    #[test]
    fn preference_save_accepts_id_key_value_and_disabled() {
        let parsed = parse(vec![
            "preference".into(),
            "save".into(),
            "--id".into(),
            "pref-1".into(),
            "--key".into(),
            "caption_tone".into(),
            "--value".into(),
            "concise Chinese".into(),
            "--actor".into(),
            "alice".into(),
            "--disabled".into(),
        ])
        .expect("preference save args should parse");
        assert_eq!(parsed.positional(0), Some("preference"));
        assert_eq!(parsed.positional(1), Some("save"));
        assert_eq!(parsed.required("--id").unwrap(), "pref-1");
        assert_eq!(parsed.required("--key").unwrap(), "caption_tone");
        assert_eq!(parsed.required("--value").unwrap(), "concise Chinese");
        assert_eq!(parsed.required("--actor").unwrap(), "alice");
        assert!(parsed.flag("--disabled"));
        let list = parse(vec![
            "preference".into(),
            "list".into(),
            "--actor".into(),
            "alice".into(),
        ])
        .expect("preference list args should parse");
        assert_eq!(list.single("--actor").unwrap(), Some("alice"));
    }

    #[test]
    fn experience_statistics_accepts_project_option() {
        let parsed = parse(vec![
            "experience-statistics".into(),
            "--project".into(),
            "project-experience".into(),
        ])
        .expect("experience statistics args should parse");
        assert_eq!(parsed.positional(0), Some("experience-statistics"));
        assert_eq!(parsed.required("--project").unwrap(), "project-experience");
    }

    #[test]
    fn agent_run_cli_parses_limits_jobs_and_mode() {
        let parsed = parse(vec![
            "agent-run".into(),
            "create".into(),
            "--project".into(),
            "project-agent".into(),
            "--revision".into(),
            "revision-agent".into(),
            "--mode".into(),
            "automatic".into(),
            "--run".into(),
            "run-cli-1".into(),
            "--max-steps".into(),
            "5".into(),
            "--max-elapsed-ms".into(),
            "10000".into(),
            "--max-cost-units".into(),
            "100".into(),
            "--max-consecutive-failures".into(),
            "3".into(),
            "--authorized-job".into(),
            "job-cli-1".into(),
            "--authorized-job".into(),
            "job-cli-2".into(),
        ])
        .expect("agent run create args should parse");
        assert_eq!(parsed.positional(0), Some("agent-run"));
        assert_eq!(parsed.positional(1), Some("create"));
        assert_eq!(parsed.required("--run").unwrap(), "run-cli-1");
        assert_eq!(
            parse_agent_run_mode(&parsed).unwrap(),
            AgentRunMode::Automatic
        );
        assert_eq!(required_u32(&parsed, "--max-steps").unwrap(), 5);
        assert_eq!(required_u64(&parsed, "--max-elapsed-ms").unwrap(), 10_000);
        assert_eq!(required_u64(&parsed, "--max-cost-units").unwrap(), 100);
        assert_eq!(
            required_u32(&parsed, "--max-consecutive-failures").unwrap(),
            3
        );
        assert_eq!(
            parsed.values("--authorized-job"),
            ["job-cli-1", "job-cli-2"]
        );
    }

    #[test]
    fn agent_run_cli_parses_transitions_and_rejects_bad_mode() {
        let parsed = parse(vec![
            "agent-run".into(),
            "interrupt".into(),
            "--run".into(),
            "run-cli-2".into(),
        ])
        .expect("agent run interrupt args should parse");
        assert_eq!(parsed.positional(1), Some("interrupt"));
        assert_eq!(parsed.required("--run").unwrap(), "run-cli-2");
        let invalid = parse(vec![
            "agent-run".into(),
            "create".into(),
            "--mode".into(),
            "autonomous".into(),
        ])
        .expect("unknown mode still parses as text");
        assert!(parse_agent_run_mode(&invalid).is_err());
        let list = parse(vec![
            "agent-run".into(),
            "list".into(),
            "--project".into(),
            "project-agent".into(),
        ])
        .expect("agent run list args should parse");
        assert_eq!(list.positional(1), Some("list"));
        assert_eq!(list.required("--project").unwrap(), "project-agent");
    }

    #[test]
    fn agent_run_cli_parses_runtime_options() {
        let parsed = parse(
            [
                "agent-run",
                "run",
                "--run",
                "run-cli-3",
                "--endpoint",
                "http://127.0.0.1:8080/v1",
                "--model",
                "qwen2.5-1.5b-instruct",
                "--prompt",
                "List projects",
                "--allow-tool",
                "list_projects",
                "--allow-tool",
                "get_job",
                "--session",
                "target/agent-session.json",
                "--resume",
                "--force-initial-tool",
                "--max-tokens",
                "64",
                "--temperature",
                "0.0",
                "--context-tokens",
                "512",
                "--actor",
                "agent-test",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        )
        .expect("agent run runtime args should parse");
        assert_eq!(parsed.positional(0), Some("agent-run"));
        assert_eq!(parsed.positional(1), Some("run"));
        assert_eq!(
            parsed.required("--endpoint").unwrap(),
            "http://127.0.0.1:8080/v1"
        );
        assert_eq!(parsed.values("--allow-tool"), ["list_projects", "get_job"]);
        assert!(parsed.flag("--resume"));
        assert!(parsed.flag("--force-initial-tool"));
        assert_eq!(parsed.single("--max-tokens").unwrap(), Some("64"));
        assert_eq!(parsed.single("--context-tokens").unwrap(), Some("512"));
    }
}

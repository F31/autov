use autov_app::files::font_resource;
use autov_app::host_connect::connect_or_start;
use autov_contracts::api::{
    CreateProbePlanRequest, CreateProductionPlanRequest, HostRequest, HostResponse,
    SearchKnowledgeRequest, StartJobRequest,
};
use autov_contracts::canonical::sha256_hex;
use autov_contracts::capability::{CapabilityId, FontResource};
use autov_contracts::content::ContentHash;
use autov_contracts::ids::{
    AssetId, JobId, KnowledgeEntryId, PackId, PlanId, ProjectId, RevisionId, WorkspaceId,
};
use autov_contracts::job::{Job, JobState};
use autov_contracts::observation::{CapabilityDisclosureLevel, CapabilityDisclosureRequest};
use autov_contracts::project::{
    ApplyCommandsRequest, CompositionCommand, CreateProjectRequest, VideoGoalSpec,
};
use autov_contracts::time::Fps;
use autov_kernel::HostClient;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

const VALUE_FLAGS: &[&str] = &[
    "--workspace",
    "--name",
    "--id",
    "--title",
    "--project",
    "--base",
    "--key",
    "--actor",
    "--commands",
    "--revision",
    "--fps",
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
];
const BOOL_FLAGS: &[&str] = &["--no-wait", "--help", "-h"];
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
        "apply" => execute_apply(client, parsed),
        "render" => execute_render(client, parsed),
        "probe" => execute_probe(client, parsed),
        "start" => execute_start(client, parsed),
        "start-preparation" => execute_typed_start(client, parsed, StartMode::Preparation),
        "start-production" => execute_typed_start(client, parsed, StartMode::Production),
        "import" => execute_import(client, parsed),
        "asset" => execute_asset(client, parsed),
        "component-pack" => execute_component_pack(client, parsed),
        "knowledge" => execute_knowledge(client, parsed),
        "content" => execute_content(client, parsed),
        "policy" => execute_policy(client, parsed),
        "plan" => execute_plan(client, parsed),
        "capabilities" => {
            let response = client.request(&HostRequest::GetCapabilityRegistry)?;
            print_response(response)
        }
        "capability-disclosure" => execute_capability_disclosure(client, parsed),
        "capability-snapshots" => {
            let response = client.request(&HostRequest::ListCapabilitySnapshots)?;
            print_response(response)
        }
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
        _ => Err("usage: autov asset <list|get <asset-id>>".into()),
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
            let response = client.request(&HostRequest::ProjectList {
                workspace_id: WorkspaceId::default_workspace()?,
            })?;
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
        _ => Err("usage: autov project <create|list|get>".into()),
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
           project list\n\
           project get <project-id>\n\
           revision get <revision-id>\n\
           apply --project <id> --commands <commands.json> [--base <revision>] [--key <key>] [--actor <actor>]\n\
           render --project <id> [--revision <rev>] [--fps <fps>] --font <family>=<path> [--font ...] [--codec libopenh264] [--key <key>] [--no-wait]\n\
           probe --source <path> [--key <key>] [--no-wait]\n\
           start --plan <plan-id> [--grant-id <id> ...] [--actor <actor>] [--key <key>] [--no-wait]\n\
           start-preparation --plan <plan-id> [--grant-id <id> ...] [--actor <actor>] [--key <key>] [--no-wait]\n\
           start-production --plan <plan-id> [--grant-id <id> ...] [--actor <actor>] [--key <key>] [--no-wait]\n\
           import report <job-id>\n\
           import session <job-id>\n\
           asset list|get <asset-id>\n\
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
           capability-snapshots\n\
           acceptance get|create <job-id>\n\
           exports <job-id>\n\
           job get|result|cancel|wait <job-id>\n\
         \n\
         Media operations require a Core Host configured with AUTOV_FFMPEG and optionally AUTOV_FFPROBE.\n\
         The CLI connects to the single-writer Core Host and starts it when it is not running."
    );
}

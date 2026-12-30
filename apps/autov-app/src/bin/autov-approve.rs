//! Interactive trusted-local approval CLI.
//!
//! This binary is the only executable the Core Host trusts for approval
//! mutations. It requires a real terminal, displays the plan-bound scope, and
//! asks for explicit confirmation before issuing or revoking an ApprovalGrant.

use autov_app::host_connect::connect_or_start;
use autov_contracts::api::{
    AddContentRetentionRootRequest, CreateImportPlanRequest, CreateLocalImportPlanRequest,
    ExecuteContentGcRequest, ExportArtifactRequest, HostRequest, HostResponse,
    InstallHostSkillRequest, IssueApprovalGrantRequest, RecordAcceptanceReviewRequest,
    RegisterComponentPackRequest, RegisterKnowledgePackRequest, RegisterPackDocumentRequest,
    RemoveContentRetentionRootRequest, RevokeKnowledgeEntryRequest,
    SetComponentPackLifecycleRequest, SetHostSkillLifecycleRequest,
};
use autov_contracts::capability::{source_fetch_origin, SourceFetchPurpose};
use autov_contracts::component_pack::{ComponentPackManifest, MAX_COMPONENT_PACK_MANIFEST_BYTES};
use autov_contracts::content::{
    ContentHash, DatasetImportSpec, RetentionRootKind, RetentionTarget,
};
use autov_contracts::delivery::ReviewDecision;
use autov_contracts::ids::{
    ArtifactId, AssetId, GrantId, JobId, KnowledgeEntryId, PackId, PlanId, ProjectId,
};
use autov_contracts::pack_document::PackDocumentKind;
use autov_contracts::pack_lifecycle::{CapabilityPackLifecycleState, HostSkillInstallRecord};
use autov_contracts::plan::NodeParameters;
use autov_contracts::policy::AuthorizationAction;
use autov_contracts::settings::{DiagnosticBundle, WorkspaceSettings};
use autov_core::plan::required_authorization_actions;
use autov_kernel::HostClient;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("autov-approve: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let parsed = parse(std::env::args().skip(1).collect())?;
    if parsed.help || parsed.command.is_none() {
        print_help();
        return Ok(ExitCode::SUCCESS);
    }
    let workspace = match parsed.values.get("--workspace") {
        Some(path) => PathBuf::from(path),
        None => match std::env::var_os("AUTOV_WORKSPACE") {
            Some(path) => PathBuf::from(path),
            None => std::env::current_dir()?,
        },
    };
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err("approval requires an interactive terminal".into());
    }
    let mut client = connect_or_start(&workspace)?;
    match parsed.command.as_deref() {
        Some("grant") => issue(&mut client, &parsed),
        Some("import-url") => import_url(&mut client, &parsed),
        Some("import-file") => import_file(&mut client, &parsed),
        Some("knowledge-register") => knowledge_register(&mut client, &parsed),
        Some("component-pack-register") => component_pack_register(&mut client, &parsed),
        Some("component-pack-state") => component_pack_state(&mut client, &parsed),
        Some("host-skill-install") => host_skill_install(&mut client, &parsed),
        Some("host-skill-state") => host_skill_state(&mut client, &parsed),
        Some("settings-show") => settings_show(&mut client),
        Some("settings-set") => settings_set(&mut client, &parsed),
        Some("settings-diagnostics") => settings_diagnostics(&mut client, &parsed),
        Some("pack-document-register") => pack_document_register(&mut client, &parsed),
        Some("knowledge-revoke") => knowledge_revoke(&mut client, &parsed),
        Some("content-protect") => content_protect(&mut client, &parsed),
        Some("content-unprotect") => content_unprotect(&mut client, &parsed),
        Some("content-gc") => content_gc(&mut client, &parsed),
        Some("advance-epoch") => advance_epoch(&mut client, &parsed),
        Some("acceptance-review") => acceptance_review(&mut client, &parsed),
        Some("export") => export_artifact(&mut client, &parsed),
        Some("probe-capabilities") => probe_capabilities(&mut client),
        Some("revoke") => revoke(&mut client, &parsed),
        Some(other) => Err(format!("unknown command {other:?}").into()),
        None => Err("missing approval command".into()),
    }
}

fn issue(client: &mut HostClient, parsed: &Parsed) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let plan_id = PlanId::new(required(parsed, "--plan")?)?;
    let grant_id = GrantId::new(required(parsed, "--grant-id")?)?;
    let actor = required(parsed, "--actor")?.to_owned();
    let action = parse_action(required(parsed, "--action")?)?;
    let remaining_uses = parsed
        .values
        .get("--uses")
        .map(|value| value.parse::<u32>())
        .transpose()?
        .unwrap_or(1);
    let expires_at_ms = parsed
        .values
        .get("--expires-at-ms")
        .map(|value| value.parse::<i64>())
        .transpose()?
        .unwrap_or_else(|| now_ms().saturating_add(60 * 60 * 1000));

    let plan = match client.request(&HostRequest::GetPlan {
        plan_id: plan_id.clone(),
    })? {
        HostResponse::Plan(plan) => plan,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => return Err(format!("unexpected plan response: {other:?}").into()),
    };
    let required_actions = required_authorization_actions(&plan.contract);
    if !required_actions.contains(&action) {
        return Err(format!("action {action:?} is not required by plan {plan_id}").into());
    }
    println!("Plan: {}", plan.plan_id);
    println!("Plan hash: {}", plan.canonical_plan_hash.as_str());
    println!("Purpose: {:?}", plan.contract.purpose);
    println!("Graph nodes: {}", plan.contract.graph.nodes.len());
    println!("Effects: {:?}", plan.contract.effects);
    println!(
        "Approved destinations: {:?}",
        plan.contract.approved_data_destinations
    );
    println!("Cost upper bound: {}", plan.contract.cost_upper_bound);
    println!("Resource limits: {:?}", plan.contract.resource_limits);
    println!("Plan expiry: {:?}", plan.contract.expiry_ms);
    println!("Required actions: {:?}", required_actions);
    for node in &plan.contract.graph.nodes {
        if let NodeParameters::SourceFetch { request } = &node.parameters {
            println!(
                "Source fetch: purpose={:?} access_right={} use_right={} declarant={} max_bytes={}",
                request.purpose,
                request.access_right_confirmed,
                request.use_right_confirmed,
                request.declarant,
                request.max_bytes
            );
        }
    }
    println!(
        "Requested grant: id={grant_id} actor={actor} action={action:?} uses={remaining_uses} expires_at_ms={expires_at_ms}"
    );
    confirm("Type APPROVE to issue this grant: ", "APPROVE")?;
    let response = client.request(&HostRequest::IssueApprovalGrant(
        IssueApprovalGrantRequest {
            grant_id,
            plan_id,
            actor,
            action,
            remaining_uses,
            expires_at_ms: Some(expires_at_ms),
        },
    ))?;
    print_grant(response)
}

fn revoke(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let grant_id = GrantId::new(required(parsed, "--grant-id")?)?;
    println!("Requested revocation of grant: {grant_id}");
    confirm("Type REVOKE to revoke this grant: ", "REVOKE")?;
    let response = client.request(&HostRequest::RevokeApprovalGrant { grant_id })?;
    print_grant(response)
}

fn import_url(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let url = required(parsed, "--url")?.to_owned();
    let purpose = parse_purpose(required(parsed, "--purpose")?)?;
    let declarant = required(parsed, "--declarant")?.to_owned();
    let max_bytes = required(parsed, "--max-bytes")?.parse::<u64>()?;
    let acquired_at_ms = parsed
        .values
        .get("--acquired-at-ms")
        .map(|value| value.parse::<i64>())
        .transpose()?
        .unwrap_or_else(now_ms);
    if max_bytes == 0 {
        return Err("--max-bytes must be positive".into());
    }
    let origin = source_fetch_origin(&url)?;
    println!("Direct link origin: {origin}");
    println!("Purpose: {purpose:?}");
    println!("Maximum bytes: {max_bytes}");
    println!("Declarant: {declarant}");
    confirm(
        "Type CONFIRM to confirm access/use rights for this URL and purpose: ",
        "CONFIRM",
    )?;
    let response = client.request(&HostRequest::CreateImportPlan(CreateImportPlanRequest {
        url,
        purpose,
        access_right_confirmed: true,
        use_right_confirmed: true,
        declarant,
        max_bytes,
        acquired_at_ms,
    }))?;
    match response {
        HostResponse::Plan(plan) => {
            println!("Import plan: {}", plan.plan_id);
            println!("Plan hash: {}", plan.canonical_plan_hash.as_str());
            println!(
                "Approved destinations: {:?}",
                plan.contract.approved_data_destinations
            );
            println!(
                "Next: autov-approve grant --plan {} --grant-id <id> --actor <actor> --action network",
                plan.plan_id
            );
            println!(
                "Then: autov start --plan {} --grant-id <id> --actor <actor> --key <key>",
                plan.plan_id
            );
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected import plan response: {other:?}").into()),
    }
}

fn import_file(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let path = required(parsed, "--path")?;
    let purpose = parse_purpose(required(parsed, "--purpose")?)?;
    let declarant = required(parsed, "--declarant")?.to_owned();
    let max_bytes = required(parsed, "--max-bytes")?.parse::<u64>()?;
    let acquired_at_ms = parsed
        .values
        .get("--acquired-at-ms")
        .map(|value| value.parse::<i64>())
        .transpose()?
        .unwrap_or_else(now_ms);
    if max_bytes == 0 {
        return Err("--max-bytes must be positive".into());
    }
    let dataset = match parsed.values.get("--dataset-spec") {
        Some(path) => {
            let bytes = std::fs::read(path)?;
            let spec: DatasetImportSpec = serde_json::from_slice(&bytes)?;
            spec.validate()?;
            println!(
                "Dataset schema: source={} key={} columns={} expected_rows={:?}",
                spec.source,
                spec.key,
                spec.columns.len(),
                spec.expected_rows
            );
            Some(spec)
        }
        None => None,
    };
    let canonical = std::fs::canonicalize(path)?;
    println!("Local file: {}", canonical.display());
    println!("Purpose: {purpose:?}");
    println!("Maximum bytes: {max_bytes}");
    println!("Declarant: {declarant}");
    confirm(
        "Type CONFIRM to confirm access/use rights for this local file and purpose: ",
        "CONFIRM",
    )?;
    let response = client.request(&HostRequest::CreateLocalImportPlan(
        CreateLocalImportPlanRequest {
            source_path: canonical.to_string_lossy().into_owned(),
            purpose,
            access_right_confirmed: true,
            use_right_confirmed: true,
            declarant,
            max_bytes,
            acquired_at_ms,
            dataset,
        },
    ))?;
    match response {
        HostResponse::Plan(plan) => {
            println!("Import plan: {}", plan.plan_id);
            println!("Plan hash: {}", plan.canonical_plan_hash.as_str());
            println!(
                "Next: autov start --plan {} --actor <actor> --key <key>",
                plan.plan_id
            );
            println!("Then: autov import report <job-id>");
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected local import plan response: {other:?}").into()),
    }
}

fn knowledge_register(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let path = required(parsed, "--path")?;
    let canonical = std::fs::canonicalize(path)?;
    let project_id = parsed
        .values
        .get("--project")
        .map(ProjectId::new)
        .transpose()?;
    let declarant = required(parsed, "--declarant")?.to_owned();
    println!("Knowledge pack: {}", canonical.display());
    println!(
        "Project scope: {}",
        project_id
            .as_ref()
            .map(|id| id.as_str())
            .unwrap_or("workspace")
    );
    println!("Declarant: {declarant}");
    confirm(
        "Type CONFIRM to confirm access/use rights for this knowledge pack and scope: ",
        "CONFIRM",
    )?;
    let response = client.request(&HostRequest::RegisterKnowledgePack(
        RegisterKnowledgePackRequest {
            source_path: canonical.to_string_lossy().into_owned(),
            project_id,
            access_right_confirmed: true,
            use_right_confirmed: true,
            declarant,
        },
    ))?;
    match response {
        HostResponse::KnowledgeEntries(entries) => {
            for entry in entries {
                println!(
                    "Registered knowledge: id={} title={} source={} locator={} version={} status={:?}",
                    entry.knowledge_id,
                    entry.title,
                    entry.source_ref,
                    entry.locator,
                    entry.version,
                    entry.status
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected knowledge registration response: {other:?}").into()),
    }
}

fn knowledge_revoke(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let knowledge_id = KnowledgeEntryId::new(required(parsed, "--id")?)?;
    let project_id = parsed
        .values
        .get("--project")
        .map(ProjectId::new)
        .transpose()?;
    println!("Requested knowledge revocation: {knowledge_id}");
    println!(
        "Project scope: {}",
        project_id
            .as_ref()
            .map(|id| id.as_str())
            .unwrap_or("workspace")
    );
    confirm("Type REVOKE to revoke this knowledge entry: ", "REVOKE")?;
    let response = client.request(&HostRequest::RevokeKnowledgeEntry(
        RevokeKnowledgeEntryRequest {
            knowledge_id,
            project_id,
        },
    ))?;
    match response {
        HostResponse::KnowledgeEntry(Some(entry)) => {
            println!(
                "Revoked knowledge: id={} status={:?}",
                entry.knowledge_id, entry.status
            );
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::KnowledgeEntry(None) => {
            eprintln!("autov-approve: knowledge entry was not found");
            Ok(ExitCode::FAILURE)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected knowledge revocation response: {other:?}").into()),
    }
}

fn component_pack_register(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let source_path = required(parsed, "--path")?.to_owned();
    let review_ref = required(parsed, "--review-ref")?.to_owned();
    let canonical = std::fs::canonicalize(&source_path)?;
    let metadata = std::fs::metadata(&canonical)?;
    if !metadata.is_file() {
        return Err("component pack manifest must be a regular file".into());
    }
    if metadata.len() > MAX_COMPONENT_PACK_MANIFEST_BYTES {
        return Err("component pack manifest exceeds the local registration limit".into());
    }
    let bytes = std::fs::read(&canonical)?;
    let manifest = ComponentPackManifest::from_json_bytes(&bytes)?;
    let content_hash = manifest.content_hash()?;
    println!("Component pack manifest: {}", canonical.display());
    println!(
        "Pack: {}@{} hash={}",
        manifest.pack_id,
        manifest.version,
        content_hash.as_str()
    );
    println!(
        "License: {} notice={}",
        manifest.license.identifier,
        manifest.license.notice.as_deref().unwrap_or("-")
    );
    println!(
        "Components: {} features={:?}",
        manifest.components.len(),
        manifest.allowed_features
    );
    println!("Review reference: {review_ref}");
    confirm(
        "Type CONFIRM to register this reviewed component pack: ",
        "CONFIRM",
    )?;
    let response = client.request(&HostRequest::RegisterComponentPack(
        RegisterComponentPackRequest {
            source_path: canonical.to_string_lossy().into_owned(),
            review_ref,
        },
    ))?;
    match response {
        HostResponse::ComponentPack(Some(pack)) => {
            println!(
                "Registered component pack: id={} version={} hash={} registered_at_ms={}",
                pack.manifest.pack_id,
                pack.manifest.version,
                pack.content_hash.as_str(),
                pack.registered_at_ms
            );
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::ComponentPack(None) => {
            eprintln!("autov-approve: component pack registration returned no record");
            Ok(ExitCode::FAILURE)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected component pack registration response: {other:?}").into()),
    }
}

fn pack_document_register(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let kind = match required(parsed, "--kind")? {
        "template" => PackDocumentKind::Template,
        "brand" => PackDocumentKind::Brand,
        "scenario-kit" | "scenario_kit" => PackDocumentKind::ScenarioKit,
        "recipe" => PackDocumentKind::Recipe,
        other => return Err(format!("unsupported pack document kind {other:?}").into()),
    };
    let source_path = required(parsed, "--path")?.to_owned();
    let review_ref = required(parsed, "--review-ref")?.to_owned();
    let canonical = std::fs::canonicalize(&source_path)?;
    println!("Pack document kind: {}", kind.as_str());
    println!("Pack document manifest: {}", canonical.display());
    println!("Review reference: {review_ref}");
    confirm(
        "Type CONFIRM to register this reviewed pack document: ",
        "CONFIRM",
    )?;
    let response = client.request(&HostRequest::RegisterPackDocument(
        RegisterPackDocumentRequest {
            kind,
            source_path: canonical.to_string_lossy().into_owned(),
            review_ref,
        },
    ))?;
    match response {
        HostResponse::PackDocument(Some(document)) => {
            println!(
                "Registered {} pack {}@{} hash={} review={}",
                document.kind.as_str(),
                document.pack_id,
                document.version,
                document.content_hash.as_str(),
                document.review_ref
            );
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected pack document registration response: {other:?}").into()),
    }
}

fn component_pack_state(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let pack_id = PackId::new(required(parsed, "--pack")?)?;
    let version = required(parsed, "--version")?.to_owned();
    let state = match required(parsed, "--state")? {
        "enabled" => CapabilityPackLifecycleState::Enabled,
        "disabled" => CapabilityPackLifecycleState::Disabled,
        "uninstalled" => CapabilityPackLifecycleState::Uninstalled,
        other => return Err(format!("unsupported component pack state {other:?}").into()),
    };
    println!("Component pack: {pack_id}@{version}");
    println!("Target lifecycle state: {}", state.as_str());
    confirm(
        "Type CONFIRM to change this component pack lifecycle state: ",
        "CONFIRM",
    )?;
    let response = client.request(&HostRequest::SetComponentPackLifecycle(
        SetComponentPackLifecycleRequest {
            pack_id,
            version,
            state,
        },
    ))?;
    match response {
        HostResponse::ComponentPack(Some(pack)) => {
            println!(
                "Component pack {}@{} lifecycle={} updated_at_ms={}",
                pack.manifest.pack_id,
                pack.manifest.version,
                pack.lifecycle_state.as_str(),
                pack.lifecycle_updated_at_ms
            );
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected component pack lifecycle response: {other:?}").into()),
    }
}

fn content_protect(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let target = parse_retention_target(parsed)?;
    let kind = parse_retention_kind(parsed)?;
    let reason = required(parsed, "--reason")?.to_owned();
    let actor = parsed
        .values
        .get("--actor")
        .cloned()
        .unwrap_or_else(|| "cli".to_owned());
    println!(
        "Protect {} {} as {:?}: {}",
        target.kind_label(),
        target.target_id(),
        kind,
        reason
    );
    confirm(
        "Type CONFIRM to add this content retention root: ",
        "CONFIRM",
    )?;
    let response = client.request(&HostRequest::AddContentRetentionRoot(
        AddContentRetentionRootRequest {
            target,
            kind,
            reason,
            actor,
        },
    ))?;
    print_retention_roots(response)
}

fn host_skill_install(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let record_path = required(parsed, "--record")?.to_owned();
    let canonical = std::fs::canonicalize(&record_path)?;
    let bytes = std::fs::read(&canonical)?;
    let record: HostSkillInstallRecord = serde_json::from_slice(&bytes)
        .map_err(|error| format!("host skill install record JSON is invalid: {error}"))?;
    record.validate()?;
    let content_bytes = std::fs::read(std::fs::canonicalize(required(parsed, "--content-file")?)?)?;
    if ContentHash::from_bytes(&content_bytes) != record.content_hash {
        return Err("host skill content file hash does not match the install record".into());
    }
    let license_bytes = std::fs::read(std::fs::canonicalize(required(parsed, "--license-file")?)?)?;
    let sbom_bytes = std::fs::read(std::fs::canonicalize(required(parsed, "--sbom-file")?)?)?;
    record
        .supply_chain
        .verify_files(&license_bytes, &sbom_bytes)?;
    println!("Host skill install record: {}", canonical.display());
    println!(
        "Skill: {}@{} hash={} license={} sbom={}",
        record.skill_id,
        record.version,
        record.content_hash.as_str(),
        record.supply_chain.license_identifier,
        record.supply_chain.sbom_hash.as_str()
    );
    println!("Verified skill content hash, license, and SBOM bytes");
    confirm(
        "Type CONFIRM to install this reviewed host skill record: ",
        "CONFIRM",
    )?;
    let response = client.request(&HostRequest::InstallHostSkill(InstallHostSkillRequest {
        skill: record,
    }))?;
    match response {
        HostResponse::HostSkill(Some(skill)) => {
            println!(
                "Host skill {}@{} lifecycle={} installed_at_ms={}",
                skill.skill_id,
                skill.version,
                skill.state.as_str(),
                skill.installed_at_ms
            );
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected host skill install response: {other:?}").into()),
    }
}

fn host_skill_state(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let skill_id = required(parsed, "--skill-id")?.to_owned();
    let version = required(parsed, "--version")?.to_owned();
    let state = match required(parsed, "--state")? {
        "enabled" => CapabilityPackLifecycleState::Enabled,
        "disabled" => CapabilityPackLifecycleState::Disabled,
        "uninstalled" => CapabilityPackLifecycleState::Uninstalled,
        other => return Err(format!("unsupported host skill state {other:?}").into()),
    };
    println!("Host skill: {skill_id}@{version}");
    println!("Target lifecycle state: {}", state.as_str());
    confirm(
        "Type CONFIRM to change this host skill lifecycle state: ",
        "CONFIRM",
    )?;
    let response = client.request(&HostRequest::SetHostSkillLifecycle(
        SetHostSkillLifecycleRequest {
            skill_id,
            version,
            state,
        },
    ))?;
    match response {
        HostResponse::HostSkill(Some(skill)) => {
            println!(
                "Host skill {}@{} lifecycle={} updated_at_ms={}",
                skill.skill_id,
                skill.version,
                skill.state.as_str(),
                skill.updated_at_ms
            );
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected host skill lifecycle response: {other:?}").into()),
    }
}

fn content_unprotect(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let target = parse_retention_target(parsed)?;
    let kind = parse_retention_kind(parsed)?;
    println!(
        "Remove retention root for {} {} ({:?})",
        target.kind_label(),
        target.target_id(),
        kind
    );
    confirm(
        "Type CONFIRM to remove this content retention root: ",
        "CONFIRM",
    )?;
    let response = client.request(&HostRequest::RemoveContentRetentionRoot(
        RemoveContentRetentionRootRequest { target, kind },
    ))?;
    print_retention_roots(response)
}

fn settings_show(client: &mut HostClient) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match client.request(&HostRequest::GetWorkspaceSettings)? {
        HostResponse::WorkspaceSettings(settings) => {
            println!("{}", serde_json::to_string_pretty(&settings)?);
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected settings response: {other:?}").into()),
    }
}

fn settings_set(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let path = std::fs::canonicalize(required(parsed, "--file")?)?;
    let bytes = std::fs::read(&path)?;
    let settings: WorkspaceSettings = serde_json::from_slice(&bytes)
        .map_err(|error| format!("workspace settings JSON is invalid: {error}"))?;
    settings.validate()?;
    println!("Workspace settings file: {}", path.display());
    println!(
        "Privacy: telemetry={} remote_providers={} background_analysis={}",
        settings.privacy.telemetry_enabled,
        settings.privacy.remote_providers_enabled,
        settings.privacy.background_analysis_enabled
    );
    println!(
        "Model: enabled={} endpoint={} model={}",
        settings.model_connection.enabled,
        settings.model_connection.endpoint.as_deref().unwrap_or("-"),
        settings.model_connection.model.as_deref().unwrap_or("-")
    );
    confirm("Type CONFIRM to update workspace settings: ", "CONFIRM")?;
    match client.request(&HostRequest::UpdateWorkspaceSettings(settings))? {
        HostResponse::WorkspaceSettings(saved) => {
            println!("{}", serde_json::to_string_pretty(&saved)?);
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected settings update response: {other:?}").into()),
    }
}

fn settings_diagnostics(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let output = required(parsed, "--output")?.to_owned();
    let settings = match client.request(&HostRequest::GetWorkspaceSettings)? {
        HostResponse::WorkspaceSettings(settings) => settings,
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            return Ok(ExitCode::FAILURE);
        }
        other => return Err(format!("unexpected settings diagnostics response: {other:?}").into()),
    };
    let entries = vec![
        "workspace settings validated".to_owned(),
        format!(
            "configured cache dir: {}",
            settings.paths.cache_dir.as_deref().unwrap_or("<unset>")
        ),
        format!(
            "configured model dir: {}",
            settings.paths.model_dir.as_deref().unwrap_or("<unset>")
        ),
        format!(
            "model connection configured: {}",
            settings.effective_model_connection_enabled()
        ),
        format!(
            "capability pack dirs: {}",
            settings.capability_pack_dirs.join(", ")
        ),
    ];
    let generated_at_ms = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())
        .map_err(|_| "system clock is out of range for diagnostic bundle")?;
    let bundle = DiagnosticBundle::new(settings, generated_at_ms, &entries, &[])?;
    std::fs::write(&output, serde_json::to_vec_pretty(&bundle)?)?;
    println!(
        "Diagnostic bundle written: {output} redacted_by_default={}",
        bundle.redacted_by_default
    );
    Ok(ExitCode::SUCCESS)
}

fn content_gc(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let preview_hash = ContentHash::new(required(parsed, "--preview")?)?;
    println!("GC preview hash: {}", preview_hash.as_str());
    confirm(
        "Type CONFIRM to execute content GC for this exact preview: ",
        "CONFIRM",
    )?;
    let response = client.request(&HostRequest::ExecuteContentGc(ExecuteContentGcRequest {
        preview_hash,
    }))?;
    match response {
        HostResponse::ContentGcExecuted(execution) => {
            println!("{}", serde_json::to_string_pretty(&execution)?);
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected content GC response: {other:?}").into()),
    }
}

fn advance_epoch(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let expected_epoch = required(parsed, "--expected")?.parse::<u64>()?;
    let next_epoch = expected_epoch
        .checked_add(1)
        .ok_or("policy epoch cannot advance beyond u64")?;
    println!("Advance policy epoch from {expected_epoch} to {next_epoch}");
    confirm(
        "Type CONFIRM to advance the policy epoch and invalidate older grants: ",
        "CONFIRM",
    )?;
    let response = client.request(&HostRequest::AdvancePolicyEpoch { expected_epoch })?;
    match response {
        HostResponse::PolicyEpoch(epoch) => {
            println!("Policy epoch: {epoch}");
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected policy epoch response: {other:?}").into()),
    }
}

fn acceptance_review(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let job_id = JobId::new(required(parsed, "--job")?)?;
    let actor = required(parsed, "--actor")?.to_owned();
    let decision = match required(parsed, "--decision")? {
        "accept" => ReviewDecision::Accept,
        "reject" => ReviewDecision::Reject,
        other => return Err(format!("unknown review decision {other:?}").into()),
    };
    let note = parsed.values.get("--note").cloned();
    confirm(
        "Type CONFIRM to record the acceptance review decision: ",
        "CONFIRM",
    )?;
    let response = client.request(&HostRequest::RecordAcceptanceReview(
        RecordAcceptanceReviewRequest {
            job_id,
            decision,
            actor,
            note,
        },
    ))?;
    match response {
        HostResponse::AcceptanceReport(Some(report)) => {
            println!("{}", serde_json::to_string_pretty(&report)?);
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected acceptance report response: {other:?}").into()),
    }
}

fn export_artifact(
    client: &mut HostClient,
    parsed: &Parsed,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let job_id = JobId::new(required(parsed, "--job")?)?;
    let artifact_id = ArtifactId::new(required(parsed, "--artifact")?)?;
    let target = required(parsed, "--target")?.to_owned();
    let actor = required(parsed, "--actor")?.to_owned();
    let overwrite = parsed.flag("--overwrite");
    println!(
        "Export accepted artifact {artifact_id} from job {job_id} to {target}{}",
        if overwrite {
            " (overwrite enabled)"
        } else {
            ""
        }
    );
    confirm(
        "Type CONFIRM to export this accepted artifact to an external path: ",
        "CONFIRM",
    )?;
    let response = client.request(&HostRequest::ExportArtifact(ExportArtifactRequest {
        job_id,
        artifact_id,
        target_path: target,
        overwrite,
        actor,
    }))?;
    match response {
        HostResponse::ExportReceipt(receipt) => {
            println!("{}", serde_json::to_string_pretty(&receipt)?);
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected export response: {other:?}").into()),
    }
}

fn probe_capabilities(client: &mut HostClient) -> Result<ExitCode, Box<dyn std::error::Error>> {
    confirm(
        "Type CONFIRM to probe registered capabilities and persist the authorized snapshot: ",
        "CONFIRM",
    )?;
    let response = client.request(&HostRequest::ProbeCapabilities)?;
    match response {
        HostResponse::CapabilityRegistry(snapshot) => {
            println!("{}", serde_json::to_string_pretty(&snapshot)?);
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected capability registry response: {other:?}").into()),
    }
}

fn print_retention_roots(response: HostResponse) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match response {
        HostResponse::ContentRetentionRoots(roots) => {
            println!("{}", serde_json::to_string_pretty(&roots)?);
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected retention root response: {other:?}").into()),
    }
}

fn parse_retention_target(parsed: &Parsed) -> Result<RetentionTarget, Box<dyn std::error::Error>> {
    let kind = required(parsed, "--target")?;
    let id = required(parsed, "--id")?;
    match kind {
        "asset" => Ok(RetentionTarget::Asset {
            asset_id: AssetId::new(id)?,
        }),
        "artifact" => Ok(RetentionTarget::Artifact {
            artifact_id: ArtifactId::new(id)?,
        }),
        other => Err(format!("unsupported retention target {other:?}").into()),
    }
}

fn parse_retention_kind(parsed: &Parsed) -> Result<RetentionRootKind, Box<dyn std::error::Error>> {
    match required(parsed, "--kind")? {
        "user-lock" => Ok(RetentionRootKind::UserLock),
        "delivered-artifact" => Ok(RetentionRootKind::DeliveredArtifact),
        other => Err(format!("unsupported retention root kind {other:?}").into()),
    }
}

fn print_grant(response: HostResponse) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match response {
        HostResponse::Grant(grant) => {
            println!("{}", serde_json::to_string_pretty(&grant)?);
            Ok(ExitCode::SUCCESS)
        }
        HostResponse::Error(error) => {
            eprintln!("autov-approve: {error}");
            Ok(ExitCode::FAILURE)
        }
        other => Err(format!("unexpected approval response: {other:?}").into()),
    }
}

fn confirm(prompt: &str, expected: &str) -> Result<(), Box<dyn std::error::Error>> {
    print!("{prompt}");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    let answer = line.trim();
    if answer == expected {
        Ok(())
    } else {
        Err("approval was not confirmed".into())
    }
}

fn required<'a>(parsed: &'a Parsed, flag: &str) -> Result<&'a str, Box<dyn std::error::Error>> {
    parsed
        .values
        .get(flag)
        .map(String::as_str)
        .ok_or_else(|| format!("missing required option {flag}").into())
}

fn parse_action(value: &str) -> Result<AuthorizationAction, Box<dyn std::error::Error>> {
    match value {
        "network" => Ok(AuthorizationAction::Network),
        "paid" => Ok(AuthorizationAction::Paid),
        "export" => Ok(AuthorizationAction::Export),
        "overwrite" => Ok(AuthorizationAction::Overwrite),
        "publish" => Ok(AuthorizationAction::Publish),
        "model_call" => Ok(AuthorizationAction::ModelCall),
        "irreversible" => Ok(AuthorizationAction::Irreversible),
        other => Err(format!("unsupported action {other:?}").into()),
    }
}

fn parse_purpose(value: &str) -> Result<SourceFetchPurpose, Box<dyn std::error::Error>> {
    match value {
        "import_for_editing" => Ok(SourceFetchPurpose::ImportForEditing),
        "archive" => Ok(SourceFetchPurpose::Archive),
        other => Err(format!("unsupported import purpose {other:?}").into()),
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

struct Parsed {
    command: Option<String>,
    values: BTreeMap<String, String>,
    flags: BTreeSet<String>,
    help: bool,
}

impl Parsed {
    fn flag(&self, name: &str) -> bool {
        self.flags.contains(name)
    }
}

fn parse(arguments: Vec<String>) -> Result<Parsed, Box<dyn std::error::Error>> {
    let mut parsed = Parsed {
        command: None,
        values: BTreeMap::new(),
        flags: BTreeSet::new(),
        help: false,
    };
    let mut index = 0;
    while index < arguments.len() {
        let argument = &arguments[index];
        if argument == "--help" || argument == "-h" {
            parsed.help = true;
            index += 1;
            continue;
        }
        if argument.starts_with("--") {
            if argument == "--overwrite" {
                parsed.flags.insert(argument.clone());
                index += 1;
                continue;
            }
            const VALUE_FLAGS: &[&str] = &[
                "--workspace",
                "--plan",
                "--grant-id",
                "--actor",
                "--action",
                "--uses",
                "--expires-at-ms",
                "--url",
                "--path",
                "--dataset-spec",
                "--project",
                "--id",
                "--target",
                "--kind",
                "--reason",
                "--preview",
                "--expected",
                "--job",
                "--decision",
                "--note",
                "--artifact",
                "--purpose",
                "--max-bytes",
                "--declarant",
                "--acquired-at-ms",
                "--review-ref",
                "--pack",
                "--version",
                "--state",
                "--record",
                "--skill-id",
                "--content-file",
                "--license-file",
                "--sbom-file",
                "--file",
                "--output",
            ];
            if !VALUE_FLAGS.contains(&argument.as_str()) {
                return Err(format!("unknown option {argument:?}").into());
            }
            let value = arguments
                .get(index + 1)
                .ok_or_else(|| format!("option {argument} requires a value"))?;
            if parsed
                .values
                .insert(argument.clone(), value.clone())
                .is_some()
            {
                return Err(format!("option {argument} was supplied more than once").into());
            }
            index += 2;
            continue;
        }
        if parsed.command.is_some() {
            return Err(format!("unexpected argument {argument:?}").into());
        }
        parsed.command = Some(argument.clone());
        index += 1;
    }
    Ok(parsed)
}

fn print_help() {
    println!(
        "autov-approve - trusted local approval/import CLI\n\
         \n\
         Global options:\n\
           --workspace <dir>       Workspace directory (default: AUTOV_WORKSPACE or cwd)\n\
         \n\
         Commands:\n\
           grant --plan <plan-id> --grant-id <id> --actor <actor> \\\n\
                 --action <network|paid|export> [--uses <n>] [--expires-at-ms <ms>]\n\
          import-url --url <http(s)-url> --purpose <import_for_editing|archive> \\\n\
                 --max-bytes <n> --declarant <name> [--acquired-at-ms <ms>]\n\
           import-file --path <file> --purpose <import_for_editing|archive> \\\n\
                 --max-bytes <n> --declarant <name> [--acquired-at-ms <ms>]\n\
                 [--dataset-spec <json>]\n\
           knowledge-register --path <knowledge-pack.json> [--project <project-id>] \\\n\
                 --declarant <name>\n\
           component-pack-register --path <component-pack.json> --review-ref <reference>\n\
           component-pack-state --pack <pack-id> --version <version> \\\n\
                 --state <enabled|disabled|uninstalled>\n\
           host-skill-install --record <skill-install-record.json> \\\n\
                 --content-file <skill-content> --license-file <license.txt> \\\n\
                 --sbom-file <sbom.json>\n\
           host-skill-state --skill-id <id> --version <version> \\\n\
                 --state <enabled|disabled|uninstalled>\n\
           settings-show\n\
           settings-set --file <workspace-settings.json>\n\
           settings-diagnostics --output <diagnostic-bundle.json>\n\
           pack-document-register --kind <template|brand|scenario-kit> \\\n\
                 --path <pack-document.json> --review-ref <reference>\n\
           knowledge-revoke --id <knowledge-id> [--project <project-id>]\n\
           content-protect --target <asset|artifact> --id <id> \\\n\
                 --kind <user-lock|delivered-artifact> --reason <reason> [--actor <actor>]\n\
           content-unprotect --target <asset|artifact> --id <id> \\\n\
                 --kind <user-lock|delivered-artifact>\n\
           content-gc --preview <preview-hash>\n\
           advance-epoch --expected <current-epoch>\n\
           acceptance-review --job <job-id> --actor <actor> \\\n\
                 --decision <accept|reject> [--note <text>]\n\
           export --job <job-id> --artifact <artifact-id> --target <absolute-path> \\\n\
                 --actor <actor> [--overwrite]\n\
           probe-capabilities\n\
           revoke --grant-id <id>\n\
         \n\
         Approval/import mutations are accepted only from this executable and only\n\
         after interactive confirmation."
    );
}

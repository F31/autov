//! Content retention roots and garbage-collection planning.
//!
//! GC is deliberately conservative: originals, active jobs, unexpired plans,
//! historical revisions, retention roots and delivered representations are
//! roots. Only artifacts/blobs outside that root set become candidates, and an
//! execution must match a freshly recomputed preview hash.

use crate::content_refs::{command_asset_refs, composition_asset_refs};
use crate::transaction::within_transaction;
use autov_contracts::canonical::canonical_hash;
use autov_contracts::composition::Composition;
use autov_contracts::content::{
    ContentGcBlobFailure, ContentGcExecution, ContentGcPreview, ContentHash, ContentRetentionRoot,
    RepresentationKind, RetentionRootKind, RetentionTarget, StoredBlob,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::ArtifactId;
use autov_contracts::plan::{InputRef, NodeParameters, PlanBody, PlanEnvelope};
use autov_contracts::ports::{BlobStore, Repositories, UnitOfWork};
use autov_contracts::project::Revision;
use autov_contracts::proposal::ProposalDisposition;
use serde::Serialize;
use std::collections::BTreeSet;

struct GcSelection {
    preview: ContentGcPreview,
    candidate_representation_ids: Vec<String>,
    candidate_blobs: Vec<StoredBlob>,
}

#[derive(Serialize)]
struct GcPreviewDigest<'a> {
    candidate_artifact_ids: Vec<&'a str>,
    candidate_artifact_hashes: Vec<&'a str>,
    candidate_representation_ids: &'a [String],
    candidate_blob_hashes: Vec<&'a str>,
}

pub fn add_retention_root(
    uow: &mut dyn UnitOfWork,
    target: &RetentionTarget,
    kind: RetentionRootKind,
    reason: &str,
    actor: &str,
    now_ms: i64,
) -> CoreResult<Vec<ContentRetentionRoot>> {
    let root = ContentRetentionRoot {
        target: target.clone(),
        kind,
        reason: reason.to_owned(),
        created_by: actor.to_owned(),
        created_at_ms: now_ms,
    };
    root.validate()?;
    within_transaction(uow, |repositories| {
        match target {
            RetentionTarget::Asset { asset_id } => {
                if repositories.content().get_asset(asset_id)?.is_none() {
                    return Err(CoreError::not_found(format!(
                        "asset {asset_id} was not found"
                    )));
                }
            }
            RetentionTarget::Artifact { artifact_id } => {
                if repositories.content().get_artifact(artifact_id)?.is_none() {
                    return Err(CoreError::not_found(format!(
                        "artifact {artifact_id} was not found"
                    )));
                }
            }
        }
        if repositories
            .content()
            .get_retention_root(target, kind)?
            .is_none()
        {
            repositories.content().insert_retention_root(&root)?;
        }
        repositories.content().list_retention_roots()
    })
}

pub fn remove_retention_root(
    uow: &mut dyn UnitOfWork,
    target: &RetentionTarget,
    kind: RetentionRootKind,
) -> CoreResult<Vec<ContentRetentionRoot>> {
    within_transaction(uow, |repositories| {
        if !repositories.content().delete_retention_root(target, kind)? {
            return Err(CoreError::not_found(format!(
                "retention root for {} {} was not found",
                target.kind_label(),
                target.target_id()
            )));
        }
        repositories.content().list_retention_roots()
    })
}

pub fn list_retention_roots(uow: &mut dyn UnitOfWork) -> CoreResult<Vec<ContentRetentionRoot>> {
    within_transaction(uow, |repositories| {
        repositories.content().list_retention_roots()
    })
}

pub fn preview_content_gc(
    uow: &mut dyn UnitOfWork,
    blobs: &dyn BlobStore,
    now_ms: i64,
) -> CoreResult<ContentGcPreview> {
    within_transaction(uow, |repositories| {
        select_gc(repositories, blobs, now_ms).map(|selection| selection.preview)
    })
}

pub fn execute_content_gc(
    uow: &mut dyn UnitOfWork,
    blobs: &mut dyn BlobStore,
    expected_preview_hash: &ContentHash,
    now_ms: i64,
) -> CoreResult<ContentGcExecution> {
    let (selection, artifacts_removed, representations_removed) =
        within_transaction(uow, |repositories| {
            let selection = select_gc(repositories, blobs, now_ms)?;
            if &selection.preview.preview_hash != expected_preview_hash {
                return Err(CoreError::validation(
                    "content GC preview is stale; regenerate the preview before executing",
                )
                .with_stage("core.retention"));
            }
            let mut representations_removed = 0_u64;
            for representation_id in &selection.candidate_representation_ids {
                if !repositories
                    .content()
                    .delete_representation(representation_id)?
                {
                    return Err(CoreError::new(
                        ErrorCode::Database,
                        format!(
                            "candidate representation {representation_id} disappeared during GC"
                        ),
                    )
                    .with_stage("core.retention"));
                }
                representations_removed = representations_removed.saturating_add(1);
            }
            let mut artifacts_removed = 0_u64;
            for artifact in &selection.preview.candidate_artifacts {
                if !repositories
                    .content()
                    .delete_artifact(&artifact.artifact_id)?
                {
                    return Err(CoreError::new(
                        ErrorCode::Database,
                        format!(
                            "candidate artifact {} disappeared during GC",
                            artifact.artifact_id
                        ),
                    )
                    .with_stage("core.retention"));
                }
                artifacts_removed = artifacts_removed.saturating_add(1);
            }
            Ok((selection, artifacts_removed, representations_removed))
        })?;

    let mut blobs_removed = 0_u64;
    let mut blobs_already_absent = 0_u64;
    let mut failed_blobs = Vec::new();
    for blob in &selection.candidate_blobs {
        match blobs.delete_blob(&blob.content_hash) {
            Ok(true) => blobs_removed = blobs_removed.saturating_add(1),
            Ok(false) => blobs_already_absent = blobs_already_absent.saturating_add(1),
            Err(error) => failed_blobs.push(ContentGcBlobFailure {
                content_hash: blob.content_hash.clone(),
                message: error.to_string(),
            }),
        }
    }
    Ok(ContentGcExecution {
        preview_hash: expected_preview_hash.clone(),
        artifacts_removed,
        representations_removed,
        blobs_removed,
        blobs_already_absent,
        failed_blobs,
    })
}

fn select_gc(
    repositories: &mut dyn Repositories,
    blobs: &dyn BlobStore,
    now_ms: i64,
) -> CoreResult<GcSelection> {
    let assets = repositories.content().list_assets()?;
    let artifacts = repositories.content().list_artifacts()?;
    let representations = repositories.content().list_all_representations()?;
    let retention_roots = repositories.content().list_retention_roots()?;
    let revisions = repositories.revisions().list_revisions()?;
    let plans = repositories.plans().list_plans()?;
    let jobs = repositories.jobs().list_jobs()?;

    let mut root_hashes = BTreeSet::new();
    for asset in &assets {
        root_hashes.insert(asset.content_hash.clone());
    }
    // Project asset references are roots independently of the conservative
    // all-assets policy, so removing one project's reference never releases a
    // version still held by another project.
    for reference in repositories.content().list_all_asset_references()? {
        root_hashes.insert(reference.content_hash);
    }
    for representation in &representations {
        if representation.artifact_id.is_none()
            || matches!(
                representation.representation_kind,
                RepresentationKind::Original
                    | RepresentationKind::Mezzanine
                    | RepresentationKind::Delivery
            )
        {
            root_hashes.insert(representation.content_hash.clone());
        }
    }
    // Retained project history is a root: this includes revisions referenced by
    // named versions and revisions belonging to archived or recycled projects.
    for revision in &revisions {
        collect_revision_hashes(revision, &mut root_hashes);
    }
    for plan in &plans {
        if plan
            .contract
            .expiry_ms
            .is_none_or(|expiry_ms| expiry_ms > now_ms)
        {
            collect_plan_hashes(plan, &mut root_hashes);
        }
    }
    for job in &jobs {
        if job.state.is_terminal() {
            continue;
        }
        let plan = plans
            .iter()
            .find(|plan| plan.plan_id == job.plan_id)
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "active job {} references missing plan {}",
                    job.job_id, job.plan_id
                ))
            })?;
        collect_plan_hashes(plan, &mut root_hashes);
        for attempt in repositories.jobs().list_attempts_for_job(&job.job_id)? {
            for result in attempt.result_refs {
                root_hashes.insert(result.content_hash);
            }
        }
    }

    let drafts = repositories.projects().list_all_editing_drafts()?;
    let pending_proposals = repositories
        .projects()
        .list_all_proposals(Some(ProposalDisposition::Pending))?;
    let acceptance_reports = repositories.delivery().list_acceptance_reports()?;
    let export_receipts = repositories.delivery().list_all_export_receipts()?;
    let mut protected_asset_ids = BTreeSet::new();
    let mut protected_hashes = BTreeSet::new();
    for draft in &drafts {
        for asset in &draft.asset_refs {
            protected_asset_ids.insert(asset.asset_id.clone());
            protected_hashes.insert(asset.content_hash.clone());
        }
    }
    for proposal in &pending_proposals {
        for asset in command_asset_refs(&proposal.commands) {
            protected_asset_ids.insert(asset.asset_id);
            protected_hashes.insert(asset.content_hash);
        }
    }
    for content_hash in protected_hashes {
        root_hashes.insert(content_hash);
    }
    for representation in &representations {
        if protected_asset_ids.contains(&representation.asset_id) {
            root_hashes.insert(representation.content_hash.clone());
        }
    }
    for report in &acceptance_reports {
        for output in &report.required_outputs {
            for artifact in &output.artifacts {
                root_hashes.insert(artifact.content_hash.clone());
            }
        }
        for evidence in &report.evidence_refs {
            root_hashes.insert(evidence.clone());
        }
    }
    for receipt in &export_receipts {
        root_hashes.insert(receipt.content_hash.clone());
    }

    for root in &retention_roots {
        match &root.target {
            RetentionTarget::Asset { asset_id } => {
                if let Some(asset) = assets.iter().find(|asset| &asset.asset_id == asset_id) {
                    root_hashes.insert(asset.content_hash.clone());
                    for representation in &representations {
                        if &representation.asset_id == asset_id {
                            root_hashes.insert(representation.content_hash.clone());
                        }
                    }
                }
            }
            RetentionTarget::Artifact { artifact_id } => {
                if let Some(artifact) = artifacts
                    .iter()
                    .find(|artifact| &artifact.artifact_id == artifact_id)
                {
                    root_hashes.insert(artifact.content_hash.clone());
                }
            }
        }
    }

    let mut candidate_artifacts = artifacts
        .iter()
        .filter(|artifact| !root_hashes.contains(&artifact.content_hash))
        .cloned()
        .collect::<Vec<_>>();
    candidate_artifacts.sort_by(|left, right| left.artifact_id.cmp(&right.artifact_id));
    let candidate_artifact_ids = candidate_artifacts
        .iter()
        .map(|artifact| artifact.artifact_id.clone())
        .collect::<BTreeSet<ArtifactId>>();

    let mut candidate_representation_ids = representations
        .iter()
        .filter(|representation| {
            representation
                .artifact_id
                .as_ref()
                .is_some_and(|artifact_id| candidate_artifact_ids.contains(artifact_id))
        })
        .map(|representation| representation.representation_id.clone())
        .collect::<Vec<_>>();
    candidate_representation_ids.sort();

    let mut retained_hashes = root_hashes.clone();
    for representation in &representations {
        if !representation
            .artifact_id
            .as_ref()
            .is_some_and(|artifact_id| candidate_artifact_ids.contains(artifact_id))
        {
            retained_hashes.insert(representation.content_hash.clone());
        }
    }
    for artifact in &artifacts {
        if !candidate_artifact_ids.contains(&artifact.artifact_id) {
            retained_hashes.insert(artifact.content_hash.clone());
        }
    }
    let candidate_blobs = blobs
        .list_blobs()?
        .into_iter()
        .filter(|blob| !retained_hashes.contains(&blob.content_hash))
        .collect::<Vec<_>>();

    let digest = GcPreviewDigest {
        candidate_artifact_ids: candidate_artifacts
            .iter()
            .map(|artifact| artifact.artifact_id.as_str())
            .collect(),
        candidate_artifact_hashes: candidate_artifacts
            .iter()
            .map(|artifact| artifact.content_hash.as_str())
            .collect(),
        candidate_representation_ids: &candidate_representation_ids,
        candidate_blob_hashes: candidate_blobs
            .iter()
            .map(|blob| blob.content_hash.as_str())
            .collect(),
    };
    let digest = canonical_hash(&digest).map_err(|error| {
        CoreError::new(
            ErrorCode::Internal,
            format!("could not hash the content GC preview: {error}"),
        )
        .with_stage("core.retention")
    })?;
    let preview_hash = ContentHash::new(digest).map_err(|error| {
        CoreError::new(
            ErrorCode::Internal,
            format!("could not normalize the content GC preview hash: {error}"),
        )
        .with_stage("core.retention")
    })?;
    let preview = ContentGcPreview {
        generated_at_ms: now_ms,
        preview_hash,
        root_hashes: root_hashes.into_iter().collect(),
        candidate_artifacts,
        candidate_representations: candidate_representation_ids.clone(),
        candidate_blobs: candidate_blobs.clone(),
    };
    Ok(GcSelection {
        preview,
        candidate_representation_ids,
        candidate_blobs,
    })
}

fn collect_revision_hashes(revision: &Revision, roots: &mut BTreeSet<ContentHash>) {
    collect_composition_hashes(&revision.composition, roots);
    for artifact in &revision.adopted_artifacts {
        roots.insert(artifact.content_hash.clone());
    }
}

fn collect_plan_hashes(plan: &PlanEnvelope, roots: &mut BTreeSet<ContentHash>) {
    for hash in plan.contract.input_asset_hashes.values() {
        roots.insert(hash.clone());
    }
    match &plan.contract.body {
        PlanBody::Operation(spec) => collect_input_ref_hashes(&spec.input_refs, roots),
        PlanBody::Preparation(spec) => collect_input_ref_hashes(&spec.input_refs, roots),
        PlanBody::Production(_) => {}
    }
    for node in &plan.contract.graph.nodes {
        match &node.parameters {
            NodeParameters::RenderScene2D { spec } => {
                collect_composition_hashes(&spec.composition, roots);
                for font in &spec.fonts {
                    roots.insert(font.sha256.clone());
                }
            }
            NodeParameters::MediaProbe { request } => {
                roots.insert(request.source.content_hash.clone());
            }
            NodeParameters::LocalImport { request } => {
                roots.insert(request.source.content_hash.clone());
            }
            NodeParameters::MediaOp { request } => {
                for source in request.input_sources() {
                    roots.insert(source.content_hash.clone());
                }
            }
            NodeParameters::MediaCompose { .. } | NodeParameters::SourceFetch { .. } => {}
        }
    }
}

fn collect_input_ref_hashes(input_refs: &[InputRef], roots: &mut BTreeSet<ContentHash>) {
    for input_ref in input_refs {
        match input_ref {
            InputRef::File(source) => {
                roots.insert(source.content_hash.clone());
            }
            InputRef::DirectUrl { .. } => {}
            InputRef::Asset(asset) => {
                roots.insert(asset.content_hash.clone());
            }
            InputRef::Artifact(artifact) => {
                roots.insert(artifact.content_hash.clone());
            }
            InputRef::Font(font) => {
                roots.insert(font.sha256.clone());
            }
        }
    }
}

fn collect_composition_hashes(composition: &Composition, roots: &mut BTreeSet<ContentHash>) {
    for asset in composition_asset_refs(composition) {
        roots.insert(asset.content_hash);
    }
}

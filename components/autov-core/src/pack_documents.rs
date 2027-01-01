//! Trusted registration and lookup of non-component pack documents.

use crate::ids::revision_id_for;
use crate::project::{ensure_project_writable, record_content_usage};
use crate::transaction::within_transaction;
use autov_contracts::brand_pack::BrandPackManifest;
use autov_contracts::canonical::canonical_hash;
use autov_contracts::content::{ContentHash, KnowledgeStatus};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{PackId, ProjectId, RevisionId};
use autov_contracts::pack_document::{
    PackDocumentKind, PackDocumentPin, RegisteredPackDocument, UpgradePackRequest,
    UpgradePackResult,
};
use autov_contracts::pack_lifecycle::CapabilityPackLifecycleState;
use autov_contracts::ports::{StoredIdempotency, UnitOfWork};
use autov_contracts::project::{validate_idempotency_key, Revision};
use autov_contracts::recipe::RecipeManifest;
use autov_contracts::scenario_kit::ScenarioKitManifest;
use autov_contracts::template_pack::TemplatePackManifest;
use serde::Serialize;

#[derive(Serialize)]
struct UpgradePackDigest<'a> {
    project_id: &'a ProjectId,
    actor: &'a str,
    base_revision_id: &'a RevisionId,
    kind: PackDocumentKind,
    pack_id: &'a PackId,
    to_version: &'a str,
}

pub fn register_template_pack(
    uow: &mut dyn UnitOfWork,
    manifest: &TemplatePackManifest,
    review_ref: &str,
    now_ms: i64,
) -> CoreResult<RegisteredPackDocument> {
    register_pack_document(
        uow,
        RegisteredPackDocument::new_template(manifest, review_ref, now_ms)?,
    )
}

pub fn register_brand_pack(
    uow: &mut dyn UnitOfWork,
    manifest: &BrandPackManifest,
    review_ref: &str,
    now_ms: i64,
) -> CoreResult<RegisteredPackDocument> {
    register_pack_document(
        uow,
        RegisteredPackDocument::new_brand(manifest, review_ref, now_ms)?,
    )
}

pub fn register_scenario_kit(
    uow: &mut dyn UnitOfWork,
    manifest: &ScenarioKitManifest,
    review_ref: &str,
    now_ms: i64,
) -> CoreResult<RegisteredPackDocument> {
    register_pack_document(
        uow,
        RegisteredPackDocument::new_scenario_kit(manifest, review_ref, now_ms)?,
    )
}

/// Registers a ready ScenarioKit after proving every referenced template,
/// component, recipe, skill and reviewed knowledge/check entry exists and every
/// example asset matches registered content with granted use rights.
pub fn register_ready_scenario_kit(
    uow: &mut dyn UnitOfWork,
    manifest: &ScenarioKitManifest,
    review_ref: &str,
    now_ms: i64,
) -> CoreResult<RegisteredPackDocument> {
    validate_scenario_kit_references(uow, manifest)?;
    validate_scenario_kit_example_assets(uow, manifest)?;
    register_scenario_kit(uow, manifest, review_ref, now_ms)
}

pub fn register_recipe(
    uow: &mut dyn UnitOfWork,
    manifest: &RecipeManifest,
    review_ref: &str,
    now_ms: i64,
) -> CoreResult<RegisteredPackDocument> {
    register_pack_document(
        uow,
        RegisteredPackDocument::new_recipe(manifest, review_ref, now_ms)?,
    )
}

pub fn validate_scenario_kit_example_assets(
    uow: &mut dyn UnitOfWork,
    kit: &ScenarioKitManifest,
) -> CoreResult<()> {
    kit.validate_readiness()?;
    within_transaction(uow, |repositories| {
        for example in &kit.examples {
            let asset = repositories
                .content()
                .get_asset(&example.asset_id)?
                .ok_or_else(|| {
                    CoreError::not_found(format!(
                        "scenario kit example asset {} was not found",
                        example.asset_id
                    ))
                })?;
            if asset.content_hash != example.content_hash {
                return Err(CoreError::validation(format!(
                    "scenario kit example asset {} hash does not match",
                    example.asset_id
                )));
            }
            if !asset.rights.status.is_granted() || !asset.rights.use_right.is_granted() {
                return Err(CoreError::validation(format!(
                    "scenario kit example asset {} rights are not granted for use",
                    example.asset_id
                )));
            }
        }
        Ok(())
    })
}

pub fn validate_scenario_kit_references(
    uow: &mut dyn UnitOfWork,
    kit: &ScenarioKitManifest,
) -> CoreResult<()> {
    kit.validate_readiness()?;
    within_transaction(uow, |repositories| {
        for template in &kit.templates {
            if repositories
                .content()
                .get_pack_document(
                    PackDocumentKind::Template,
                    &template.pack_id,
                    &template.version,
                )?
                .is_none()
            {
                return Err(CoreError::not_found(format!(
                    "scenario kit template pack {}@{} was not found",
                    template.pack_id, template.version
                )));
            }
        }
        for component in &kit.components {
            let pack = repositories
                .content()
                .get_component_pack(&component.pack_id, &component.version)?
                .ok_or_else(|| {
                    CoreError::not_found(format!(
                        "scenario kit component pack {}@{} was not found",
                        component.pack_id, component.version
                    ))
                })?;
            if pack.lifecycle_state != CapabilityPackLifecycleState::Enabled {
                return Err(CoreError::validation(format!(
                    "scenario kit component pack {}@{} is not enabled",
                    component.pack_id, component.version
                )));
            }
        }
        for skill in &kit.skills {
            let record = repositories
                .content()
                .get_host_skill(&skill.skill_id, &skill.version)?
                .ok_or_else(|| {
                    CoreError::not_found(format!(
                        "scenario kit host skill {}@{} was not found",
                        skill.skill_id, skill.version
                    ))
                })?;
            if record.state != CapabilityPackLifecycleState::Enabled {
                return Err(CoreError::validation(format!(
                    "scenario kit host skill {}@{} is not enabled",
                    skill.skill_id, skill.version
                )));
            }
        }
        for recipe in &kit.recipes {
            let recipe_id = PackId::new(&recipe.recipe_id)?;
            if repositories
                .content()
                .get_pack_document(PackDocumentKind::Recipe, &recipe_id, &recipe.version)?
                .is_none()
            {
                return Err(CoreError::not_found(format!(
                    "scenario kit recipe {}@{} was not found",
                    recipe.recipe_id, recipe.version
                )));
            }
        }
        for knowledge_id in kit.knowledge_refs.iter().chain(kit.review_rule_refs.iter()) {
            let entry = repositories
                .content()
                .get_knowledge_entry(knowledge_id)?
                .ok_or_else(|| {
                    CoreError::not_found(format!(
                        "scenario kit knowledge/review entry {} was not found",
                        knowledge_id
                    ))
                })?;
            if entry.status != KnowledgeStatus::Reviewed {
                return Err(CoreError::validation(format!(
                    "scenario kit knowledge/review entry {} is not reviewed",
                    knowledge_id
                )));
            }
        }
        Ok(())
    })
}

pub fn register_pack_document(
    uow: &mut dyn UnitOfWork,
    document: RegisteredPackDocument,
) -> CoreResult<RegisteredPackDocument> {
    document.validate()?;
    let kind = document.kind;
    let pack_id = document.pack_id.clone();
    let version = document.version.clone();
    let content_hash = document.content_hash.clone();
    let mut registered = None;
    within_transaction(uow, |repositories| {
        if let Some(existing) = repositories
            .content()
            .get_pack_document(kind, &pack_id, &version)?
        {
            if existing.content_hash != content_hash {
                return Err(CoreError::new(
                    ErrorCode::AlreadyExists,
                    format!(
                        "{} pack {pack_id}@{version} is already registered with different content",
                        kind.as_str()
                    ),
                )
                .with_stage("pack.document")
                .with_details(serde_json::json!({
                    "reason": "pack_version_conflict",
                    "kind": kind.as_str(),
                    "pack_id": pack_id.as_str(),
                    "version": version,
                })));
            }
            registered = Some(existing);
            return Ok(());
        }
        repositories.content().insert_pack_document(&document)?;
        registered = Some(document.clone());
        Ok(())
    })?;
    registered.ok_or_else(|| {
        CoreError::new(
            ErrorCode::Internal,
            "pack document registration produced no record",
        )
    })
}

pub fn get_pack_document(
    uow: &mut dyn UnitOfWork,
    kind: PackDocumentKind,
    pack_id: &PackId,
    version: &str,
) -> CoreResult<Option<RegisteredPackDocument>> {
    within_transaction(uow, |repositories| {
        repositories
            .content()
            .get_pack_document(kind, pack_id, version)
    })
}

pub fn list_pack_documents(
    uow: &mut dyn UnitOfWork,
    kind: PackDocumentKind,
) -> CoreResult<Vec<RegisteredPackDocument>> {
    within_transaction(uow, |repositories| {
        repositories.content().list_pack_documents(kind)
    })
}

fn find_pin(
    pins: &[PackDocumentPin],
    kind: PackDocumentKind,
    pack_id: &PackId,
) -> Option<PackDocumentPin> {
    pins.iter()
        .find(|pin| pin.kind == kind && &pin.pack_id == pack_id)
        .cloned()
}

pub fn upgrade_pack_document(
    uow: &mut dyn UnitOfWork,
    request: &UpgradePackRequest,
    now_ms: i64,
) -> CoreResult<UpgradePackResult> {
    validate_idempotency_key(&request.idempotency_key)?;
    if request.actor.trim().is_empty() {
        return Err(CoreError::validation(
            "pack document upgrade actor must not be empty",
        ));
    }
    if request.to_version.trim().is_empty() {
        return Err(CoreError::validation(
            "pack document upgrade target version must not be empty",
        ));
    }
    let digest = ContentHash::new(canonical_hash(&UpgradePackDigest {
        project_id: &request.project_id,
        actor: &request.actor,
        base_revision_id: &request.base_revision_id,
        kind: request.kind,
        pack_id: &request.pack_id,
        to_version: &request.to_version,
    })?)?;
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("project {} not found", request.project_id))
            })?;
        if let Some(record) = repositories.idempotency().get(
            &request.project_id,
            &request.actor,
            &request.idempotency_key,
        )? {
            if record.request_digest != digest {
                return Err(CoreError::idempotency_conflict(
                    "idempotency key was reused with different pack upgrade parameters",
                ));
            }
            let revision = repositories
                .revisions()
                .get_revision(&record.revision_id)?
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::Internal,
                        "idempotency record references a missing revision",
                    )
                })?;
            let new_pin = find_pin(&revision.pack_document_pins, request.kind, &request.pack_id)
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::Internal,
                        "upgraded revision is missing the requested pack pin",
                    )
                })?;
            let previous_pin = repositories
                .revisions()
                .get_revision(&request.base_revision_id)?
                .and_then(|base| {
                    find_pin(&base.pack_document_pins, request.kind, &request.pack_id)
                });
            return Ok(UpgradePackResult {
                project_id: request.project_id.clone(),
                revision_id: record.revision_id,
                revision_number: revision.revision_number,
                parent_revision_id: request.base_revision_id.clone(),
                command_digest: digest,
                previous_pin,
                new_pin,
            });
        }
        ensure_project_writable(&project)?;
        if project.head_revision_id != request.base_revision_id {
            return Err(CoreError::revision_conflict(format!(
                "base revision {} is not project head {}",
                request.base_revision_id, project.head_revision_id
            )));
        }
        let base_revision = repositories
            .revisions()
            .get_revision(&request.base_revision_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "base revision {} not found",
                    request.base_revision_id
                ))
            })?;
        if base_revision.project_id != request.project_id {
            return Err(CoreError::validation(
                "base revision belongs to a different project",
            ));
        }
        let previous_pin = find_pin(
            &base_revision.pack_document_pins,
            request.kind,
            &request.pack_id,
        );
        if let Some(previous) = &previous_pin {
            let previous_document = repositories
                .content()
                .get_pack_document(request.kind, &request.pack_id, &previous.version)?
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::MissingInput,
                        "the current revision pins a pack document that is missing",
                    )
                })?;
            if !previous.matches(&previous_document) {
                return Err(CoreError::validation(
                    "the current revision pin does not match the stored pack document",
                ));
            }
        }
        let target_document = repositories
            .content()
            .get_pack_document(request.kind, &request.pack_id, &request.to_version)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "{} pack {}@{} was not found",
                    request.kind.as_str(),
                    request.pack_id,
                    request.to_version
                ))
            })?;
        target_document.validate()?;
        let new_pin = target_document.pin();
        let mut pins = base_revision.pack_document_pins.clone();
        pins.retain(|pin| pin.kind != request.kind || pin.pack_id != request.pack_id);
        pins.push(new_pin.clone());
        pins.sort_by(|left, right| {
            (left.kind, left.pack_id.as_str()).cmp(&(right.kind, right.pack_id.as_str()))
        });
        let new_revision_number = base_revision.revision_number.saturating_add(1);
        let new_revision_id = revision_id_for(&request.project_id, new_revision_number)?;
        let new_revision = Revision {
            revision_id: new_revision_id.clone(),
            project_id: request.project_id.clone(),
            revision_number: new_revision_number,
            parent_revision_id: Some(request.base_revision_id.clone()),
            composition: base_revision.composition.clone(),
            adopted_artifacts: base_revision.adopted_artifacts.clone(),
            command_digest: Some(digest.clone()),
            idempotency_key: Some(request.idempotency_key.clone()),
            pack_document_pins: pins,
            created_at_ms: now_ms,
            actor: request.actor.clone(),
        };
        repositories.revisions().insert_revision(&new_revision)?;
        record_content_usage(
            repositories,
            &base_revision.composition,
            &new_revision.composition,
            &request.project_id,
            &new_revision_id,
            now_ms,
        )?;
        let updated = repositories.projects().update_head_cas(
            &request.project_id,
            &request.base_revision_id,
            project.aggregate_version,
            &new_revision_id,
            new_revision_number,
            now_ms,
        )?;
        if !updated {
            return Err(CoreError::revision_conflict(
                "project head changed during pack document upgrade",
            ));
        }
        repositories.idempotency().insert(&StoredIdempotency {
            project_id: request.project_id.clone(),
            actor: request.actor.clone(),
            idempotency_key: request.idempotency_key.clone(),
            request_digest: digest.clone(),
            revision_id: new_revision_id.clone(),
            created_at_ms: now_ms,
        })?;
        Ok(UpgradePackResult {
            project_id: request.project_id.clone(),
            revision_id: new_revision_id,
            revision_number: new_revision_number,
            parent_revision_id: request.base_revision_id.clone(),
            command_digest: digest,
            previous_pin,
            new_pin,
        })
    })
}

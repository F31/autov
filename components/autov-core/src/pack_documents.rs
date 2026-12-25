//! Trusted registration and lookup of non-component pack documents.

use crate::transaction::within_transaction;
use autov_contracts::brand_pack::BrandPackManifest;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::PackId;
use autov_contracts::pack_document::{PackDocumentKind, RegisteredPackDocument};
use autov_contracts::ports::UnitOfWork;
use autov_contracts::scenario_kit::ScenarioKitManifest;
use autov_contracts::template_pack::TemplatePackManifest;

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
        if let Some(existing) =
            repositories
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

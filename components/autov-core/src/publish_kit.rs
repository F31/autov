use autov_contracts::content::ContentHash;
use autov_contracts::delivery::AcceptanceReport;
use autov_contracts::delivery_profile::{DeliveryRevision, SubtitlePolicy};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::publish_kit::{
    plan_metadata_update, PublishFile, PublishItemRole, PublishItemState, PublishKitManifest,
    PublishMetadata, PublishMetadataUpdatePlan, PublishProvenance, PUBLISH_KIT_SCHEMA_VERSION,
};
use std::path::Path;

pub struct PublishKitWriteRequest<'a> {
    pub delivery_revision: &'a DeliveryRevision,
    pub metadata: &'a PublishMetadata,
    pub provenance: &'a PublishProvenance,
    pub acceptance: &'a AcceptanceReport,
    pub video: &'a [u8],
    pub subtitle: Option<&'a [u8]>,
    pub cover: Option<&'a [u8]>,
    pub kit_version: u32,
    pub generated_at_ms: i64,
}

pub fn write_publish_kit(
    output_root: &Path,
    request: &PublishKitWriteRequest<'_>,
) -> CoreResult<PublishKitManifest> {
    request.delivery_revision.validate()?;
    request.metadata.validate()?;
    request.provenance.validate()?;
    request.acceptance.validate()?;
    if request.kit_version == 0 || request.generated_at_ms <= 0 {
        return Err(CoreError::validation(
            "publish kit requires positive version and generated time",
        ));
    }
    if request.provenance.project_id != request.delivery_revision.project_id
        || request.provenance.revision_id != request.delivery_revision.revision_id
        || request.provenance.delivery_revision_id != request.delivery_revision.delivery_revision_id
        || request.provenance.profile_id != request.delivery_revision.profile_id
        || request.provenance.profile_version != request.delivery_revision.profile_version
        || request.provenance.profile_hash != request.delivery_revision.profile_hash
    {
        return Err(CoreError::validation(
            "publish provenance does not match the delivery revision",
        ));
    }
    if request.video.is_empty() {
        return Err(CoreError::validation(
            "publish kit video bytes must not be empty",
        ));
    }
    let version_dir = output_root.join(format!("v{:04}", request.kit_version));
    if version_dir.exists() {
        return Err(CoreError::new(
            ErrorCode::AlreadyExists,
            "publish kit version directory already exists",
        ));
    }
    std::fs::create_dir_all(output_root).map_err(io_error)?;
    let temp_dir = output_root.join(format!(
        ".publish-kit-tmp-{}-{}",
        request.kit_version, request.generated_at_ms
    ));
    if temp_dir.exists() {
        return Err(CoreError::new(
            ErrorCode::AlreadyExists,
            "publish kit temp directory already exists",
        ));
    }
    std::fs::create_dir_all(&temp_dir).map_err(io_error)?;
    let result = (|| -> CoreResult<PublishKitManifest> {
        let mut items = Vec::new();
        let video = write_present(
            &temp_dir,
            PublishItemRole::Video,
            "video.mp4",
            request.video,
        )?;
        items.push(PublishItemState::Present(video));
        match (request.delivery_revision.subtitle_policy, request.subtitle) {
            (SubtitlePolicy::Required, Some(bytes)) => {
                if bytes.len() < 4 {
                    return Err(CoreError::validation(
                        "required subtitle bytes must not be an empty placeholder",
                    ));
                }
                items.push(PublishItemState::Present(write_present(
                    &temp_dir,
                    PublishItemRole::Subtitle,
                    "subtitles.srt",
                    bytes,
                )?));
            }
            (SubtitlePolicy::Required, None) => {
                return Err(CoreError::validation(
                    "required subtitle bytes were not supplied",
                ))
            }
            (SubtitlePolicy::NotApplicable, Some(_)) => {
                return Err(CoreError::validation(
                    "not-applicable subtitles must not supply subtitle bytes",
                ))
            }
            (SubtitlePolicy::NotApplicable, None) => {
                items.push(PublishItemState::NotApplicable {
                    role: PublishItemRole::Subtitle,
                    reason: "delivery profile does not require subtitles".to_owned(),
                });
            }
        }
        match (request.delivery_revision.cover_required, request.cover) {
            (true, Some(bytes)) if !bytes.is_empty() => {
                items.push(PublishItemState::Present(write_present(
                    &temp_dir,
                    PublishItemRole::Cover,
                    "cover.png",
                    bytes,
                )?));
            }
            (true, _) => {
                return Err(CoreError::validation(
                    "required cover bytes were not supplied",
                ))
            }
            (false, Some(bytes)) if !bytes.is_empty() => {
                items.push(PublishItemState::Present(write_present(
                    &temp_dir,
                    PublishItemRole::Cover,
                    "cover.png",
                    bytes,
                )?));
            }
            (false, _) => items.push(PublishItemState::NotApplicable {
                role: PublishItemRole::Cover,
                reason: "delivery profile does not require a cover".to_owned(),
            }),
        }
        let metadata = serde_json::to_vec(request.metadata).map_err(json_error)?;
        items.push(PublishItemState::Present(write_present(
            &temp_dir,
            PublishItemRole::Metadata,
            "metadata.json",
            &metadata,
        )?));
        let provenance = serde_json::to_vec(request.provenance).map_err(json_error)?;
        items.push(PublishItemState::Present(write_present(
            &temp_dir,
            PublishItemRole::Provenance,
            "provenance.json",
            &provenance,
        )?));
        let acceptance = serde_json::to_vec(request.acceptance).map_err(json_error)?;
        items.push(PublishItemState::Present(write_present(
            &temp_dir,
            PublishItemRole::Acceptance,
            "acceptance.json",
            &acceptance,
        )?));
        let manifest = PublishKitManifest {
            schema_version: PUBLISH_KIT_SCHEMA_VERSION,
            project_id: request.delivery_revision.project_id.clone(),
            revision_id: request.delivery_revision.revision_id.clone(),
            delivery_revision_id: request.delivery_revision.delivery_revision_id.clone(),
            kit_version: request.kit_version,
            generated_at_ms: request.generated_at_ms,
            items,
        };
        manifest.validate()?;
        let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(json_error)?;
        std::fs::write(temp_dir.join("manifest.json"), manifest_bytes).map_err(io_error)?;
        std::fs::rename(&temp_dir, &version_dir).map_err(io_error)?;
        Ok(manifest)
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
    result
}

fn write_present(
    dir: &Path,
    role: PublishItemRole,
    file_name: &str,
    bytes: &[u8],
) -> CoreResult<PublishFile> {
    std::fs::write(dir.join(file_name), bytes).map_err(io_error)?;
    Ok(PublishFile {
        role,
        file_name: file_name.to_owned(),
        content_hash: ContentHash::from_bytes(bytes),
        byte_len: bytes.len() as u64,
    })
}

pub fn verify_publish_kit_directory(directory: &Path) -> CoreResult<PublishKitManifest> {
    let manifest_bytes = std::fs::read(directory.join("manifest.json")).map_err(io_error)?;
    let manifest: PublishKitManifest =
        serde_json::from_slice(&manifest_bytes).map_err(json_error)?;
    manifest.validate()?;
    for item in &manifest.items {
        match item {
            PublishItemState::Present(file) => {
                let bytes = std::fs::read(directory.join(&file.file_name)).map_err(io_error)?;
                if bytes.len() as u64 != file.byte_len
                    || ContentHash::from_bytes(&bytes) != file.content_hash
                {
                    return Err(CoreError::validation(format!(
                        "publish file {} does not match manifest hash/length",
                        file.file_name
                    )));
                }
            }
            PublishItemState::NotApplicable { role, .. } => {
                if *role == PublishItemRole::Subtitle && directory.join("subtitles.srt").exists() {
                    return Err(CoreError::validation(
                        "not-applicable subtitle must not have a subtitle file",
                    ));
                }
            }
        }
    }
    Ok(manifest)
}

pub fn write_publish_metadata_update(
    output_root: &Path,
    previous_version: u32,
    new_kit_version: u32,
    next_metadata: &PublishMetadata,
    generated_at_ms: i64,
) -> CoreResult<PublishMetadataUpdatePlan> {
    let previous_dir = output_root.join(format!("v{:04}", previous_version));
    let previous_manifest = verify_publish_kit_directory(&previous_dir)?;
    if previous_manifest.kit_version != previous_version {
        return Err(CoreError::validation(
            "previous publish kit version does not match its directory",
        ));
    }
    let previous_metadata_bytes =
        std::fs::read(previous_dir.join("metadata.json")).map_err(io_error)?;
    let previous_metadata: PublishMetadata =
        serde_json::from_slice(&previous_metadata_bytes).map_err(json_error)?;
    let plan = plan_metadata_update(
        &previous_manifest,
        &previous_metadata,
        next_metadata,
        new_kit_version,
        generated_at_ms,
    )?;
    let version_dir = output_root.join(format!("v{:04}", new_kit_version));
    if version_dir.exists() {
        return Err(CoreError::new(
            ErrorCode::AlreadyExists,
            "publish kit version directory already exists",
        ));
    }
    let temp_dir = output_root.join(format!(
        ".publish-kit-tmp-{}-{}",
        new_kit_version, generated_at_ms
    ));
    std::fs::create_dir_all(&temp_dir).map_err(io_error)?;
    let result = (|| -> CoreResult<()> {
        for item in &plan.manifest.items {
            if let PublishItemState::Present(file) = item {
                match file.role {
                    PublishItemRole::Metadata => {
                        let bytes = serde_json::to_vec(&plan.metadata).map_err(json_error)?;
                        std::fs::write(temp_dir.join(&file.file_name), bytes).map_err(io_error)?;
                    }
                    PublishItemRole::Changes => {
                        let bytes = serde_json::to_vec(&plan.changes).map_err(json_error)?;
                        std::fs::write(temp_dir.join(&file.file_name), bytes).map_err(io_error)?;
                    }
                    _ => {
                        std::fs::copy(
                            previous_dir.join(&file.file_name),
                            temp_dir.join(&file.file_name),
                        )
                        .map_err(io_error)?;
                    }
                }
            }
        }
        let manifest_bytes = serde_json::to_vec_pretty(&plan.manifest).map_err(json_error)?;
        std::fs::write(temp_dir.join("manifest.json"), manifest_bytes).map_err(io_error)?;
        std::fs::rename(&temp_dir, &version_dir).map_err(io_error)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
    result?;
    verify_publish_kit_directory(&version_dir)?;
    Ok(plan)
}

fn io_error(error: std::io::Error) -> CoreError {
    CoreError::new(
        ErrorCode::Internal,
        format!("publish kit filesystem operation failed: {error}"),
    )
    .with_stage("delivery.publish_kit")
}

fn json_error(error: serde_json::Error) -> CoreError {
    CoreError::validation(format!("publish kit JSON is invalid: {error}"))
}

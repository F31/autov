use crate::content::{ArtifactRef, ContentHash};
use crate::error::{CoreError, CoreResult};
use crate::ids::{ProjectId, RevisionId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const PUBLISH_KIT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishItemRole {
    Video,
    Subtitle,
    Cover,
    Metadata,
    Provenance,
    Acceptance,
    Changes,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishFile {
    pub role: PublishItemRole,
    pub file_name: String,
    pub content_hash: ContentHash,
    pub byte_len: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum PublishItemState {
    Present(PublishFile),
    NotApplicable {
        role: PublishItemRole,
        reason: String,
    },
}

impl PublishItemState {
    pub fn role(&self) -> PublishItemRole {
        match self {
            Self::Present(file) => file.role,
            Self::NotApplicable { role, .. } => *role,
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        match self {
            Self::Present(file) => validate_file(file),
            Self::NotApplicable { role, reason } => {
                if *role == PublishItemRole::Video
                    || *role == PublishItemRole::Metadata
                    || *role == PublishItemRole::Provenance
                    || *role == PublishItemRole::Acceptance
                {
                    return Err(CoreError::validation(
                        "video/metadata/provenance/acceptance cannot be not_applicable",
                    ));
                }
                if reason.trim().is_empty() || reason.len() > 500 {
                    return Err(CoreError::validation(
                        "not_applicable reason must be bounded and non-empty",
                    ));
                }
                Ok(())
            }
        }
    }
}

fn validate_file(file: &PublishFile) -> CoreResult<()> {
    if file.file_name.trim().is_empty()
        || file.file_name.len() > 255
        || file.file_name.contains('/')
        || file.file_name.contains('\\')
        || file.file_name.contains("..")
        || file.file_name == "manifest.json"
        || file.file_name == "."
    {
        return Err(CoreError::validation(
            "publish file name must be a safe basename",
        ));
    }
    if file.byte_len == 0 {
        return Err(CoreError::validation(
            "publish present file must not be empty",
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishKitManifest {
    pub schema_version: u32,
    pub project_id: ProjectId,
    pub revision_id: RevisionId,
    pub delivery_revision_id: String,
    pub kit_version: u32,
    pub generated_at_ms: i64,
    pub items: Vec<PublishItemState>,
}

impl PublishKitManifest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != PUBLISH_KIT_SCHEMA_VERSION {
            return Err(CoreError::validation(
                "unsupported publish kit manifest schema version",
            ));
        }
        if self.delivery_revision_id.trim().is_empty()
            || self.kit_version == 0
            || self.generated_at_ms <= 0
        {
            return Err(CoreError::validation(
                "publish kit manifest requires id, positive version and generated time",
            ));
        }
        let mut roles = BTreeSet::new();
        let mut file_names = BTreeSet::new();
        for item in &self.items {
            item.validate()?;
            if !roles.insert(item.role()) {
                return Err(CoreError::validation(
                    "publish kit manifest item roles must be unique",
                ));
            }
            if let PublishItemState::Present(file) = item {
                if !file_names.insert(file.file_name.as_str()) {
                    return Err(CoreError::validation(
                        "publish kit manifest file names must be unique",
                    ));
                }
            }
        }
        for required in [
            PublishItemRole::Video,
            PublishItemRole::Metadata,
            PublishItemRole::Provenance,
            PublishItemRole::Acceptance,
        ] {
            if !roles.contains(&required) {
                return Err(CoreError::validation(
                    "publish kit manifest is missing a required item",
                ));
            }
        }
        if !roles.contains(&PublishItemRole::Subtitle) {
            return Err(CoreError::validation(
                "publish kit manifest must state subtitle present or not_applicable",
            ));
        }
        if let Some(PublishItemState::Present(file)) = self
            .items
            .iter()
            .find(|item| matches!(item, PublishItemState::Present(file) if file.role == PublishItemRole::Subtitle))
        {
            if file.file_name.to_ascii_lowercase().ends_with(".srt") && file.byte_len < 4 {
                return Err(CoreError::validation(
                    "publish present subtitle must not be an empty placeholder",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishMetadata {
    pub schema_version: u32,
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub locale: Option<String>,
}

impl PublishMetadata {
    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != PUBLISH_KIT_SCHEMA_VERSION
            || self.title.trim().is_empty()
            || self.title.len() > 300
            || self.description.len() > 10_000
        {
            return Err(CoreError::validation(
                "publish metadata schema/title/description is invalid",
            ));
        }
        for tag in &self.tags {
            if tag.trim().is_empty() || tag.len() > 100 {
                return Err(CoreError::validation(
                    "publish metadata tag must be bounded and non-empty",
                ));
            }
        }
        Ok(())
    }
}

pub fn changed_metadata_fields(
    previous: &PublishMetadata,
    next: &PublishMetadata,
) -> CoreResult<Vec<String>> {
    previous.validate()?;
    next.validate()?;
    if previous.schema_version != next.schema_version {
        return Err(CoreError::validation(
            "publish metadata schema version cannot change",
        ));
    }
    let mut fields = Vec::new();
    if previous.title != next.title {
        fields.push("title".to_owned());
    }
    if previous.description != next.description {
        fields.push("description".to_owned());
    }
    if previous.tags != next.tags {
        fields.push("tags".to_owned());
    }
    if previous.locale != next.locale {
        fields.push("locale".to_owned());
    }
    if fields.is_empty() {
        return Err(CoreError::validation(
            "metadata update must change at least one publish field",
        ));
    }
    Ok(fields)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishChanges {
    pub schema_version: u32,
    pub from_kit_version: u32,
    pub to_kit_version: u32,
    pub changed_fields: Vec<String>,
    #[serde(default)]
    pub reused_files: Vec<PublishFile>,
}

impl PublishChanges {
    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != PUBLISH_KIT_SCHEMA_VERSION
            || self.from_kit_version == 0
            || self.to_kit_version <= self.from_kit_version
            || self.changed_fields.is_empty()
            || self
                .changed_fields
                .iter()
                .any(|field| field.trim().is_empty())
        {
            return Err(CoreError::validation(
                "publish changes requires increasing versions and changed fields",
            ));
        }
        for file in &self.reused_files {
            validate_file(file)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishProvenance {
    pub schema_version: u32,
    pub project_id: ProjectId,
    pub revision_id: RevisionId,
    pub delivery_revision_id: String,
    pub profile_id: String,
    pub profile_version: String,
    pub profile_hash: ContentHash,
    #[serde(default)]
    pub source_artifacts: Vec<ArtifactRef>,
    pub generated_at_ms: i64,
}

impl PublishProvenance {
    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != PUBLISH_KIT_SCHEMA_VERSION
            || self.delivery_revision_id.trim().is_empty()
            || self.profile_id.trim().is_empty()
            || self.profile_version.trim().is_empty()
            || self.generated_at_ms <= 0
        {
            return Err(CoreError::validation(
                "publish provenance is missing required version or time",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishMetadataUpdatePlan {
    pub manifest: PublishKitManifest,
    pub metadata: PublishMetadata,
    pub changes: PublishChanges,
}

pub fn plan_metadata_update(
    previous_manifest: &PublishKitManifest,
    previous_metadata: &PublishMetadata,
    next_metadata: &PublishMetadata,
    new_kit_version: u32,
    generated_at_ms: i64,
) -> CoreResult<PublishMetadataUpdatePlan> {
    previous_manifest.validate()?;
    previous_metadata.validate()?;
    next_metadata.validate()?;
    if new_kit_version <= previous_manifest.kit_version || generated_at_ms <= 0 {
        return Err(CoreError::validation(
            "publish metadata update requires a newer kit version and positive time",
        ));
    }
    let previous_metadata_file = present_item(previous_manifest, PublishItemRole::Metadata)?;
    let previous_metadata_bytes = serde_json::to_vec(previous_metadata).map_err(|error| {
        CoreError::validation(format!("publish metadata could not be serialized: {error}"))
    })?;
    if previous_metadata_file.content_hash != ContentHash::from_bytes(&previous_metadata_bytes)
        || previous_metadata_file.byte_len != previous_metadata_bytes.len() as u64
    {
        return Err(CoreError::validation(
            "previous metadata does not match the manifest metadata hash",
        ));
    }
    let changed_fields = changed_metadata_fields(previous_metadata, next_metadata)?;
    let next_metadata_bytes = serde_json::to_vec(next_metadata).map_err(|error| {
        CoreError::validation(format!("publish metadata could not be serialized: {error}"))
    })?;
    let mut reused_files = Vec::new();
    for item in &previous_manifest.items {
        if let PublishItemState::Present(file) = item {
            if matches!(
                file.role,
                PublishItemRole::Metadata | PublishItemRole::Changes
            ) {
                continue;
            }
            reused_files.push(file.clone());
        }
    }
    let changes = PublishChanges {
        schema_version: PUBLISH_KIT_SCHEMA_VERSION,
        from_kit_version: previous_manifest.kit_version,
        to_kit_version: new_kit_version,
        changed_fields,
        reused_files: reused_files.clone(),
    };
    changes.validate()?;
    let changes_bytes = serde_json::to_vec(&changes).map_err(|error| {
        CoreError::validation(format!("publish changes could not be serialized: {error}"))
    })?;
    let mut items: Vec<PublishItemState> = previous_manifest
        .items
        .iter()
        .filter(|item| {
            !matches!(
                item.role(),
                PublishItemRole::Metadata | PublishItemRole::Changes
            )
        })
        .cloned()
        .collect();
    items.push(PublishItemState::Present(PublishFile {
        role: PublishItemRole::Metadata,
        file_name: previous_metadata_file.file_name.clone(),
        content_hash: ContentHash::from_bytes(&next_metadata_bytes),
        byte_len: next_metadata_bytes.len() as u64,
    }));
    items.push(PublishItemState::Present(PublishFile {
        role: PublishItemRole::Changes,
        file_name: "changes.json".to_owned(),
        content_hash: ContentHash::from_bytes(&changes_bytes),
        byte_len: changes_bytes.len() as u64,
    }));
    let manifest = PublishKitManifest {
        schema_version: PUBLISH_KIT_SCHEMA_VERSION,
        project_id: previous_manifest.project_id.clone(),
        revision_id: previous_manifest.revision_id.clone(),
        delivery_revision_id: previous_manifest.delivery_revision_id.clone(),
        kit_version: new_kit_version,
        generated_at_ms,
        items,
    };
    manifest.validate()?;
    Ok(PublishMetadataUpdatePlan {
        manifest,
        metadata: next_metadata.clone(),
        changes,
    })
}

fn present_item(manifest: &PublishKitManifest, role: PublishItemRole) -> CoreResult<PublishFile> {
    manifest
        .items
        .iter()
        .find_map(|item| match item {
            PublishItemState::Present(file) if file.role == role => Some(file.clone()),
            _ => None,
        })
        .ok_or_else(|| CoreError::validation("publish manifest required item is not present"))
}

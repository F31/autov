//! Immutable Content registration wrapper for non-component pack documents.

use crate::brand_pack::BrandPackManifest;
use crate::component_pack::MAX_COMPONENT_PACK_MANIFEST_BYTES;
use crate::content::ContentHash;
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::PackId;
use crate::ids::{ProjectId, RevisionId};
use crate::recipe::RecipeManifest;
use crate::scenario_kit::ScenarioKitManifest;
use crate::template_pack::TemplatePackManifest;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackDocumentKind {
    Template,
    Brand,
    ScenarioKit,
    Recipe,
}

impl PackDocumentKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Template => "template",
            Self::Brand => "brand",
            Self::ScenarioKit => "scenario_kit",
            Self::Recipe => "recipe",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisteredPackDocument {
    pub kind: PackDocumentKind,
    pub pack_id: PackId,
    pub version: String,
    pub content_hash: ContentHash,
    pub manifest_json: String,
    pub review_ref: String,
    pub registered_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackDocumentPin {
    pub kind: PackDocumentKind,
    pub pack_id: PackId,
    pub version: String,
    pub content_hash: ContentHash,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpgradePackRequest {
    pub project_id: ProjectId,
    pub base_revision_id: RevisionId,
    pub idempotency_key: String,
    pub kind: PackDocumentKind,
    pub pack_id: PackId,
    pub to_version: String,
    #[serde(default)]
    pub actor: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpgradePackResult {
    pub project_id: ProjectId,
    pub revision_id: RevisionId,
    pub revision_number: u64,
    pub parent_revision_id: RevisionId,
    pub command_digest: ContentHash,
    pub previous_pin: Option<PackDocumentPin>,
    pub new_pin: PackDocumentPin,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackDocumentUpgradeDiff {
    pub kind: PackDocumentKind,
    pub pack_id: PackId,
    pub from_version: String,
    pub to_version: String,
    pub before_hash: ContentHash,
    pub after_hash: ContentHash,
    pub changed_fields: Vec<String>,
}

impl RegisteredPackDocument {
    pub fn new_template(
        manifest: &TemplatePackManifest,
        review_ref: &str,
        registered_at_ms: i64,
    ) -> CoreResult<Self> {
        Self::new(
            PackDocumentKind::Template,
            &manifest.pack_id,
            &manifest.version,
            manifest.canonical_hash()?,
            serde_json::to_string(manifest).map_err(json_error)?,
            review_ref,
            registered_at_ms,
        )
    }

    pub fn new_brand(
        manifest: &BrandPackManifest,
        review_ref: &str,
        registered_at_ms: i64,
    ) -> CoreResult<Self> {
        Self::new(
            PackDocumentKind::Brand,
            &manifest.pack_id,
            &manifest.version,
            manifest.canonical_hash()?,
            serde_json::to_string(manifest).map_err(json_error)?,
            review_ref,
            registered_at_ms,
        )
    }

    pub fn new_scenario_kit(
        manifest: &ScenarioKitManifest,
        review_ref: &str,
        registered_at_ms: i64,
    ) -> CoreResult<Self> {
        Self::new(
            PackDocumentKind::ScenarioKit,
            &manifest.pack_id,
            &manifest.version,
            manifest.canonical_hash()?,
            serde_json::to_string(manifest).map_err(json_error)?,
            review_ref,
            registered_at_ms,
        )
    }

    pub fn new_recipe(
        manifest: &RecipeManifest,
        review_ref: &str,
        registered_at_ms: i64,
    ) -> CoreResult<Self> {
        let pack_id = PackId::new(&manifest.recipe_id)?;
        Self::new(
            PackDocumentKind::Recipe,
            &pack_id,
            &manifest.version,
            manifest.canonical_hash()?,
            serde_json::to_string(manifest).map_err(json_error)?,
            review_ref,
            registered_at_ms,
        )
    }

    fn new(
        kind: PackDocumentKind,
        pack_id: &PackId,
        version: &str,
        content_hash: ContentHash,
        manifest_json: String,
        review_ref: &str,
        registered_at_ms: i64,
    ) -> CoreResult<Self> {
        let document = Self {
            kind,
            pack_id: pack_id.clone(),
            version: version.to_owned(),
            content_hash,
            manifest_json,
            review_ref: review_ref.to_owned(),
            registered_at_ms,
        };
        document.validate()?;
        Ok(document)
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.review_ref.trim().is_empty() || self.review_ref.len() > 256 {
            return Err(CoreError::validation(
                "pack document requires a bounded non-empty review_ref",
            ));
        }
        if self.registered_at_ms <= 0 {
            return Err(CoreError::validation(
                "pack document registration timestamp must be positive",
            ));
        }
        if self.manifest_json.len() as u64 > MAX_COMPONENT_PACK_MANIFEST_BYTES {
            return Err(CoreError::validation(
                "pack document manifest exceeds the local registration limit",
            ));
        }
        let actual = match self.kind {
            PackDocumentKind::Template => {
                serde_json::from_str::<TemplatePackManifest>(&self.manifest_json)
                    .map_err(json_error)?
                    .canonical_hash()?
            }
            PackDocumentKind::Brand => {
                serde_json::from_str::<BrandPackManifest>(&self.manifest_json)
                    .map_err(json_error)?
                    .canonical_hash()?
            }
            PackDocumentKind::ScenarioKit => {
                serde_json::from_str::<ScenarioKitManifest>(&self.manifest_json)
                    .map_err(json_error)?
                    .canonical_hash()?
            }
            PackDocumentKind::Recipe => serde_json::from_str::<RecipeManifest>(&self.manifest_json)
                .map_err(json_error)?
                .canonical_hash()?,
        };
        if actual != self.content_hash {
            return Err(CoreError::validation(
                "pack document content hash does not match its manifest",
            ));
        }
        Ok(())
    }

    pub fn pin(&self) -> PackDocumentPin {
        PackDocumentPin {
            kind: self.kind,
            pack_id: self.pack_id.clone(),
            version: self.version.clone(),
            content_hash: self.content_hash.clone(),
        }
    }

    pub fn template_manifest(&self) -> CoreResult<TemplatePackManifest> {
        if self.kind != PackDocumentKind::Template {
            return Err(CoreError::validation(
                "pack document is not a template pack",
            ));
        }
        serde_json::from_str(&self.manifest_json).map_err(json_error)
    }

    pub fn brand_manifest(&self) -> CoreResult<BrandPackManifest> {
        if self.kind != PackDocumentKind::Brand {
            return Err(CoreError::validation("pack document is not a brand pack"));
        }
        serde_json::from_str(&self.manifest_json).map_err(json_error)
    }

    pub fn scenario_kit_manifest(&self) -> CoreResult<ScenarioKitManifest> {
        if self.kind != PackDocumentKind::ScenarioKit {
            return Err(CoreError::validation("pack document is not a scenario kit"));
        }
        serde_json::from_str(&self.manifest_json).map_err(json_error)
    }

    pub fn recipe_manifest(&self) -> CoreResult<RecipeManifest> {
        if self.kind != PackDocumentKind::Recipe {
            return Err(CoreError::validation("pack document is not a recipe"));
        }
        serde_json::from_str(&self.manifest_json).map_err(json_error)
    }
}

impl PackDocumentPin {
    pub fn matches(&self, document: &RegisteredPackDocument) -> bool {
        self.kind == document.kind
            && self.pack_id == document.pack_id
            && self.version == document.version
            && self.content_hash == document.content_hash
    }
}

pub fn diff_pack_documents(
    old: &RegisteredPackDocument,
    new: &RegisteredPackDocument,
) -> CoreResult<PackDocumentUpgradeDiff> {
    old.validate()?;
    new.validate()?;
    if old.kind != new.kind || old.pack_id != new.pack_id {
        return Err(CoreError::validation(
            "pack document diff requires the same kind and pack_id",
        ));
    }
    let old_value: serde_json::Value =
        serde_json::from_str(&old.manifest_json).map_err(json_error)?;
    let new_value: serde_json::Value =
        serde_json::from_str(&new.manifest_json).map_err(json_error)?;
    let mut changed_fields = Vec::new();
    diff_json("", &old_value, &new_value, &mut changed_fields);
    changed_fields.sort();
    changed_fields.dedup();
    Ok(PackDocumentUpgradeDiff {
        kind: old.kind,
        pack_id: old.pack_id.clone(),
        from_version: old.version.clone(),
        to_version: new.version.clone(),
        before_hash: old.content_hash.clone(),
        after_hash: new.content_hash.clone(),
        changed_fields,
    })
}

fn diff_json(
    pointer: &str,
    old: &serde_json::Value,
    new: &serde_json::Value,
    output: &mut Vec<String>,
) {
    match (old, new) {
        (serde_json::Value::Object(old_object), serde_json::Value::Object(new_object)) => {
            let keys = old_object
                .keys()
                .chain(new_object.keys())
                .cloned()
                .collect::<std::collections::BTreeSet<_>>();
            for key in keys {
                let next = format!("{pointer}/{key}");
                match (old_object.get(&key), new_object.get(&key)) {
                    (Some(old_value), Some(new_value)) => {
                        diff_json(&next, old_value, new_value, output)
                    }
                    _ => output.push(next),
                }
            }
        }
        (serde_json::Value::Array(old_items), serde_json::Value::Array(new_items))
            if old_items.len() == new_items.len() =>
        {
            for (index, (old_value, new_value)) in old_items.iter().zip(new_items).enumerate() {
                diff_json(&format!("{pointer}/{index}"), old_value, new_value, output);
            }
        }
        _ if old != new => output.push(if pointer.is_empty() {
            "/".to_owned()
        } else {
            pointer.to_owned()
        }),
        _ => {}
    }
}

fn json_error(error: serde_json::Error) -> CoreError {
    CoreError::new(
        ErrorCode::ValidationFailed,
        format!("pack document JSON could not be parsed: {error}"),
    )
    .with_stage("pack.document")
}

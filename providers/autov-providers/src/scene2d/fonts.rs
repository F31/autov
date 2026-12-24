//! Font resource loading, hash verification and family fallback resolution.

use autov_contracts::canonical::sha256_hex;
use autov_contracts::capability::FontResource;
use autov_contracts::composition::{Composition, LayerContent};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use skia_safe::{FontMgr, Typeface};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::sync::{Mutex, OnceLock};

const MAX_FONT_FILE_BYTES: u64 = 64 * 1024 * 1024;
static TYPEFACE_CACHE: OnceLock<Mutex<HashMap<(String, String), Typeface>>> = OnceLock::new();

pub(crate) struct LoadedFonts {
    faces: HashMap<String, Typeface>,
}

impl LoadedFonts {
    /// Loads and hash-verifies exactly the font families referenced by text
    /// layers. Unused `FontResource` entries are not read from disk.
    pub(crate) fn load(resources: &[FontResource], composition: &Composition) -> CoreResult<Self> {
        let mut by_family: HashMap<&str, &FontResource> = HashMap::new();
        for resource in resources {
            if resource.family.trim().is_empty() {
                return Err(
                    CoreError::validation("font resource family must not be empty")
                        .with_stage("scene2d.fonts"),
                );
            }
            if by_family
                .insert(resource.family.as_str(), resource)
                .is_some()
            {
                return Err(CoreError::validation(format!(
                    "duplicate font resource family {:?}",
                    resource.family
                ))
                .with_stage("scene2d.fonts"));
            }
        }

        let mut referenced: BTreeSet<&str> = BTreeSet::new();
        for scene in &composition.scenes {
            for layer in &scene.layers {
                if let LayerContent::Text(text) = &layer.content {
                    referenced.insert(text.font_family.as_str());
                    for fallback in &text.font_fallbacks {
                        referenced.insert(fallback.as_str());
                    }
                }
            }
        }

        let mut manager: Option<FontMgr> = None;
        let mut faces = HashMap::with_capacity(referenced.len());
        for family in referenced {
            let resource = by_family.get(family).ok_or_else(|| {
                CoreError::new(
                    ErrorCode::MissingInput,
                    format!(
                        "font family {family:?} is required by a text layer but is not registered in RenderSpec.fonts"
                    ),
                )
                .with_stage("scene2d.fonts")
                .with_details(serde_json::json!({ "family": family }))
                .with_suggestion(
                    "register the font family in RenderSpec.fonts with its path and sha256",
                )
            })?;
            let metadata = fs::metadata(&resource.path).map_err(|error| {
                CoreError::new(
                    ErrorCode::MissingInput,
                    format!(
                        "font file {:?} for family {:?} could not be inspected: {error}",
                        resource.path, resource.family
                    ),
                )
                .with_stage("scene2d.fonts")
                .with_details(serde_json::json!({
                    "family": resource.family,
                    "path": resource.path,
                }))
                .with_suggestion("supply the registered font file at FontResource.path")
            })?;
            if !metadata.is_file() {
                return Err(CoreError::new(
                    ErrorCode::MissingInput,
                    format!(
                        "font path {:?} for family {:?} is not a regular file",
                        resource.path, resource.family
                    ),
                )
                .with_stage("scene2d.fonts"));
            }
            if metadata.len() > MAX_FONT_FILE_BYTES {
                return Err(CoreError::validation(format!(
                    "font file {:?} is {} bytes, exceeding the {} byte renderer limit",
                    resource.path,
                    metadata.len(),
                    MAX_FONT_FILE_BYTES
                ))
                .with_stage("scene2d.fonts"));
            }
            let bytes = fs::read(&resource.path).map_err(|error| {
                CoreError::new(
                    ErrorCode::MissingInput,
                    format!(
                        "font file {:?} for family {:?} could not be read: {error}",
                        resource.path, resource.family
                    ),
                )
                .with_stage("scene2d.fonts")
                .with_details(serde_json::json!({
                    "family": resource.family,
                    "path": resource.path,
                }))
                .with_suggestion("supply the registered font file at FontResource.path")
            })?;
            let actual_sha256 = sha256_hex(&bytes);
            if actual_sha256 != resource.sha256.as_str() {
                return Err(CoreError::new(
                    ErrorCode::BlobCorrupt,
                    format!(
                        "font file {:?} for family {:?} does not match its registered sha256",
                        resource.path, resource.family
                    ),
                )
                .with_stage("scene2d.fonts")
                .with_details(serde_json::json!({
                    "family": resource.family,
                    "path": resource.path,
                    "expected_sha256": resource.sha256.as_str(),
                    "actual_sha256": actual_sha256,
                }))
                .with_suggestion(
                    "re-register the font resource with the hash of the current file",
                ));
            }
            let cache_key = (resource.path.clone(), actual_sha256);
            let cached = {
                let cache = TYPEFACE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
                cache
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .get(&cache_key)
                    .cloned()
            };
            let typeface = match cached {
                Some(typeface) => typeface,
                None => {
                    let typeface = manager
                        .get_or_insert_with(FontMgr::new)
                        .new_from_bytes(&bytes, None)
                        .ok_or_else(|| {
                            CoreError::new(
                                ErrorCode::UnsupportedOperation,
                                format!(
                                    "Skia could not load font file {:?} for family {:?}; expected a TrueType/OpenType font",
                                    resource.path, resource.family
                                ),
                            )
                            .with_stage("scene2d.fonts")
                            .with_details(serde_json::json!({
                                "family": resource.family,
                                "path": resource.path,
                            }))
                            .with_suggestion("register a font file that Skia can parse")
                        })?;
                    let cache = TYPEFACE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
                    cache
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .insert(cache_key, typeface.clone());
                    typeface
                }
            };
            faces.insert(resource.family.clone(), typeface);
        }
        Ok(Self { faces })
    }

    /// Returns the primary face followed by fallback faces in declaration
    /// order. Every family must have been registered and loaded.
    pub(crate) fn chain(&self, primary: &str, fallbacks: &[String]) -> CoreResult<Vec<Typeface>> {
        let mut chain = Vec::with_capacity(1 + fallbacks.len());
        chain.push(self.face(primary)?);
        for fallback in fallbacks {
            chain.push(self.face(fallback)?);
        }
        Ok(chain)
    }

    fn face(&self, family: &str) -> CoreResult<Typeface> {
        self.faces.get(family).cloned().ok_or_else(|| {
            CoreError::new(
                ErrorCode::MissingInput,
                format!("font family {family:?} is not registered in RenderSpec.fonts"),
            )
            .with_stage("scene2d.fonts")
            .with_details(serde_json::json!({ "family": family }))
            .with_suggestion("register the font family in RenderSpec.fonts")
        })
    }
}

/// Skia reports glyph id 0 for a character the face cannot map.
pub(crate) fn select_face(chain: &[Typeface], character: char) -> Option<usize> {
    chain
        .iter()
        .position(|typeface| typeface.unichar_to_glyph(character as i32) != 0)
}

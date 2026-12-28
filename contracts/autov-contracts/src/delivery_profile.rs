use crate::analysis::ReframeAspect;
use crate::content::{ArtifactRef, ContentHash};
use crate::error::{CoreError, CoreResult};
use crate::ids::{PlanId, ProjectId, RevisionId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubtitlePolicy {
    Required,
    NotApplicable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeliveryProfile {
    pub profile_id: String,
    pub version: String,
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub container: String,
    pub video_codec: String,
    pub audio_codec: Option<String>,
    pub subtitle_policy: SubtitlePolicy,
    pub subtitle_format: Option<String>,
    pub cover_required: bool,
    pub cover_width: Option<u32>,
    pub cover_height: Option<u32>,
}

impl DeliveryProfile {
    pub fn validate(&self) -> CoreResult<()> {
        non_empty(&self.profile_id, 128, "delivery profile id")?;
        non_empty(&self.version, 64, "delivery profile version")?;
        validate_dimensions(self.width, self.height)?;
        if self.fps_num == 0 || self.fps_den == 0 || self.fps_num > self.fps_den * 240 {
            return Err(CoreError::validation(
                "delivery profile frame rate must be positive and at most 240fps",
            ));
        }
        non_empty(&self.container, 32, "delivery container")?;
        non_empty(&self.video_codec, 64, "delivery video codec")?;
        if let Some(audio) = &self.audio_codec {
            non_empty(audio, 64, "delivery audio codec")?;
        }
        match (&self.subtitle_policy, &self.subtitle_format) {
            (SubtitlePolicy::Required, Some(format)) => {
                non_empty(format, 32, "delivery subtitle format")?
            }
            (SubtitlePolicy::Required, None) => {
                return Err(CoreError::validation(
                    "required subtitles need an explicit subtitle format",
                ))
            }
            (SubtitlePolicy::NotApplicable, Some(_)) => {
                return Err(CoreError::validation(
                    "not-applicable subtitles must not carry a subtitle format",
                ))
            }
            (SubtitlePolicy::NotApplicable, None) => {}
        }
        if self.cover_required {
            let (Some(width), Some(height)) = (self.cover_width, self.cover_height) else {
                return Err(CoreError::validation(
                    "cover-required delivery profile needs cover dimensions",
                ));
            };
            validate_dimensions(width, height)?;
        } else if let (Some(width), Some(height)) = (self.cover_width, self.cover_height) {
            validate_dimensions(width, height)?;
        } else if self.cover_width.is_some() || self.cover_height.is_some() {
            return Err(CoreError::validation(
                "cover width and height must be set together",
            ));
        }
        Ok(())
    }

    pub fn content_hash(&self) -> CoreResult<ContentHash> {
        self.validate()?;
        let bytes = serde_json::to_vec(self).map_err(|error| {
            CoreError::validation(format!("delivery profile could not be serialized: {error}"))
        })?;
        Ok(ContentHash::from_bytes(&bytes))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeliveryVariantOverride {
    pub variant_id: String,
    pub aspect: ReframeAspect,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub subtitle_policy: Option<SubtitlePolicy>,
    #[serde(default)]
    pub cover_required: Option<bool>,
}

impl DeliveryVariantOverride {
    pub fn validate(&self) -> CoreResult<()> {
        non_empty(&self.variant_id, 128, "delivery variant id")?;
        match (self.width, self.height) {
            (Some(width), Some(height)) => validate_dimensions(width, height)?,
            (None, None) => {}
            _ => {
                return Err(CoreError::validation(
                    "delivery variant width and height override must be set together",
                ))
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryRevisionStatus {
    Pending,
    Succeeded,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeliveryRevision {
    pub delivery_revision_id: String,
    pub project_id: ProjectId,
    pub revision_id: RevisionId,
    pub profile_id: String,
    pub profile_version: String,
    pub profile_hash: ContentHash,
    pub variant_id: String,
    pub aspect: ReframeAspect,
    pub width: u32,
    pub height: u32,
    pub subtitle_policy: SubtitlePolicy,
    pub subtitle_format: Option<String>,
    pub cover_required: bool,
    #[serde(default)]
    pub plan_id: Option<PlanId>,
    #[serde(default)]
    pub artifacts: Vec<ArtifactRef>,
    pub status: DeliveryRevisionStatus,
    pub attempts: u32,
    #[serde(default)]
    pub last_error: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateDeliveryRevisionRequest {
    pub delivery_revision_id: String,
    pub project_id: ProjectId,
    pub revision_id: RevisionId,
    pub profile_id: String,
    pub profile_version: String,
    pub variant: DeliveryVariantOverride,
}

impl DeliveryRevision {
    #[allow(clippy::too_many_arguments)]
    pub fn from_profile(
        delivery_revision_id: String,
        project_id: ProjectId,
        revision_id: RevisionId,
        profile: &DeliveryProfile,
        variant: &DeliveryVariantOverride,
        now_ms: i64,
    ) -> CoreResult<Self> {
        profile.validate()?;
        variant.validate()?;
        non_empty(&delivery_revision_id, 128, "delivery revision id")?;
        if now_ms <= 0 {
            return Err(CoreError::validation(
                "delivery revision timestamp must be positive",
            ));
        }
        let width = variant.width.unwrap_or(profile.width);
        let height = variant.height.unwrap_or(profile.height);
        validate_dimensions(width, height)?;
        let subtitle_policy = variant.subtitle_policy.unwrap_or(profile.subtitle_policy);
        let subtitle_format = match subtitle_policy {
            SubtitlePolicy::Required => profile.subtitle_format.clone().or_else(|| {
                Some(match variant.aspect {
                    ReframeAspect::Landscape16x9 => "srt".to_owned(),
                    ReframeAspect::Portrait9x16 => "srt".to_owned(),
                })
            }),
            SubtitlePolicy::NotApplicable => None,
        };
        let delivery = Self {
            delivery_revision_id,
            project_id,
            revision_id,
            profile_id: profile.profile_id.clone(),
            profile_version: profile.version.clone(),
            profile_hash: profile.content_hash()?,
            variant_id: variant.variant_id.clone(),
            aspect: variant.aspect,
            width,
            height,
            subtitle_policy,
            subtitle_format,
            cover_required: variant.cover_required.unwrap_or(profile.cover_required),
            plan_id: None,
            artifacts: Vec::new(),
            status: DeliveryRevisionStatus::Pending,
            attempts: 0,
            last_error: None,
            created_at_ms: now_ms,
            updated_at_ms: now_ms,
        };
        delivery.validate()?;
        Ok(delivery)
    }

    pub fn validate(&self) -> CoreResult<()> {
        non_empty(&self.delivery_revision_id, 128, "delivery revision id")?;
        non_empty(&self.profile_id, 128, "delivery profile id")?;
        non_empty(&self.profile_version, 64, "delivery profile version")?;
        non_empty(&self.variant_id, 128, "delivery variant id")?;
        validate_dimensions(self.width, self.height)?;
        match (&self.subtitle_policy, &self.subtitle_format) {
            (SubtitlePolicy::Required, Some(format)) => {
                non_empty(format, 32, "delivery subtitle format")?
            }
            (SubtitlePolicy::Required, None) => {
                return Err(CoreError::validation(
                    "required subtitles need an explicit subtitle format",
                ))
            }
            (SubtitlePolicy::NotApplicable, Some(_)) => {
                return Err(CoreError::validation(
                    "not-applicable subtitles must not carry a subtitle format",
                ))
            }
            (SubtitlePolicy::NotApplicable, None) => {}
        }
        if self.created_at_ms <= 0 || self.updated_at_ms < self.created_at_ms {
            return Err(CoreError::validation(
                "delivery revision timestamps are invalid",
            ));
        }
        match self.status {
            DeliveryRevisionStatus::Succeeded => {
                if self.artifacts.is_empty() || self.last_error.is_some() {
                    return Err(CoreError::validation(
                        "succeeded delivery revision requires artifacts and no error",
                    ));
                }
            }
            DeliveryRevisionStatus::Failed => {
                if self
                    .last_error
                    .as_deref()
                    .map_or(true, |error| error.trim().is_empty())
                {
                    return Err(CoreError::validation(
                        "failed delivery revision requires a non-empty error",
                    ));
                }
            }
            DeliveryRevisionStatus::Pending => {
                if self.last_error.is_some() {
                    return Err(CoreError::validation(
                        "pending delivery revision must not retain an error",
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn bind_plan(&mut self, plan_id: PlanId) -> CoreResult<()> {
        if self.plan_id.is_some() {
            return Err(CoreError::validation(
                "delivery revision already has a bound plan",
            ));
        }
        self.plan_id = Some(plan_id);
        Ok(())
    }

    pub fn mark_succeeded(&mut self, artifacts: Vec<ArtifactRef>) -> CoreResult<()> {
        if self.status != DeliveryRevisionStatus::Pending || artifacts.is_empty() {
            return Err(CoreError::validation(
                "only a pending delivery revision with artifacts can succeed",
            ));
        }
        self.artifacts = artifacts;
        self.last_error = None;
        self.status = DeliveryRevisionStatus::Succeeded;
        Ok(())
    }

    pub fn mark_failed(&mut self, error: &str) -> CoreResult<()> {
        if self.status != DeliveryRevisionStatus::Pending || error.trim().is_empty() {
            return Err(CoreError::validation(
                "a pending delivery revision needs a non-empty failure reason",
            ));
        }
        self.status = DeliveryRevisionStatus::Failed;
        self.attempts = self
            .attempts
            .checked_add(1)
            .ok_or_else(|| CoreError::validation("delivery attempt overflow"))?;
        self.last_error = Some(error.to_owned());
        Ok(())
    }

    pub fn retry_failed(&mut self) -> CoreResult<()> {
        if self.status != DeliveryRevisionStatus::Failed {
            return Err(CoreError::validation(
                "only a failed delivery revision can be retried",
            ));
        }
        self.status = DeliveryRevisionStatus::Pending;
        self.last_error = None;
        Ok(())
    }
}

fn validate_dimensions(width: u32, height: u32) -> CoreResult<()> {
    if width == 0
        || height == 0
        || width > 16_384
        || height > 16_384
        || width % 2 != 0
        || height % 2 != 0
    {
        return Err(CoreError::validation(
            "delivery dimensions must be positive even values at most 16384",
        ));
    }
    Ok(())
}

fn non_empty(value: &str, max_len: usize, label: &str) -> CoreResult<()> {
    if value.trim().is_empty() || value.len() > max_len || value.contains('\0') {
        return Err(CoreError::validation(format!(
            "{label} must be bounded and non-empty"
        )));
    }
    Ok(())
}

use crate::analysis::{
    AnalysisSourceRef, NormalizedRect, ReframeAspect, ReframePlan, ReframePreset,
    VisualContentKind, ANALYSIS_SCHEMA_VERSION,
};
use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyContentRegion {
    pub kind: VisualContentKind,
    pub rect: NormalizedRect,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReframePlanSet {
    pub source: AnalysisSourceRef,
    pub analysis_version: String,
    pub key_content_regions: Vec<KeyContentRegion>,
    pub plans: Vec<ReframePlan>,
}

impl ReframePlanSet {
    pub fn validate(&self) -> CoreResult<()> {
        if self.analysis_version.trim().is_empty() || self.plans.is_empty() {
            return Err(CoreError::validation(
                "reframe plan set requires version and at least one plan",
            ));
        }
        let mut aspects = std::collections::BTreeSet::new();
        for region in &self.key_content_regions {
            region.validate()?;
        }
        for plan in &self.plans {
            plan.validate()?;
            if plan.source != self.source || plan.analysis_version != self.analysis_version {
                return Err(CoreError::validation(
                    "reframe plan set source/version must match every plan",
                ));
            }
            if !aspects.insert(match plan.aspect {
                ReframeAspect::Landscape16x9 => "landscape_16x9",
                ReframeAspect::Portrait9x16 => "portrait_9x16",
            }) {
                return Err(CoreError::validation(
                    "reframe plan set aspects must be unique",
                ));
            }
            plan.validate_key_content(&self.key_content_regions)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildReframePlansRequest {
    pub source: AnalysisSourceRef,
    pub analysis_version: String,
    pub source_width: u32,
    pub source_height: u32,
    pub key_content_regions: Vec<KeyContentRegion>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReframeDeliveryStatus {
    Pending,
    Succeeded,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReframeDeliveryVariant {
    pub variant_id: String,
    pub plan: ReframePlan,
    pub status: ReframeDeliveryStatus,
    pub attempts: u32,
    #[serde(default)]
    pub last_error: Option<String>,
}

impl ReframeDeliveryVariant {
    pub fn new(variant_id: String, plan: ReframePlan) -> CoreResult<Self> {
        plan.validate()?;
        if variant_id.trim().is_empty() || variant_id.len() > 128 {
            return Err(CoreError::validation(
                "reframe delivery variant id must be bounded and non-empty",
            ));
        }
        Ok(Self {
            variant_id,
            plan,
            status: ReframeDeliveryStatus::Pending,
            attempts: 0,
            last_error: None,
        })
    }

    pub fn mark_succeeded(&mut self) -> CoreResult<()> {
        if self.status != ReframeDeliveryStatus::Pending {
            return Err(CoreError::validation(
                "only a pending reframe variant can succeed",
            ));
        }
        self.status = ReframeDeliveryStatus::Succeeded;
        self.last_error = None;
        Ok(())
    }

    pub fn mark_failed(&mut self, error: &str) -> CoreResult<()> {
        if self.status != ReframeDeliveryStatus::Pending || error.trim().is_empty() {
            return Err(CoreError::validation(
                "a pending reframe variant requires a non-empty failure reason",
            ));
        }
        self.status = ReframeDeliveryStatus::Failed;
        self.attempts = self
            .attempts
            .checked_add(1)
            .ok_or_else(|| CoreError::validation("reframe variant attempt overflow"))?;
        self.last_error = Some(error.to_owned());
        Ok(())
    }

    pub fn retry_failed(&mut self) -> CoreResult<()> {
        if self.status != ReframeDeliveryStatus::Failed {
            return Err(CoreError::validation(
                "only a failed reframe variant can be retried",
            ));
        }
        self.status = ReframeDeliveryStatus::Pending;
        self.last_error = None;
        Ok(())
    }
}

impl KeyContentRegion {
    pub fn validate(&self) -> CoreResult<()> {
        self.rect.validate()?;
        if self.label.trim().is_empty() || self.label.len() > 200 {
            return Err(CoreError::validation(
                "key content region label must be bounded and non-empty",
            ));
        }
        Ok(())
    }
}

fn contains(outer: &NormalizedRect, inner: &NormalizedRect) -> bool {
    const EPSILON: f64 = 1e-9;
    outer.x <= inner.x + EPSILON
        && outer.y <= inner.y + EPSILON
        && inner.x + inner.width <= outer.x + outer.width + EPSILON
        && inner.y + inner.height <= outer.y + outer.height + EPSILON
}

impl ReframePlan {
    pub fn validate_key_content(&self, regions: &[KeyContentRegion]) -> CoreResult<()> {
        self.validate()?;
        for region in regions {
            region.validate()?;
            if !contains(&self.crop, &region.rect) {
                return Err(CoreError::validation(
                    "reframe crop obscures required key content",
                ));
            }
        }
        Ok(())
    }
}

pub fn preset_for_regions(regions: &[KeyContentRegion]) -> ReframePreset {
    if regions
        .iter()
        .any(|region| region.kind == VisualContentKind::Screen)
    {
        ReframePreset::Screen
    } else if regions
        .iter()
        .any(|region| region.kind == VisualContentKind::Slides)
    {
        ReframePreset::Slides
    } else if regions
        .iter()
        .any(|region| region.kind == VisualContentKind::Person)
    {
        ReframePreset::Person
    } else {
        ReframePreset::NoPerson
    }
}

pub fn build_reframe_plan(
    source: AnalysisSourceRef,
    analysis_version: &str,
    source_width: u32,
    source_height: u32,
    aspect: ReframeAspect,
    preset: ReframePreset,
    regions: &[KeyContentRegion],
) -> CoreResult<ReframePlan> {
    if analysis_version.trim().is_empty() || source_width == 0 || source_height == 0 {
        return Err(CoreError::validation(
            "reframe requires analysis version and positive source dimensions",
        ));
    }
    for region in regions {
        region.validate()?;
    }
    let (target_width, target_height) = match aspect {
        ReframeAspect::Landscape16x9 => (16.0, 9.0),
        ReframeAspect::Portrait9x16 => (9.0, 16.0),
    };
    let ratio_norm =
        target_width * f64::from(source_height) / (target_height * f64::from(source_width));
    let bbox = if regions.is_empty() {
        None
    } else {
        let min_x = regions
            .iter()
            .map(|region| region.rect.x)
            .fold(f64::INFINITY, f64::min);
        let min_y = regions
            .iter()
            .map(|region| region.rect.y)
            .fold(f64::INFINITY, f64::min);
        let max_x = regions
            .iter()
            .map(|region| region.rect.x + region.rect.width)
            .fold(f64::NEG_INFINITY, f64::max);
        let max_y = regions
            .iter()
            .map(|region| region.rect.y + region.rect.height)
            .fold(f64::NEG_INFINITY, f64::max);
        Some(NormalizedRect {
            x: min_x,
            y: min_y,
            width: max_x - min_x,
            height: max_y - min_y,
        })
    };
    let (width, height) = match &bbox {
        Some(bbox) => {
            let mut height = bbox.height.max(bbox.width / ratio_norm);
            let mut width = height * ratio_norm;
            if width > 1.0 {
                width = 1.0;
                height = 1.0 / ratio_norm;
            }
            if height > 1.0 {
                height = 1.0;
                width = ratio_norm;
            }
            (width, height)
        }
        None => {
            if ratio_norm >= 1.0 {
                (1.0, 1.0 / ratio_norm)
            } else {
                (ratio_norm, 1.0)
            }
        }
    };
    if let Some(bbox) = &bbox {
        if bbox.width > width + 1e-9 || bbox.height > height + 1e-9 {
            return Err(CoreError::validation(
                "key content cannot fit within the requested aspect crop",
            ));
        }
    }
    let (center_x, center_y) = match &bbox {
        Some(bbox) => (bbox.x + bbox.width / 2.0, bbox.y + bbox.height / 2.0),
        None => (0.5, 0.5),
    };
    let x = (center_x - width / 2.0).clamp(0.0, 1.0 - width);
    let y = (center_y - height / 2.0).clamp(0.0, 1.0 - height);
    let crop = NormalizedRect {
        x,
        y,
        width,
        height,
    };
    let plan = ReframePlan {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        source,
        analysis_version: analysis_version.to_owned(),
        aspect,
        preset,
        crop,
    };
    plan.validate_key_content(regions)?;
    Ok(plan)
}

pub fn build_multi_aspect_reframe_plans(
    source: AnalysisSourceRef,
    analysis_version: &str,
    source_width: u32,
    source_height: u32,
    regions: &[KeyContentRegion],
) -> CoreResult<Vec<ReframePlan>> {
    let preset = preset_for_regions(regions);
    Ok(vec![
        build_reframe_plan(
            source.clone(),
            analysis_version,
            source_width,
            source_height,
            ReframeAspect::Landscape16x9,
            preset,
            regions,
        )?,
        build_reframe_plan(
            source,
            analysis_version,
            source_width,
            source_height,
            ReframeAspect::Portrait9x16,
            preset,
            regions,
        )?,
    ])
}

pub fn build_reframe_plan_set(request: &BuildReframePlansRequest) -> CoreResult<ReframePlanSet> {
    let plans = build_multi_aspect_reframe_plans(
        request.source.clone(),
        &request.analysis_version,
        request.source_width,
        request.source_height,
        &request.key_content_regions,
    )?;
    let set = ReframePlanSet {
        source: request.source.clone(),
        analysis_version: request.analysis_version.clone(),
        key_content_regions: request.key_content_regions.clone(),
        plans,
    };
    set.validate()?;
    Ok(set)
}

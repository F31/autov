use crate::content::ContentHash;
use crate::error::{CoreError, CoreResult};
use crate::ids::AssetId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const ANALYSIS_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnalysisTimeRange {
    pub start_ms: u64,
    pub end_ms: u64,
}

impl AnalysisTimeRange {
    pub fn validate(&self) -> CoreResult<()> {
        if self.end_ms <= self.start_ms {
            return Err(CoreError::validation(
                "analysis time range must end after it starts",
            ));
        }
        Ok(())
    }

    pub fn contains(&self, other: &Self) -> bool {
        self.start_ms <= other.start_ms && other.end_ms <= self.end_ms
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnalysisSourceRef {
    pub asset_id: AssetId,
    pub content_hash: ContentHash,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranscriptCue {
    pub cue_id: String,
    pub range: AnalysisTimeRange,
    pub text: String,
}

impl TranscriptCue {
    pub fn validate(&self) -> CoreResult<()> {
        non_empty(&self.cue_id, 128, "transcript cue id")?;
        non_empty(&self.text, 20_000, "transcript cue text")?;
        self.range.validate()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranscriptArtifact {
    pub schema_version: u32,
    pub analysis_version: String,
    pub source: AnalysisSourceRef,
    pub language: String,
    pub cues: Vec<TranscriptCue>,
}

impl TranscriptArtifact {
    pub fn validate(&self) -> CoreResult<()> {
        schema_version(self.schema_version)?;
        non_empty(&self.analysis_version, 128, "analysis version")?;
        non_empty(&self.language, 64, "transcript language")?;
        if self.cues.is_empty() {
            return Err(CoreError::validation(
                "transcript artifact must contain at least one cue",
            ));
        }
        let mut ids = BTreeSet::new();
        let mut previous_end = 0;
        for cue in &self.cues {
            cue.validate()?;
            if !ids.insert(cue.cue_id.as_str()) {
                return Err(CoreError::validation("transcript cue ids must be unique"));
            }
            if cue.range.start_ms < previous_end {
                return Err(CoreError::validation(
                    "transcript cues must be ordered and non-overlapping",
                ));
            }
            previous_end = cue.range.end_ms;
        }
        Ok(())
    }

    pub fn cue(&self, cue_id: &str) -> Option<&TranscriptCue> {
        self.cues.iter().find(|cue| cue.cue_id == cue_id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutlineSection {
    pub title: String,
    pub range: AnalysisTimeRange,
    pub cue_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContentOutline {
    pub schema_version: u32,
    pub analysis_version: String,
    pub source: AnalysisSourceRef,
    pub sections: Vec<OutlineSection>,
}

impl ContentOutline {
    pub fn validate(&self) -> CoreResult<()> {
        schema_version(self.schema_version)?;
        non_empty(&self.analysis_version, 128, "analysis version")?;
        if self.sections.is_empty() {
            return Err(CoreError::validation(
                "content outline must contain at least one section",
            ));
        }
        for section in &self.sections {
            non_empty(&section.title, 200, "outline section title")?;
            section.range.validate()?;
            if section.cue_ids.is_empty() {
                return Err(CoreError::validation(
                    "outline section must bind at least one transcript cue",
                ));
            }
            let mut ids = BTreeSet::new();
            for cue_id in &section.cue_ids {
                non_empty(cue_id, 128, "outline cue id")?;
                if !ids.insert(cue_id.as_str()) {
                    return Err(CoreError::validation("outline cue ids must be unique"));
                }
            }
        }
        Ok(())
    }

    pub fn validate_against(&self, transcript: &TranscriptArtifact) -> CoreResult<()> {
        self.validate()?;
        transcript.validate()?;
        if self.source != transcript.source || self.analysis_version != transcript.analysis_version
        {
            return Err(CoreError::validation(
                "analysis artifact source/version does not match transcript",
            ));
        }
        for section in &self.sections {
            validate_cue_ids(&section.cue_ids, &section.range, transcript)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateReviewState {
    Pending,
    Adopted,
    Rejected,
    Stale,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipCandidate {
    pub candidate_id: String,
    pub source: AnalysisSourceRef,
    pub analysis_version: String,
    pub range: AnalysisTimeRange,
    pub cue_ids: Vec<String>,
    pub score: f64,
    pub reasons: Vec<String>,
    pub review_state: CandidateReviewState,
    #[serde(default)]
    pub requires_review: bool,
}

impl ClipCandidate {
    pub fn validate(&self) -> CoreResult<()> {
        non_empty(&self.candidate_id, 128, "clip candidate id")?;
        non_empty(&self.analysis_version, 128, "analysis version")?;
        self.range.validate()?;
        if !self.score.is_finite() || !(0.0..=1.0).contains(&self.score) {
            return Err(CoreError::validation(
                "clip candidate score must be finite and between 0 and 1",
            ));
        }
        if self.reasons.is_empty() {
            return Err(CoreError::validation(
                "clip candidate must retain at least one score reason",
            ));
        }
        for reason in &self.reasons {
            non_empty(reason, 500, "clip candidate reason")?;
        }
        if self.cue_ids.is_empty() {
            return Err(CoreError::validation(
                "clip candidate must bind at least one transcript cue",
            ));
        }
        let mut ids = BTreeSet::new();
        for cue_id in &self.cue_ids {
            non_empty(cue_id, 128, "clip candidate cue id")?;
            if !ids.insert(cue_id.as_str()) {
                return Err(CoreError::validation(
                    "clip candidate cue ids must be unique",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipCandidateSet {
    pub schema_version: u32,
    pub analysis_version: String,
    pub source: AnalysisSourceRef,
    pub candidates: Vec<ClipCandidate>,
}

impl ClipCandidateSet {
    pub fn validate(&self) -> CoreResult<()> {
        schema_version(self.schema_version)?;
        non_empty(&self.analysis_version, 128, "analysis version")?;
        let mut ids = BTreeSet::new();
        for candidate in &self.candidates {
            candidate.validate()?;
            if candidate.source != self.source
                || candidate.analysis_version != self.analysis_version
            {
                return Err(CoreError::validation(
                    "clip candidate source/version mismatch",
                ));
            }
            if !ids.insert(candidate.candidate_id.as_str()) {
                return Err(CoreError::validation(
                    "clip candidate ids must be unique inside a set",
                ));
            }
        }
        Ok(())
    }

    pub fn validate_against(&self, transcript: &TranscriptArtifact) -> CoreResult<()> {
        self.validate()?;
        transcript.validate()?;
        if self.source != transcript.source || self.analysis_version != transcript.analysis_version
        {
            return Err(CoreError::validation(
                "clip candidate set source/version does not match transcript",
            ));
        }
        for candidate in &self.candidates {
            validate_cue_ids(&candidate.cue_ids, &candidate.range, transcript)?;
        }
        Ok(())
    }

    pub fn mark_source_changed(
        &mut self,
        current_source_hash: &ContentHash,
        current_analysis_version: &str,
    ) -> usize {
        let mut changed = 0;
        for candidate in &mut self.candidates {
            if &candidate.source.content_hash == current_source_hash
                && candidate.analysis_version == current_analysis_version
            {
                continue;
            }
            if candidate.review_state == CandidateReviewState::Adopted {
                if !candidate.requires_review {
                    candidate.requires_review = true;
                    changed += 1;
                }
            } else if candidate.review_state != CandidateReviewState::Stale {
                candidate.review_state = CandidateReviewState::Stale;
                changed += 1;
            }
        }
        changed
    }
}

fn validate_cue_ids(
    cue_ids: &[String],
    range: &AnalysisTimeRange,
    transcript: &TranscriptArtifact,
) -> CoreResult<()> {
    if cue_ids.is_empty() {
        return Err(CoreError::validation(
            "analysis candidate must bind at least one transcript cue",
        ));
    }
    for cue_id in cue_ids {
        let cue = transcript.cue(cue_id).ok_or_else(|| {
            CoreError::validation(format!(
                "analysis artifact references unknown transcript cue {cue_id:?}"
            ))
        })?;
        if !range.contains(&cue.range) {
            return Err(CoreError::validation(
                "analysis time range must contain bound transcript cue ranges",
            ));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisualContentKind {
    Person,
    Screen,
    Slides,
    NoPerson,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VisualTag {
    pub kind: VisualContentKind,
    pub range: AnalysisTimeRange,
    pub confidence: f64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VisualTagSet {
    pub schema_version: u32,
    pub source: AnalysisSourceRef,
    pub analysis_version: String,
    pub tags: Vec<VisualTag>,
}

impl VisualTagSet {
    pub fn validate(&self) -> CoreResult<()> {
        schema_version(self.schema_version)?;
        non_empty(&self.analysis_version, 128, "analysis version")?;
        for tag in &self.tags {
            tag.range.validate()?;
            if !tag.confidence.is_finite() || !(0.0..=1.0).contains(&tag.confidence) {
                return Err(CoreError::validation(
                    "visual tag confidence must be finite and between 0 and 1",
                ));
            }
            non_empty(&tag.reason, 500, "visual tag reason")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReframeAspect {
    Landscape16x9,
    Portrait9x16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReframePreset {
    Person,
    Screen,
    Slides,
    NoPerson,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NormalizedRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl NormalizedRect {
    pub fn validate(&self) -> CoreResult<()> {
        if [self.x, self.y, self.width, self.height]
            .into_iter()
            .any(|value| !value.is_finite())
            || self.x < 0.0
            || self.y < 0.0
            || self.width <= 0.0
            || self.height <= 0.0
            || self.x + self.width > 1.0
            || self.y + self.height > 1.0
        {
            return Err(CoreError::validation(
                "reframe crop must be a normalized rectangle inside the frame",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReframePlan {
    pub schema_version: u32,
    pub source: AnalysisSourceRef,
    pub analysis_version: String,
    pub aspect: ReframeAspect,
    pub preset: ReframePreset,
    pub crop: NormalizedRect,
}

impl ReframePlan {
    pub fn validate(&self) -> CoreResult<()> {
        schema_version(self.schema_version)?;
        non_empty(&self.analysis_version, 128, "analysis version")?;
        self.crop.validate()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishMetadataDraft {
    pub schema_version: u32,
    pub source: AnalysisSourceRef,
    pub analysis_version: String,
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    pub review_state: CandidateReviewState,
}

impl PublishMetadataDraft {
    pub fn validate(&self) -> CoreResult<()> {
        schema_version(self.schema_version)?;
        non_empty(&self.analysis_version, 128, "analysis version")?;
        non_empty(&self.title, 300, "publish metadata title")?;
        if self.description.len() > 10_000 {
            return Err(CoreError::validation(
                "publish metadata description is too long",
            ));
        }
        for tag in &self.tags {
            non_empty(tag, 100, "publish metadata tag")?;
        }
        Ok(())
    }
}

fn schema_version(value: u32) -> CoreResult<()> {
    if value != ANALYSIS_SCHEMA_VERSION {
        return Err(CoreError::validation(
            "unsupported analysis artifact schema version",
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "payload", rename_all = "snake_case")]
pub enum AnalysisArtifact {
    Transcript(TranscriptArtifact),
    ContentOutline(ContentOutline),
    ClipCandidateSet(ClipCandidateSet),
    ReframePlan(ReframePlan),
    VisualTagSet(VisualTagSet),
    PublishMetadataDraft(PublishMetadataDraft),
}

impl AnalysisArtifact {
    pub fn validate(&self) -> CoreResult<()> {
        match self {
            Self::Transcript(artifact) => artifact.validate(),
            Self::ContentOutline(artifact) => artifact.validate(),
            Self::ClipCandidateSet(artifact) => artifact.validate(),
            Self::ReframePlan(artifact) => artifact.validate(),
            Self::VisualTagSet(artifact) => artifact.validate(),
            Self::PublishMetadataDraft(artifact) => artifact.validate(),
        }
    }
}

fn non_empty(value: &str, max_len: usize, label: &str) -> CoreResult<()> {
    if value.trim().is_empty() || value.len() > max_len || value.contains('\0') {
        return Err(CoreError::validation(format!(
            "{label} must be a bounded non-empty string"
        )));
    }
    Ok(())
}

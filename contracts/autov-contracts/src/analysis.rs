use crate::content::ContentHash;
use crate::error::{CoreError, CoreResult};
use crate::ids::{AssetId, ProjectId, RevisionId, TrackId, TrackItemId};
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

    pub fn prepare_adoption(&self, candidate_id: &str) -> CoreResult<ClipCandidateAdoption> {
        self.validate()?;
        let candidate = self
            .candidates
            .iter()
            .find(|candidate| candidate.candidate_id == candidate_id)
            .ok_or_else(|| {
                CoreError::new(
                    crate::error::ErrorCode::NotFound,
                    format!("clip candidate {candidate_id:?} was not found"),
                )
            })?;
        candidate.validate()?;
        if candidate.review_state != CandidateReviewState::Pending || candidate.requires_review {
            return Err(CoreError::validation(
                "only pending clip candidates without a required review can be adopted",
            ));
        }
        Ok(ClipCandidateAdoption {
            candidate_id: candidate.candidate_id.clone(),
            source: candidate.source.clone(),
            analysis_version: candidate.analysis_version.clone(),
            range: candidate.range.clone(),
            cue_ids: candidate.cue_ids.clone(),
            score: candidate.score,
            reasons: candidate.reasons.clone(),
        })
    }

    pub fn mark_adopted(&mut self, candidate_id: &str) -> CoreResult<()> {
        self.validate()?;
        let candidate = self
            .candidates
            .iter_mut()
            .find(|candidate| candidate.candidate_id == candidate_id)
            .ok_or_else(|| {
                CoreError::new(
                    crate::error::ErrorCode::NotFound,
                    format!("clip candidate {candidate_id:?} was not found"),
                )
            })?;
        if candidate.review_state != CandidateReviewState::Pending || candidate.requires_review {
            return Err(CoreError::validation(
                "only pending clip candidates without a required review can be adopted",
            ));
        }
        candidate.review_state = CandidateReviewState::Adopted;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipCandidateAdoption {
    pub candidate_id: String,
    pub source: AnalysisSourceRef,
    pub analysis_version: String,
    pub range: AnalysisTimeRange,
    pub cue_ids: Vec<String>,
    pub score: f64,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdoptClipCandidateRequest {
    pub project_id: ProjectId,
    pub base_revision_id: RevisionId,
    pub idempotency_key: String,
    pub analysis_version: String,
    pub candidate_id: String,
    pub track_id: TrackId,
    pub item_id: TrackItemId,
    #[serde(default)]
    pub timeline_start_ms: u64,
    #[serde(default)]
    pub actor: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateSeedKind {
    UserMarker,
    Chapter,
    Silence,
    TimeWindow,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CandidateSeed {
    pub kind: CandidateSeedKind,
    pub range: AnalysisTimeRange,
    #[serde(default)]
    pub label: Option<String>,
}

impl CandidateSeed {
    pub fn validate(&self) -> CoreResult<()> {
        self.range.validate()?;
        if let Some(label) = &self.label {
            non_empty(label, 200, "candidate seed label")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClipCandidateGenerationReport {
    pub candidate_set: ClipCandidateSet,
    pub skipped_seeds: Vec<CandidateSeed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GenerateClipCandidatesRequest {
    pub analysis_version: String,
    pub seeds: Vec<CandidateSeed>,
    pub candidate_prefix: String,
}

impl GenerateClipCandidatesRequest {
    pub fn validate(&self) -> CoreResult<()> {
        non_empty(&self.analysis_version, 128, "analysis version")?;
        non_empty(&self.candidate_prefix, 64, "candidate id prefix")?;
        if self.seeds.is_empty() || self.seeds.len() > 10_000 {
            return Err(CoreError::validation(
                "candidate generation requires between one and 10000 seeds",
            ));
        }
        for seed in &self.seeds {
            seed.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipCandidateGenerationOutcome {
    pub record: AnalysisArtifactRecord,
    pub skipped_seeds: Vec<CandidateSeed>,
}

pub fn generate_clip_candidates_from_seeds(
    transcript: &TranscriptArtifact,
    seeds: &[CandidateSeed],
    candidate_prefix: &str,
) -> CoreResult<ClipCandidateGenerationReport> {
    transcript.validate()?;
    non_empty(candidate_prefix, 64, "candidate id prefix")?;
    let mut candidates = Vec::new();
    let mut skipped_seeds = Vec::new();
    for seed in seeds {
        seed.validate()?;
        let cue_ids: Vec<String> = transcript
            .cues
            .iter()
            .filter(|cue| seed.range.contains(&cue.range))
            .map(|cue| cue.cue_id.clone())
            .collect();
        if cue_ids.is_empty() {
            skipped_seeds.push(seed.clone());
            continue;
        }
        let index = candidates.len() + 1;
        let kind_label = match seed.kind {
            CandidateSeedKind::UserMarker => "user marker",
            CandidateSeedKind::Chapter => "chapter",
            CandidateSeedKind::Silence => "silence",
            CandidateSeedKind::TimeWindow => "time window",
        };
        let score = match seed.kind {
            CandidateSeedKind::UserMarker => 0.7,
            CandidateSeedKind::Chapter => 0.5,
            CandidateSeedKind::Silence => 0.4,
            CandidateSeedKind::TimeWindow => 0.4,
        };
        let reason = match &seed.label {
            Some(label) => format!("{kind_label} seed: {label}"),
            None => format!("{kind_label} seed"),
        };
        candidates.push(ClipCandidate {
            candidate_id: format!("{candidate_prefix}-{index}"),
            source: transcript.source.clone(),
            analysis_version: transcript.analysis_version.clone(),
            range: seed.range.clone(),
            cue_ids,
            score,
            reasons: vec![reason],
            review_state: CandidateReviewState::Pending,
            requires_review: false,
        });
    }
    let candidate_set = ClipCandidateSet {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        analysis_version: transcript.analysis_version.clone(),
        source: transcript.source.clone(),
        candidates,
    };
    candidate_set.validate_against(transcript)?;
    Ok(ClipCandidateGenerationReport {
        candidate_set,
        skipped_seeds,
    })
}

impl AdoptClipCandidateRequest {
    pub fn validate(&self) -> CoreResult<()> {
        for value in [
            self.idempotency_key.as_str(),
            self.analysis_version.as_str(),
            self.candidate_id.as_str(),
            self.actor.as_str(),
        ] {
            if value.trim().is_empty() {
                return Err(CoreError::validation(
                    "adopt clip candidate requires idempotency key, analysis version, candidate, and actor",
                ));
            }
        }
        if self.timeline_start_ms > i64::MAX as u64 {
            return Err(CoreError::validation(
                "clip candidate timeline start is out of range",
            ));
        }
        Ok(())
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

    pub fn kind(&self) -> AnalysisArtifactKind {
        match self {
            Self::Transcript(_) => AnalysisArtifactKind::Transcript,
            Self::ContentOutline(_) => AnalysisArtifactKind::ContentOutline,
            Self::ClipCandidateSet(_) => AnalysisArtifactKind::ClipCandidateSet,
            Self::ReframePlan(_) => AnalysisArtifactKind::ReframePlan,
            Self::VisualTagSet(_) => AnalysisArtifactKind::VisualTagSet,
            Self::PublishMetadataDraft(_) => AnalysisArtifactKind::PublishMetadataDraft,
        }
    }

    pub fn artifact_source(&self) -> &AnalysisSourceRef {
        match self {
            Self::Transcript(artifact) => &artifact.source,
            Self::ContentOutline(artifact) => &artifact.source,
            Self::ClipCandidateSet(artifact) => &artifact.source,
            Self::ReframePlan(artifact) => &artifact.source,
            Self::VisualTagSet(artifact) => &artifact.source,
            Self::PublishMetadataDraft(artifact) => &artifact.source,
        }
    }

    pub fn artifact_analysis_version(&self) -> &str {
        match self {
            Self::Transcript(artifact) => &artifact.analysis_version,
            Self::ContentOutline(artifact) => &artifact.analysis_version,
            Self::ClipCandidateSet(artifact) => &artifact.analysis_version,
            Self::ReframePlan(artifact) => &artifact.analysis_version,
            Self::VisualTagSet(artifact) => &artifact.analysis_version,
            Self::PublishMetadataDraft(artifact) => &artifact.analysis_version,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisArtifactKind {
    Transcript,
    ContentOutline,
    ClipCandidateSet,
    ReframePlan,
    VisualTagSet,
    PublishMetadataDraft,
}

impl AnalysisArtifactKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Transcript => "transcript",
            Self::ContentOutline => "content_outline",
            Self::ClipCandidateSet => "clip_candidate_set",
            Self::ReframePlan => "reframe_plan",
            Self::VisualTagSet => "visual_tag_set",
            Self::PublishMetadataDraft => "publish_metadata_draft",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnalysisArtifactRecord {
    pub analysis_version: String,
    pub source: AnalysisSourceRef,
    pub artifact: AnalysisArtifact,
    pub created_at_ms: i64,
}

impl AnalysisArtifactRecord {
    pub fn validate(&self) -> CoreResult<()> {
        non_empty(&self.analysis_version, 128, "analysis version")?;
        if self.created_at_ms <= 0 {
            return Err(CoreError::validation(
                "analysis artifact created_at_ms must be positive",
            ));
        }
        self.artifact.validate()?;
        if self.artifact.artifact_source() != &self.source
            || self.artifact.artifact_analysis_version() != self.analysis_version
        {
            return Err(CoreError::validation(
                "analysis artifact record source/version does not match its payload",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterAuthorSubtitleRequest {
    pub analysis_version: String,
    pub source: AnalysisSourceRef,
    pub language: String,
    pub format: crate::analysis_subtitles::SubtitleFormat,
    pub content: String,
}

impl RegisterAuthorSubtitleRequest {
    pub fn validate(&self) -> CoreResult<()> {
        non_empty(&self.analysis_version, 128, "analysis version")?;
        non_empty(&self.language, 64, "transcript language")?;
        if self.content.len() > 2_000_000 || self.content.trim().is_empty() {
            return Err(CoreError::validation(
                "author subtitle content must be bounded and non-empty",
            ));
        }
        Ok(())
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

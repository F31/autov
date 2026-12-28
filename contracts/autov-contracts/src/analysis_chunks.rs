use crate::analysis::{
    AnalysisSourceRef, AnalysisTimeRange, ClipCandidate, ClipCandidateSet, TranscriptArtifact,
    ANALYSIS_SCHEMA_VERSION,
};
use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnalysisChunk {
    pub chunk_id: String,
    pub index: u32,
    pub core_range: AnalysisTimeRange,
    pub context_range: AnalysisTimeRange,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnalysisChunkPlan {
    pub schema_version: u32,
    pub source: AnalysisSourceRef,
    pub analysis_version: String,
    pub total_range: AnalysisTimeRange,
    pub chunks: Vec<AnalysisChunk>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanAnalysisChunksRequest {
    pub source: AnalysisSourceRef,
    pub analysis_version: String,
    pub total_range: AnalysisTimeRange,
    pub chunk_ms: u64,
    pub overlap_ms: u64,
    pub candidate_prefix: String,
}

impl AnalysisChunkPlan {
    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != ANALYSIS_SCHEMA_VERSION {
            return Err(CoreError::validation(
                "unsupported analysis chunk plan schema version",
            ));
        }
        if self.analysis_version.trim().is_empty() {
            return Err(CoreError::validation(
                "analysis chunk plan requires an analysis version",
            ));
        }
        self.total_range.validate()?;
        if self.chunks.is_empty() {
            return Err(CoreError::validation(
                "analysis chunk plan requires at least one chunk",
            ));
        }
        let mut ids = BTreeSet::new();
        let mut expected_start = self.total_range.start_ms;
        for (position, chunk) in self.chunks.iter().enumerate() {
            if chunk.index as usize != position {
                return Err(CoreError::validation(
                    "analysis chunk indexes must be contiguous from zero",
                ));
            }
            if chunk.chunk_id.trim().is_empty() || !ids.insert(chunk.chunk_id.as_str()) {
                return Err(CoreError::validation(
                    "analysis chunk ids must be non-empty and unique",
                ));
            }
            chunk.core_range.validate()?;
            chunk.context_range.validate()?;
            if chunk.core_range.start_ms != expected_start
                || !chunk.context_range.contains(&chunk.core_range)
            {
                return Err(CoreError::validation(
                    "analysis chunk cores must cover the total range contiguously and be contained in context",
                ));
            }
            if chunk.context_range.start_ms < self.total_range.start_ms
                || chunk.context_range.end_ms > self.total_range.end_ms
            {
                return Err(CoreError::validation(
                    "analysis chunk context must stay inside the total range",
                ));
            }
            expected_start = chunk.core_range.end_ms;
        }
        if expected_start != self.total_range.end_ms {
            return Err(CoreError::validation(
                "analysis chunks must cover the total range without gaps",
            ));
        }
        Ok(())
    }
}

pub fn plan_analysis_chunks(
    source: AnalysisSourceRef,
    analysis_version: &str,
    total_range: AnalysisTimeRange,
    chunk_ms: u64,
    overlap_ms: u64,
    candidate_prefix: &str,
) -> CoreResult<AnalysisChunkPlan> {
    total_range.validate()?;
    if analysis_version.trim().is_empty()
        || candidate_prefix.trim().is_empty()
        || chunk_ms == 0
        || overlap_ms >= chunk_ms
    {
        return Err(CoreError::validation(
            "analysis chunk requires version/prefix, positive chunk_ms, and overlap_ms < chunk_ms",
        ));
    }
    let mut chunks = Vec::new();
    let mut start = total_range.start_ms;
    while start < total_range.end_ms {
        let end = start.saturating_add(chunk_ms).min(total_range.end_ms);
        let context_start = start.saturating_sub(overlap_ms).max(total_range.start_ms);
        let context_end = end.saturating_add(overlap_ms).min(total_range.end_ms);
        let index = u32::try_from(chunks.len())
            .map_err(|_| CoreError::validation("analysis chunk count exceeds u32"))?;
        chunks.push(AnalysisChunk {
            chunk_id: format!("{candidate_prefix}-{index}"),
            index,
            core_range: AnalysisTimeRange {
                start_ms: start,
                end_ms: end,
            },
            context_range: AnalysisTimeRange {
                start_ms: context_start,
                end_ms: context_end,
            },
        });
        start = end;
    }
    let plan = AnalysisChunkPlan {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        source,
        analysis_version: analysis_version.to_owned(),
        total_range,
        chunks,
    };
    plan.validate()?;
    Ok(plan)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChunkCheckpoint {
    pub chunk_id: String,
    pub chunk_index: u32,
    pub analysis_version: String,
    pub source: AnalysisSourceRef,
    pub processed_range: AnalysisTimeRange,
    #[serde(default)]
    pub candidate_ids: Vec<String>,
}

impl ChunkCheckpoint {
    pub fn validate(&self) -> CoreResult<()> {
        if self.chunk_id.trim().is_empty() || self.analysis_version.trim().is_empty() {
            return Err(CoreError::validation(
                "chunk checkpoint requires chunk id and analysis version",
            ));
        }
        self.processed_range.validate()?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisCoverageStatus {
    Partial,
    Final,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisResumeReport {
    pub completed_chunks: Vec<u32>,
    pub pending_chunks: Vec<u32>,
    pub covered_ms: u64,
    pub total_ms: u64,
    pub coverage_basis_points: u16,
    pub status: AnalysisCoverageStatus,
}

pub fn resume_analysis_plan(
    plan: &AnalysisChunkPlan,
    checkpoints: &[ChunkCheckpoint],
) -> CoreResult<AnalysisResumeReport> {
    plan.validate()?;
    let mut completed = BTreeSet::new();
    for checkpoint in checkpoints {
        let chunk = plan
            .chunks
            .get(checkpoint.chunk_index as usize)
            .ok_or_else(|| CoreError::validation("checkpoint chunk index is out of plan"))?;
        if checkpoint.chunk_id != chunk.chunk_id
            || checkpoint.analysis_version != plan.analysis_version
            || checkpoint.source != plan.source
            || checkpoint.processed_range != chunk.core_range
        {
            return Err(CoreError::validation(
                "checkpoint does not match the current chunk plan/source/version",
            ));
        }
        if !completed.insert(checkpoint.chunk_index) {
            return Err(CoreError::validation(
                "duplicate checkpoint for the same chunk index",
            ));
        }
    }
    let completed_chunks: Vec<u32> = completed.iter().copied().collect();
    let pending_chunks: Vec<u32> = plan
        .chunks
        .iter()
        .filter(|chunk| !completed.contains(&chunk.index))
        .map(|chunk| chunk.index)
        .collect();
    let covered_ms: u64 = plan
        .chunks
        .iter()
        .filter(|chunk| completed.contains(&chunk.index))
        .map(|chunk| chunk.core_range.end_ms - chunk.core_range.start_ms)
        .sum();
    let total_ms = plan.total_range.end_ms - plan.total_range.start_ms;
    let coverage_basis_points = if total_ms == 0 {
        0
    } else {
        u16::try_from((covered_ms.min(total_ms).saturating_mul(10_000)) / total_ms)
            .map_err(|_| CoreError::validation("analysis coverage ratio is out of range"))?
    };
    Ok(AnalysisResumeReport {
        completed_chunks,
        pending_chunks: pending_chunks.clone(),
        covered_ms,
        total_ms,
        coverage_basis_points,
        status: if pending_chunks.is_empty() {
            AnalysisCoverageStatus::Final
        } else {
            AnalysisCoverageStatus::Partial
        },
    })
}

pub fn merge_clip_candidates(
    transcript: &TranscriptArtifact,
    sets: &[ClipCandidateSet],
) -> CoreResult<Vec<ClipCandidate>> {
    transcript.validate()?;
    let mut merged: BTreeMap<String, ClipCandidate> = BTreeMap::new();
    for set in sets {
        set.validate_against(transcript)?;
        for candidate in &set.candidates {
            let mut cue_ids = candidate.cue_ids.clone();
            cue_ids.sort();
            let key = format!(
                "{}:{}:{}:{}:{}",
                candidate.source.asset_id,
                candidate.source.content_hash.as_str(),
                candidate.analysis_version,
                candidate.range.start_ms,
                candidate.range.end_ms
            ) + &format!(":{cue_ids:?}");
            match merged.get(&key) {
                Some(existing) if existing.score >= candidate.score => {}
                _ => {
                    merged.insert(key, candidate.clone());
                }
            }
        }
    }
    let mut candidates: Vec<ClipCandidate> = merged.into_values().collect();
    candidates.sort_by(|left, right| {
        right
            .score
            .partial_cmp(&left.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left.range.start_ms.cmp(&right.range.start_ms))
            .then_with(|| left.candidate_id.cmp(&right.candidate_id))
    });
    Ok(candidates)
}

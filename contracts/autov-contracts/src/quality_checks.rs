use crate::checks::{CheckCounts, CheckIssue, CheckTarget};
use crate::content::ContentHash;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Q0MediaCheckInput {
    pub target: CheckTarget,
    #[serde(default)]
    pub evidence_refs: Vec<ContentHash>,
    pub decode_ok: bool,
    pub frame_count: u64,
    pub expected_frame_count: u64,
    pub duration_ms: u64,
    pub expected_duration_ms: u64,
    pub stream_count: u32,
    pub expected_stream_count: u32,
    pub subtitle_stream_count: u32,
    pub expected_subtitle_stream_count: u32,
    pub has_audio: bool,
    #[serde(default)]
    pub integrated_lufs: Option<f32>,
    #[serde(default)]
    pub true_peak_dbfs: Option<f32>,
    pub silence_ratio: f32,
    pub sync_offset_ms: i64,
    pub color_valid: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Q1LimitedCheckInput {
    pub target: CheckTarget,
    #[serde(default)]
    pub evidence_refs: Vec<ContentHash>,
    #[serde(default)]
    pub missing_fonts: Vec<String>,
    #[serde(default)]
    pub overflow_objects: Vec<String>,
    #[serde(default)]
    pub occlusion_risks: Vec<String>,
    #[serde(default)]
    pub missing_items: Vec<String>,
    #[serde(default)]
    pub unresolved_parameters: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvaluateQualityChecksRequest {
    #[serde(default)]
    pub q0: Vec<Q0MediaCheckInput>,
    #[serde(default)]
    pub q1: Vec<Q1LimitedCheckInput>,
}

impl EvaluateQualityChecksRequest {
    pub fn validate(&self) -> crate::error::CoreResult<()> {
        if self.q0.len() > 1000 || self.q1.len() > 1000 {
            return Err(crate::error::CoreError::validation(
                "quality check request exceeds 1000 inputs per family",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QualityCheckReport {
    pub issues: Vec<CheckIssue>,
    pub counts: CheckCounts,
    pub blocking: bool,
}

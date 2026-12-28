use crate::checks::CheckTarget;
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

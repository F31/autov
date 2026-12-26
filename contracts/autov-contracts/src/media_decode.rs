use crate::capability::FileSource;
use crate::time::Fps;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaDecodeRequest {
    pub source: FileSource,
    pub output_dir: String,
    pub fps: Fps,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub start_ms: Option<u64>,
    #[serde(default)]
    pub end_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaDecodeResult {
    pub output_dir: String,
    pub frame_pattern: String,
    pub frame_count: u32,
    pub fps: Fps,
    pub width: u32,
    pub height: u32,
}

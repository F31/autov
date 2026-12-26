use crate::capability::FileSource;
use crate::time::Fps;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaSubtitleCue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaSubtitleRequest {
    pub source: FileSource,
    pub output_path: String,
    pub fps: Fps,
    pub video_codec: String,
    pub font_path: String,
    pub font_size_px: u32,
    pub safe_bottom_margin_px: u32,
    pub cues: Vec<MediaSubtitleCue>,
    #[serde(default)]
    pub preserve_audio: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaSubtitleResult {
    pub output_path: String,
    pub media_type: String,
    pub cue_count: u32,
}

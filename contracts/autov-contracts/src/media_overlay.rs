use crate::capability::FileSource;
use crate::time::Fps;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaOverlayRequest {
    pub source: FileSource,
    pub overlay: FileSource,
    pub output_path: String,
    pub fps: Fps,
    pub video_codec: String,
    pub overlay_width_px: u32,
    pub x_px: u32,
    pub y_px: u32,
    #[serde(default)]
    pub preserve_audio: bool,
    #[serde(default)]
    pub start_ms: Option<u64>,
    #[serde(default)]
    pub end_ms: Option<u64>,
    #[serde(default)]
    pub opacity_percent: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaOverlayResult {
    pub output_path: String,
    pub media_type: String,
    pub overlay_width_px: u32,
    pub x_px: u32,
    pub y_px: u32,
}

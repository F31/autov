use crate::capability::FileSource;
use crate::time::Fps;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaConcatRequest {
    pub sources: Vec<FileSource>,
    pub output_path: String,
    pub fps: Fps,
    pub video_codec: String,
    #[serde(default)]
    pub preserve_audio: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaConcatResult {
    pub output_path: String,
    pub media_type: String,
    pub input_count: u32,
}

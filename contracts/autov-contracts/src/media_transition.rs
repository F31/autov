use crate::capability::FileSource;
use crate::time::{Fps, RationalTime};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MediaTransitionKind {
    Fade,
    Dissolve,
    WipeLeft,
    SlideLeft,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaTransitionRequest {
    pub first: FileSource,
    pub second: FileSource,
    pub kind: MediaTransitionKind,
    pub duration: RationalTime,
    pub fps: Fps,
    pub video_codec: String,
    pub output_path: String,
    #[serde(default)]
    pub preserve_audio: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaTransitionResult {
    pub output_path: String,
    pub media_type: String,
    pub kind: MediaTransitionKind,
    pub duration: RationalTime,
}

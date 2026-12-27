use crate::media_concat::{MediaConcatRequest, MediaConcatResult};
use crate::media_cut::{MediaCutRequest, MediaCutResult};
use crate::media_decode::{MediaDecodeRequest, MediaDecodeResult};
use crate::media_overlay::{MediaOverlayRequest, MediaOverlayResult};
use crate::media_subtitle::{MediaSubtitleRequest, MediaSubtitleResult};
use crate::media_transition::{MediaTransitionRequest, MediaTransitionResult};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum MediaOpRequest {
    Decode { request: MediaDecodeRequest },
    Cut { request: MediaCutRequest },
    Concat { request: MediaConcatRequest },
    Transition { request: MediaTransitionRequest },
    Overlay { request: MediaOverlayRequest },
    Subtitle { request: MediaSubtitleRequest },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum MediaOpResult {
    Decode { result: MediaDecodeResult },
    Cut { result: MediaCutResult },
    Concat { result: MediaConcatResult },
    Transition { result: MediaTransitionResult },
    Overlay { result: MediaOverlayResult },
    Subtitle { result: MediaSubtitleResult },
}

use crate::capability::FileSource;
use crate::media_concat::{MediaConcatRequest, MediaConcatResult};
use crate::media_cut::{MediaCutRequest, MediaCutResult};
use crate::media_decode::{MediaDecodeRequest, MediaDecodeResult};
use crate::media_encoder::VideoEncoderCapabilityReport;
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
    ProbeEncoders,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum MediaOpResult {
    Decode {
        result: MediaDecodeResult,
    },
    Cut {
        result: MediaCutResult,
    },
    Concat {
        result: MediaConcatResult,
    },
    Transition {
        result: MediaTransitionResult,
    },
    Overlay {
        result: MediaOverlayResult,
    },
    Subtitle {
        result: MediaSubtitleResult,
    },
    ProbeEncoders {
        report: VideoEncoderCapabilityReport,
    },
}

impl MediaOpRequest {
    pub fn input_sources(&self) -> Vec<&FileSource> {
        match self {
            Self::Decode { request } => vec![&request.source],
            Self::Cut { request } => vec![&request.source],
            Self::Concat { request } => request.sources.iter().collect(),
            Self::Transition { request } => vec![&request.first, &request.second],
            Self::Overlay { request } => vec![&request.source, &request.overlay],
            Self::Subtitle { request } => vec![&request.source],
            Self::ProbeEncoders => Vec::new(),
        }
    }

    pub fn output_path(&self) -> Option<&str> {
        match self {
            Self::Decode { .. } => None,
            Self::Cut { request } => Some(&request.output_path),
            Self::Concat { request } => Some(&request.output_path),
            Self::Transition { request } => Some(&request.output_path),
            Self::Overlay { request } => Some(&request.output_path),
            Self::Subtitle { request } => Some(&request.output_path),
            Self::ProbeEncoders => None,
        }
    }

    pub fn output_target(&self) -> &str {
        match self {
            Self::Decode { request } => &request.output_dir,
            Self::Cut { request } => &request.output_path,
            Self::Concat { request } => &request.output_path,
            Self::Transition { request } => &request.output_path,
            Self::Overlay { request } => &request.output_path,
            Self::Subtitle { request } => &request.output_path,
            Self::ProbeEncoders => "",
        }
    }

    pub fn input_sources_mut(&mut self) -> Vec<&mut FileSource> {
        match self {
            Self::Decode { request } => vec![&mut request.source],
            Self::Cut { request } => vec![&mut request.source],
            Self::Concat { request } => request.sources.iter_mut().collect(),
            Self::Transition { request } => vec![&mut request.first, &mut request.second],
            Self::Overlay { request } => vec![&mut request.source, &mut request.overlay],
            Self::Subtitle { request } => vec![&mut request.source],
            Self::ProbeEncoders => Vec::new(),
        }
    }

    pub fn set_output_path(&mut self, path: String) -> bool {
        match self {
            Self::Decode { .. } => return false,
            Self::Cut { request } => request.output_path = path,
            Self::Concat { request } => request.output_path = path,
            Self::Transition { request } => request.output_path = path,
            Self::Overlay { request } => request.output_path = path,
            Self::Subtitle { request } => request.output_path = path,
            Self::ProbeEncoders => return false,
        }
        true
    }
}

impl MediaOpResult {
    pub fn output_target(&self) -> &str {
        match self {
            Self::Decode { result } => &result.output_dir,
            Self::Cut { result } => &result.output_path,
            Self::Concat { result } => &result.output_path,
            Self::Transition { result } => &result.output_path,
            Self::Overlay { result } => &result.output_path,
            Self::Subtitle { result } => &result.output_path,
            Self::ProbeEncoders { .. } => "",
        }
    }
}

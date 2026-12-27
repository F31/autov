use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VideoEncoderKind {
    Software,
    HardwareCandidate,
    Platform,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct VideoEncoderProbe {
    pub encoder: String,
    pub kind: VideoEncoderKind,
    pub listed: bool,
    pub encode_probe_ok: Option<bool>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct VideoEncoderCapabilityReport {
    pub software_default: String,
    pub software_listed: bool,
    pub software_probe_ok: bool,
    pub encoders: Vec<VideoEncoderProbe>,
}

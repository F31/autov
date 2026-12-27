use crate::error::{CoreError, CoreResult, ErrorCode};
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VideoEncoderSelectionReason {
    SoftwareBaseline,
    HardwareCandidate,
    SoftwareFallback,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct VideoEncoderSelection {
    pub encoder: String,
    pub requested: Option<String>,
    pub fallback_used: bool,
    pub reason: VideoEncoderSelectionReason,
}

impl VideoEncoderCapabilityReport {
    pub fn select_h264_encoder(
        &self,
        preferred: Option<&str>,
    ) -> CoreResult<VideoEncoderSelection> {
        if !self.software_listed || !self.software_probe_ok {
            return Err(CoreError::new(
                ErrorCode::UnsupportedCapability,
                format!(
                    "software baseline encoder {} is not listed or failed its encode probe",
                    self.software_default
                ),
            ));
        }
        let requested = preferred.map(str::to_owned);
        let Some(preferred) = preferred else {
            return Ok(VideoEncoderSelection {
                encoder: self.software_default.clone(),
                requested,
                fallback_used: false,
                reason: VideoEncoderSelectionReason::SoftwareBaseline,
            });
        };
        if preferred == self.software_default {
            return Ok(VideoEncoderSelection {
                encoder: self.software_default.clone(),
                requested,
                fallback_used: false,
                reason: VideoEncoderSelectionReason::SoftwareBaseline,
            });
        }
        let preferred_probe_ok = self.encoders.iter().any(|entry| {
            entry.encoder == preferred
                && entry.kind != VideoEncoderKind::Software
                && entry.encode_probe_ok == Some(true)
        });
        if preferred_probe_ok {
            Ok(VideoEncoderSelection {
                encoder: preferred.to_owned(),
                requested,
                fallback_used: false,
                reason: VideoEncoderSelectionReason::HardwareCandidate,
            })
        } else {
            Ok(VideoEncoderSelection {
                encoder: self.software_default.clone(),
                requested,
                fallback_used: true,
                reason: VideoEncoderSelectionReason::SoftwareFallback,
            })
        }
    }
}

//! Reserved optional speech contract. It is intentionally not referenced by
//! the Base `Providers` container and is not a Base gate; Speech S freezes and
//! implements it in its own release change.

use crate::content::ContentHash;
use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};

pub const SPEECH_SYNTHESIZE_CAPABILITY: &str = "speech.synthesize";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpeechSynthesizeRequest {
    pub text: String,
    pub voice_id: String,
    pub language: String,
    pub output_path: String,
    pub format: String,
}

impl SpeechSynthesizeRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.text.trim().is_empty() {
            return Err(CoreError::invalid_input(
                "speech synthesis text must not be empty",
            ));
        }
        if self.voice_id.trim().is_empty() || self.language.trim().is_empty() {
            return Err(CoreError::invalid_input(
                "speech synthesis needs a voice_id and language",
            ));
        }
        if self.output_path.trim().is_empty() || self.format.trim().is_empty() {
            return Err(CoreError::invalid_input(
                "speech synthesis needs an output_path and format",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpeechSynthesizeResult {
    pub output_path: String,
    pub content_hash: ContentHash,
    pub media_type: String,
    pub byte_len: u64,
    #[serde(default)]
    pub duration_ms: Option<u64>,
}

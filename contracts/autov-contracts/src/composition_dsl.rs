use serde::{Deserialize, Serialize};

pub const COMPOSITION_DSL_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompositionDslDiagnostic {
    pub pointer: String,
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub suggestion: Option<String>,
}

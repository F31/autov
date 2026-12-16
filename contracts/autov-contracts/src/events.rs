//! Event envelope shared by transactional outbox records. Events are
//! notifications/audit evidence, never the authoritative business state.

use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};

pub const EVENT_SCHEMA_VERSION: u32 = 1;
pub const JOB_QUEUED_EVENT: &str = "job.queued";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventEnvelope {
    pub event_id: String,
    pub event_type: String,
    pub schema_version: u32,
    pub aggregate_type: String,
    pub aggregate_id: String,
    pub aggregate_version: u64,
    pub occurred_at_ms: i64,
    pub actor: String,
    #[serde(default)]
    pub run_context: Option<String>,
    #[serde(default)]
    pub causation_id: Option<String>,
    #[serde(default)]
    pub correlation_id: Option<String>,
    #[serde(default)]
    pub payload_ref: Option<String>,
}

impl EventEnvelope {
    pub fn validate(&self) -> CoreResult<()> {
        if self.event_id.trim().is_empty()
            || self.event_type.trim().is_empty()
            || self.aggregate_type.trim().is_empty()
            || self.aggregate_id.trim().is_empty()
            || self.actor.trim().is_empty()
        {
            return Err(CoreError::validation(
                "event envelope identifiers and actor must not be empty",
            ));
        }
        if self.schema_version == 0 {
            return Err(CoreError::validation(
                "event schema version must be positive",
            ));
        }
        Ok(())
    }
}

//! Versioned JSON Schema export for current Base capability inputs.
//!
//! The schemas are generated from the same Rust contract types used by the
//! providers; L2 disclosure does not maintain a second hand-written definition.

use crate::capability::{
    CapabilityId, LocalImportRequest, MediaComposeRequest, MediaProbeRequest, RenderSpec,
    SourceFetchRequest,
};
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::media_ops::MediaOpRequest;

pub fn capability_input_schema(capability_id: CapabilityId) -> CoreResult<serde_json::Value> {
    let schema = match capability_id {
        CapabilityId::Scene2DRender => schemars::schema_for!(RenderSpec),
        CapabilityId::MediaProbe => schemars::schema_for!(MediaProbeRequest),
        CapabilityId::MediaCompose => schemars::schema_for!(MediaComposeRequest),
        CapabilityId::MediaOps => schemars::schema_for!(MediaOpRequest),
        CapabilityId::SourceFetch => schemars::schema_for!(SourceFetchRequest),
        CapabilityId::ContentImport => schemars::schema_for!(LocalImportRequest),
    };
    serde_json::to_value(schema).map_err(|error| {
        CoreError::new(
            ErrorCode::Internal,
            format!("failed to serialize capability input schema: {error}"),
        )
        .with_stage("capability.schema")
    })
}

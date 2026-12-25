//! Restricted declarative composition DSL parser.
//!
//! The DSL is only a proposal format. Parsing never writes a Revision or Plan;
//! the resulting command batch still goes through the normal preview/apply/CAS
//! pipeline. Unsupported references are rejected with JSON pointers instead of
//! being silently interpreted or partially applied.

use crate::project::preview_commands_with_blobs;
use autov_contracts::composition_dsl::{CompositionDslDiagnostic, COMPOSITION_DSL_SCHEMA_VERSION};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{ProjectId, RevisionId};
use autov_contracts::ports::{BlobStore, UnitOfWork};
use autov_contracts::project::{CompositionCommand, PreviewCommandsRequest, PreviewCommandsResult};
use serde_json::Value;

pub fn parse_composition_dsl(source: &str) -> CoreResult<Vec<CompositionCommand>> {
    let value: Value = serde_json::from_str(source).map_err(|error| {
        diagnostics_error(vec![CompositionDslDiagnostic {
            pointer: "/".to_owned(),
            code: "invalid_json".to_owned(),
            message: error.to_string(),
            suggestion: Some("provide valid JSON following Composition DSL schema v1".to_owned()),
        }])
    })?;
    let Some(root) = value.as_object() else {
        return Err(diagnostics_error(vec![CompositionDslDiagnostic {
            pointer: "/".to_owned(),
            code: "invalid_schema".to_owned(),
            message: "composition DSL root must be an object".to_owned(),
            suggestion: Some("use an object with schema_version and commands fields".to_owned()),
        }]));
    };
    let mut diagnostics = Vec::new();
    match root.get("schema_version").and_then(Value::as_u64) {
        Some(value) if value == u64::from(COMPOSITION_DSL_SCHEMA_VERSION) => {}
        Some(value) => diagnostics.push(CompositionDslDiagnostic {
            pointer: "/schema_version".to_owned(),
            code: "unsupported_schema_version".to_owned(),
            message: format!("unsupported composition DSL schema version {value}"),
            suggestion: Some(format!(
                "use schema_version {}",
                COMPOSITION_DSL_SCHEMA_VERSION
            )),
        }),
        None => diagnostics.push(CompositionDslDiagnostic {
            pointer: "/schema_version".to_owned(),
            code: "missing_field".to_owned(),
            message: "schema_version must be an integer".to_owned(),
            suggestion: Some(format!(
                "set schema_version to {}",
                COMPOSITION_DSL_SCHEMA_VERSION
            )),
        }),
    }
    for key in root.keys() {
        match key.as_str() {
            "schema_version" | "commands" => {}
            "cues" => match root.get("cues").and_then(Value::as_array) {
                Some(cues) => {
                    for index in 0..cues.len() {
                        diagnostics.push(CompositionDslDiagnostic {
                            pointer: format!("/cues/{index}"),
                            code: "unresolved_cue".to_owned(),
                            message: "composition DSL references an unresolved cue".to_owned(),
                            suggestion: Some(
                                "resolve/create the cue through a command before referencing it"
                                    .to_owned(),
                            ),
                        });
                    }
                }
                None => diagnostics.push(CompositionDslDiagnostic {
                    pointer: "/cues".to_owned(),
                    code: "invalid_type".to_owned(),
                    message: "cues must be an array".to_owned(),
                    suggestion: Some("remove cues or provide an array".to_owned()),
                }),
            },
            "dataset_ref" => {
                if root.get("dataset_ref").map(Value::is_null) != Some(true) {
                    diagnostics.push(CompositionDslDiagnostic {
                        pointer: "/dataset_ref".to_owned(),
                        code: "unresolved_data_reference".to_owned(),
                        message: "composition DSL references an unresolved dataset".to_owned(),
                        suggestion: Some(
                            "bind data through a reviewed command before referencing it".to_owned(),
                        ),
                    });
                }
            }
            _ => diagnostics.push(CompositionDslDiagnostic {
                pointer: format!("/{key}"),
                code: "unknown_field".to_owned(),
                message: format!("unknown composition DSL field {key:?}"),
                suggestion: Some(
                    "remove the field; arbitrary code/expressions are not allowed".to_owned(),
                ),
            }),
        }
    }
    let commands_value = root.get("commands");
    let mut commands = Vec::new();
    match commands_value.and_then(Value::as_array) {
        Some(values) if values.is_empty() => diagnostics.push(CompositionDslDiagnostic {
            pointer: "/commands".to_owned(),
            code: "empty_command_batch".to_owned(),
            message: "composition DSL must contain at least one command".to_owned(),
            suggestion: Some("add at least one CompositionCommand".to_owned()),
        }),
        Some(values) => {
            for (index, value) in values.iter().enumerate() {
                match serde_json::from_value::<CompositionCommand>(value.clone()) {
                    Ok(command) => commands.push(command),
                    Err(error) => {
                        diagnostics.push(serde_diagnostic(&format!("/commands/{index}"), &error))
                    }
                }
            }
        }
        None => diagnostics.push(CompositionDslDiagnostic {
            pointer: "/commands".to_owned(),
            code: "missing_field".to_owned(),
            message: "commands must be a non-empty array".to_owned(),
            suggestion: Some("provide an array of typed CompositionCommand objects".to_owned()),
        }),
    }
    if diagnostics.is_empty() {
        Ok(commands)
    } else {
        Err(diagnostics_error(diagnostics))
    }
}

pub fn preview_composition_dsl(
    uow: &mut dyn UnitOfWork,
    blobs: &dyn BlobStore,
    project_id: &ProjectId,
    base_revision_id: &RevisionId,
    source: &str,
) -> CoreResult<PreviewCommandsResult> {
    let commands = parse_composition_dsl(source)?;
    preview_commands_with_blobs(
        uow,
        blobs,
        &PreviewCommandsRequest {
            project_id: project_id.clone(),
            base_revision_id: base_revision_id.clone(),
            commands,
        },
    )
}

fn serde_diagnostic(pointer: &str, error: &serde_json::Error) -> CompositionDslDiagnostic {
    let message = error.to_string();
    for (marker, code) in [
        ("missing field `", "missing_field"),
        ("unknown field `", "unknown_field"),
    ] {
        if let Some((_, after)) = message.split_once(marker) {
            if let Some((field, _)) = after.split_once('`') {
                return CompositionDslDiagnostic {
                    pointer: format!("{pointer}/{field}"),
                    code: code.to_owned(),
                    message,
                    suggestion: Some("fix or remove the referenced command field".to_owned()),
                };
            }
        }
    }
    CompositionDslDiagnostic {
        pointer: pointer.to_owned(),
        code: "invalid_command".to_owned(),
        message,
        suggestion: Some("use a supported CompositionCommand shape".to_owned()),
    }
}

fn diagnostics_error(diagnostics: Vec<CompositionDslDiagnostic>) -> CoreError {
    CoreError::new(
        ErrorCode::ValidationFailed,
        "composition DSL proposal failed validation",
    )
    .with_stage("composition.dsl")
    .with_suggestion("fix all reported JSON pointer diagnostics and retry")
    .with_details(serde_json::json!({ "diagnostics": diagnostics }))
}

use crate::service::HostService;
use autov_contracts::api::{HostRequest, HostResponse};
use autov_contracts::error::{CoreError, ErrorCode};
use autov_contracts::ids::JobId;
use autov_contracts::mcp::{
    mcp_high_level_tool_catalog, McpJobPollingHandle, McpToolCall, McpToolOutcome,
    MCP_PROTOCOL_VERSION,
};
use serde::Deserialize;
use serde_json::{json, Value};

pub trait McpHostHandler: Send + Sync {
    fn handle_host_request(&self, request: HostRequest) -> HostResponse;
}

impl McpHostHandler for HostService {
    fn handle_host_request(&self, request: HostRequest) -> HostResponse {
        self.handle(request)
    }
}

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    jsonrpc: String,
    #[serde(default)]
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Option<Value>,
}

#[derive(Debug)]
struct RpcError {
    code: i32,
    message: String,
}

impl RpcError {
    fn invalid_params(message: impl Into<String>) -> Self {
        Self {
            code: -32602,
            message: message.into(),
        }
    }
}

fn error_response(id: Option<Value>, code: i32, message: &str) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id.unwrap_or(Value::Null),
        "error": { "code": code, "message": message }
    })
    .to_string()
}

pub fn handle_mcp_line(host: &dyn McpHostHandler, line: &str) -> Option<String> {
    let request: JsonRpcRequest = match serde_json::from_str(line) {
        Ok(request) => request,
        Err(error) => {
            return Some(error_response(
                None,
                -32700,
                &format!("invalid JSON-RPC request: {error}"),
            ))
        }
    };
    if request.jsonrpc != "2.0" {
        return request
            .id
            .map(|id| error_response(Some(id), -32600, "jsonrpc must be \"2.0\""));
    }
    let id = request.id.clone();
    let result = dispatch(host, &request);
    match (id, result) {
        (None, _) => None,
        (Some(id), Ok(result)) => {
            Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string())
        }
        (Some(id), Err(error)) => Some(error_response(Some(id), error.code, &error.message)),
    }
}

fn dispatch(host: &dyn McpHostHandler, request: &JsonRpcRequest) -> Result<Value, RpcError> {
    match request.method.as_str() {
        "initialize" => {
            let protocol_version = MCP_PROTOCOL_VERSION;
            Ok(json!({
                "protocolVersion": protocol_version,
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false }
                },
                "serverInfo": { "name": "autov", "version": env!("CARGO_PKG_VERSION") }
            }))
        }
        "notifications/initialized" => Ok(Value::Null),
        "ping" => Ok(json!({})),
        "tools/list" => {
            let tools = mcp_high_level_tool_catalog()
                .into_iter()
                .map(|tool| {
                    json!({
                        "name": tool.name,
                        "description": tool.summary,
                        "inputSchema": tool_input_schema(&tool.name)
                    })
                })
                .collect::<Vec<_>>();
            Ok(json!({ "tools": tools }))
        }
        "tools/call" => call_tool(host, request.params.as_ref()),
        "resources/list" => Ok(json!({
            "resources": [{
                "uri": "autov://capability-registry",
                "name": "Current capability registry",
                "description": "Current declared/installed capability health snapshot",
                "mimeType": "application/json"
            }]
        })),
        "resources/read" => read_resource(host, request.params.as_ref()),
        "resources/templates/list" => Ok(json!({
            "resourceTemplates": [{
                "uriTemplate": "autov://jobs/{job_id}",
                "name": "Job view",
                "description": "Current structured job state by job id",
                "mimeType": "application/json"
            }]
        })),
        other => Err(RpcError {
            code: -32601,
            message: format!("method not found: {other}"),
        }),
    }
}

pub fn mcp_tool_input_schema(name: &str) -> Value {
    tool_input_schema(name)
}

fn recipe_asset_ref_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "asset_id": {"type": "string"},
            "content_hash": {"type": "string"}
        },
        "required": ["asset_id", "content_hash"]
    })
}

fn slot_assignment_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "pack_id": {"type": "string"},
            "version": {"type": "string"},
            "component_id": {"type": "string"},
            "slot_name": {"type": "string"},
            "value": {
                "oneOf": [
                    {
                        "type": "object",
                        "properties": {
                            "kind": {"const": "text"},
                            "text": {"type": "string"}
                        },
                        "required": ["kind", "text"]
                    },
                    {
                        "type": "object",
                        "properties": {
                            "kind": {"const": "number"},
                            "value": {"type": "number"}
                        },
                        "required": ["kind", "value"]
                    },
                    {
                        "type": "object",
                        "properties": {
                            "kind": {"const": "boolean"},
                            "value": {"type": "boolean"}
                        },
                        "required": ["kind", "value"]
                    },
                    {
                        "type": "object",
                        "properties": {
                            "kind": {"const": "asset"},
                            "asset": recipe_asset_ref_schema()
                        },
                        "required": ["kind", "asset"]
                    }
                ]
            }
        },
        "required": ["pack_id", "version", "component_id", "slot_name", "value"]
    })
}

fn branch_selection_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "branch_id": {"type": "string"},
            "asset": recipe_asset_ref_schema()
        },
        "required": ["branch_id", "asset"]
    })
}

fn tool_input_schema(name: &str) -> Value {
    let slot_assignment = slot_assignment_schema();
    let branch_selection = branch_selection_schema();
    match name {
        "list_projects" => json!({
            "type": "object",
            "properties": {
                "workspace_id": {"type": "string"},
                "actor_id": {"type": "string"},
                "states": {"type": "array", "items": {"type": "string"}},
                "drafts_only": {"type": "boolean"}
            },
            "required": ["workspace_id", "actor_id"]
        }),
        "resume_project" => json!({
            "type": "object",
            "properties": {
                "workspace_id": {"type": "string"},
                "project_id": {"type": "string"},
                "actor_id": {"type": "string"}
            },
            "required": ["workspace_id", "project_id", "actor_id"]
        }),
        "create_project" => json!({
            "type": "object",
            "properties": {
                "workspace_id": {"type": "string"},
                "project_id": {"type": "string"},
                "name": {"type": "string"},
                "goal": {"type": "object"},
                "initial_composition": {"type": "object"},
                "actor": {"type": "string"}
            },
            "required": ["workspace_id", "name", "goal"]
        }),
        "save_draft" => json!({
            "type": "object",
            "properties": {
                "workspace_id": {"type": "string"},
                "project_id": {"type": "string"},
                "actor_id": {"type": "string"},
                "kind": {"type": "string"},
                "target": {"type": "object"},
                "base_revision_id": {"type": "string"},
                "expected_seq": {"type": "integer"},
                "payload": {},
                "asset_refs": {"type": "array", "items": {"type": "object"}},
                "request_key": {"type": "string"}
            },
            "required": ["workspace_id", "project_id", "actor_id", "kind", "target", "base_revision_id", "expected_seq", "payload", "request_key"]
        }),
        "preview_change" => json!({
            "type": "object",
            "properties": {
                "workspace_id": {"type": "string"},
                "project_id": {"type": "string"},
                "actor_id": {"type": "string"},
                "base_revision_id": {"type": "string"},
                "targets": {"type": "array", "items": {"type": "object"}},
                "input_drafts": {"type": "array", "items": {"type": "string"}},
                "commands": {"type": "array", "items": {"type": "object"}}
            },
            "required": ["workspace_id", "project_id", "actor_id", "base_revision_id", "targets", "commands"]
        }),
        "adopt_proposal" => json!({
            "type": "object",
            "properties": {
                "workspace_id": {"type": "string"},
                "project_id": {"type": "string"},
                "actor_id": {"type": "string"},
                "proposal_id": {"type": "string"},
                "expected_base_revision_id": {"type": "string"},
                "expected_input_drafts": {"type": "array", "items": {"type": "object"}},
                "idempotency_key": {"type": "string"}
            },
            "required": ["workspace_id", "project_id", "actor_id", "proposal_id", "expected_base_revision_id", "idempotency_key"]
        }),
        "apply_commands" => json!({
            "type": "object",
            "properties": {
                "project_id": {"type": "string"},
                "base_revision_id": {"type": "string"},
                "idempotency_key": {"type": "string"},
                "commands": {"type": "array", "items": {"type": "object"}},
                "actor": {"type": "string"}
            },
            "required": ["project_id", "base_revision_id", "idempotency_key", "commands"]
        }),
        "list_checks" | "recheck" => json!({
            "type": "object",
            "properties": {
                "workspace_id": {"type": "string"},
                "project_id": {"type": "string"},
                "actor_id": {"type": "string"},
                "revision_id": {"type": "string"},
                "scopes": {"type": "array", "items": {"type": "string"}}
            },
            "required": ["workspace_id", "project_id", "actor_id"]
        }),
        "build_context_bundle" => json!({
            "type": "object",
            "properties": {
                "project_id": {"type": "string"},
                "revision_id": {"type": "string"},
                "token_budget": {"type": "integer", "minimum": 1},
                "query": {"type": "string", "maxLength": 200},
                "actor_id": {"type": "string"},
                "tool_schema_candidates": {
                    "type": "array",
                    "maxItems": 64,
                    "items": {"type": "string"}
                },
                "candidates": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "item_id": {"type": "string"},
                            "source": {
                                "type": "object",
                                "properties": {
                                    "source_kind": {"type": "string"},
                                    "source_id": {"type": "string"},
                                    "version": {"type": "string"},
                                    "reason": {"type": "string"},
                                    "content_hash": {"type": "string"},
                                    "project_id": {"type": "string"}
                                },
                                "required": ["source_kind", "source_id", "version", "reason", "content_hash"]
                            },
                            "content": {"type": "string"},
                            "token_count": {"type": "integer", "minimum": 1},
                            "hard_constraint": {"type": "boolean"},
                            "authorized": {"type": "boolean"},
                            "priority": {"type": "integer", "minimum": 0, "maximum": 255}
                        },
                        "required": ["item_id", "source", "content", "token_count", "hard_constraint"]
                    }
                }
            },
            "required": ["project_id", "revision_id", "token_budget", "candidates"]
        }),
        "resolve_semantic_target" => json!({
            "type": "object",
            "properties": {
                "query": {"type": "object"},
                "declarations": {"type": "array", "items": {"type": "object"}}
            },
            "required": ["query"]
        }),
        "resolve_component_semantic_target" => json!({
            "type": "object",
            "properties": {
                "query": {"type": "object"}
            },
            "required": ["query"]
        }),
        "compare_component_semantic_versions" => json!({
            "type": "object",
            "properties": {
                "pack_id": {"type": "string"},
                "from_version": {"type": "string"},
                "to_version": {"type": "string"}
            },
            "required": ["pack_id", "from_version", "to_version"]
        }),
        "get_job_observation" => json!({
            "type": "object",
            "properties": {
                "scope": {"type": "object"},
                "job_id": {"type": "string"},
                "max_evidence_refs": {"type": "integer", "minimum": 0}
            },
            "required": ["scope", "job_id"]
        }),
        "get_acceptance_observation" => json!({
            "type": "object",
            "properties": {
                "scope": {"type": "object"},
                "job_id": {"type": "string"},
                "max_evidence_refs": {"type": "integer", "minimum": 0}
            },
            "required": ["scope", "job_id"]
        }),
        "get_import_observation" => json!({
            "type": "object",
            "properties": {
                "scope": {"type": "object"},
                "job_id": {"type": "string"},
                "max_evidence_refs": {"type": "integer", "minimum": 0}
            },
            "required": ["scope", "job_id"]
        }),
        "get_execution_observation" => json!({
            "type": "object",
            "properties": {
                "scope": {"type": "object"},
                "job_id": {"type": "string"},
                "max_evidence_refs": {"type": "integer", "minimum": 0}
            },
            "required": ["scope", "job_id"]
        }),
        "get_preview_observation" => json!({
            "type": "object",
            "properties": {
                "scope": {"type": "object"},
                "proposal_id": {"type": "string"},
                "max_evidence_refs": {"type": "integer", "minimum": 0}
            },
            "required": ["scope", "proposal_id"]
        }),
        "get_issue_observation" => json!({
            "type": "object",
            "properties": {
                "scope": {"type": "object"},
                "revision_id": {"type": "string"},
                "scopes": {"items": {"type": "string"}, "type": "array"},
                "max_evidence_refs": {"type": "integer", "minimum": 0}
            },
            "required": ["scope"]
        }),
        "get_artifact_observation" => json!({
            "type": "object",
            "properties": {
                "scope": {"type": "object"},
                "job_id": {"type": "string"},
                "max_evidence_refs": {"type": "integer", "minimum": 0}
            },
            "required": ["scope", "job_id"]
        }),
        "get_observation_detail" => json!({
            "type": "object",
            "properties": {
                "scope": {"type": "object"},
                "subject_kind": {
                    "type": "string",
                    "enum": [
                        "job",
                        "execution_record",
                        "issue_record",
                        "change_impact_preview",
                        "artifact_manifest",
                        "import_report",
                        "acceptance_report"
                    ]
                },
                "subject_id": {"type": "string"},
                "revision_id": {"type": "string"},
                "scopes": {"items": {"type": "string"}, "type": "array"}
            },
            "required": ["scope", "subject_kind", "subject_id"]
        }),
        "list_user_preferences" => json!({
            "type": "object",
            "properties": {
                "actor_id": {"type": "string"}
            }
        }),
        "save_user_preference" => json!({
            "type": "object",
            "properties": {
                "preference_id": {"type": "string"},
                "actor_id": {"type": "string"},
                "key": {"type": "string"},
                "value": {"type": "string"},
                "enabled": {"type": "boolean"}
            },
            "required": ["preference_id", "actor_id", "key", "value"]
        }),
        "delete_user_preference" => json!({
            "type": "object",
            "properties": {
                "preference_id": {"type": "string"}
            },
            "required": ["preference_id"]
        }),
        "get_experience_statistics" => json!({
            "type": "object",
            "properties": {
                "project_id": {"type": "string"}
            },
            "required": ["project_id"]
        }),
        "create_probe_plan" => json!({
            "type": "object",
            "properties": {"source_path": {"type": "string"}},
            "required": ["source_path"]
        }),
        "create_production_plan" => json!({
            "type": "object",
            "properties": {
                "project_id": {"type": "string"},
                "revision_id": {"type": "string"},
                "fps": {"type": "object"},
                "fonts": {"type": "array", "items": {"type": "object"}},
                "video_codec": {"type": "string"}
            },
            "required": ["project_id", "fps", "fonts"]
        }),
        "create_media_op_plan" => json!({
            "type": "object",
            "properties": {"request": {"type": "object"}},
            "required": ["request"]
        }),
        "create_import_plan" => json!({
            "type": "object",
            "properties": {
                "url": {"type": "string"},
                "purpose": {"type": "string"},
                "access_right_confirmed": {"type": "boolean"},
                "use_right_confirmed": {"type": "boolean"},
                "declarant": {"type": "string"},
                "max_bytes": {"type": "integer"},
                "acquired_at_ms": {"type": "integer"}
            },
            "required": ["url", "purpose", "access_right_confirmed", "use_right_confirmed", "declarant", "max_bytes", "acquired_at_ms"]
        }),
        "create_local_import_plan" => json!({
            "type": "object",
            "properties": {
                "source_path": {"type": "string"},
                "purpose": {"type": "string"},
                "access_right_confirmed": {"type": "boolean"},
                "use_right_confirmed": {"type": "boolean"},
                "declarant": {"type": "string"},
                "max_bytes": {"type": "integer"},
                "acquired_at_ms": {"type": "integer"},
                "dataset": {"type": "object"}
            },
            "required": ["source_path", "purpose", "access_right_confirmed", "use_right_confirmed", "declarant", "max_bytes", "acquired_at_ms"]
        }),
        "get_plan" | "get_approval_snapshot" => json!({
            "type": "object",
            "properties": {"plan_id": {"type": "string"}},
            "required": ["plan_id"]
        }),
        "get_revision" => json!({
            "type": "object",
            "properties": {"revision_id": {"type": "string"}},
            "required": ["revision_id"]
        }),
        "create_acceptance_report" | "get_acceptance_report" => json!({
            "type": "object",
            "properties": {"job_id": {"type": "string"}},
            "required": ["job_id"]
        }),
        "start_production" | "start_job" => json!({
            "type": "object",
            "properties": {
                "plan_id": {"type": "string"},
                "actor": {"type": "string"},
                "idempotency_key": {"type": "string"},
                "grant_ids": {"type": "array", "items": {"type": "string"}}
            },
            "required": ["plan_id", "actor", "idempotency_key"]
        }),
        "get_job" | "get_job_result" => json!({
            "type": "object",
            "properties": {"job_id": {"type": "string"}},
            "required": ["job_id"]
        }),
        "cancel_job" => json!({
            "type": "object",
            "properties": {"job_id": {"type": "string"}},
            "required": ["job_id"]
        }),
        "list_project_jobs" => json!({
            "type": "object",
            "properties": {
                "workspace_id": {"type": "string"},
                "project_id": {"type": "string"}
            },
            "required": ["workspace_id", "project_id"]
        }),
        "get_artifact_reference" => json!({
            "type": "object",
            "properties": {"artifact_id": {"type": "string"}},
            "required": ["artifact_id"]
        }),
        "get_capability_disclosure" => json!({
            "type": "object",
            "properties": {
                "capability_id": {"type": "string"},
                "level": {"type": "string"},
                "expected_version": {"type": "string"},
                "expected_build_hash": {"type": "string"}
            },
            "required": ["capability_id", "level"]
        }),
        "find_recipe_candidates" => json!({
            "type": "object",
            "properties": {
                "scenario_tags": {"type": "array", "items": {"type": "string"}},
                "available_inputs": {"type": "array", "items": {"type": "string"}},
                "available_features": {"type": "array", "items": {"type": "string"}}
            },
            "required": ["scenario_tags", "available_inputs", "available_features"]
        }),
        "select_recipe" => json!({
            "type": "object",
            "properties": {
                "actor_id": {"type": "string"},
                "scenario_tags": {"type": "array", "items": {"type": "string"}},
                "available_inputs": {"type": "array", "items": {"type": "string"}},
                "available_features": {"type": "array", "items": {"type": "string"}}
            },
            "required": ["actor_id", "scenario_tags", "available_inputs", "available_features"]
        }),
        "plan_recipe" => json!({
            "type": "object",
            "properties": {
                "workspace_id": {"type": "string"},
                "project_id": {"type": "string"},
                "actor_id": {"type": "string"},
                "base_revision_id": {"type": "string"},
                "scenario_tags": {"type": "array", "items": {"type": "string"}},
                "available_inputs": {"type": "array", "items": {"type": "string"}},
                "available_features": {"type": "array", "items": {"type": "string"}},
                "slot_assignments": {"type": "array", "items": slot_assignment},
                "branch_selections": {"type": "array", "items": branch_selection}
            },
            "required": [
                "workspace_id",
                "project_id",
                "actor_id",
                "base_revision_id",
                "scenario_tags",
                "available_inputs",
                "available_features",
                "slot_assignments"
            ]
        }),
        "recipe_preparation_requirements" => json!({
            "type": "object",
            "properties": {
                "recipe_id": {"type": "string"},
                "version": {"type": "string"},
                "available_inputs": {"type": "array", "items": {"type": "string"}},
                "available_features": {"type": "array", "items": {"type": "string"}},
                "slot_assignments": {"type": "array", "items": slot_assignment}
            },
            "required": ["recipe_id", "version"]
        }),
        "resolve_recipe_slots" => json!({
            "type": "object",
            "properties": {
                "recipe_id": {"type": "string"},
                "version": {"type": "string"},
                "assignments": {"type": "array", "items": slot_assignment}
            },
            "required": ["recipe_id", "version"]
        }),
        "preview_recipe_proposal" => json!({
            "type": "object",
            "properties": {
                "workspace_id": {"type": "string"},
                "project_id": {"type": "string"},
                "actor_id": {"type": "string"},
                "base_revision_id": {"type": "string"},
                "recipe_id": {"type": "string"},
                "recipe_version": {"type": "string"},
                "slot_assignments": {"type": "array", "items": slot_assignment},
                "branch_selections": {"type": "array", "items": branch_selection}
            },
            "required": [
                "workspace_id",
                "project_id",
                "actor_id",
                "base_revision_id",
                "recipe_id",
                "recipe_version"
            ]
        }),
        _ => json!({"type": "object"}),
    }
}

fn read_resource(host: &dyn McpHostHandler, params: Option<&Value>) -> Result<Value, RpcError> {
    let params =
        params.ok_or_else(|| RpcError::invalid_params("resources/read requires params"))?;
    let uri = params
        .get("uri")
        .and_then(Value::as_str)
        .ok_or_else(|| RpcError::invalid_params("resources/read requires string uri"))?;
    if let Some(raw_job_id) = uri.strip_prefix("autov://jobs/") {
        let job_id = JobId::new(raw_job_id)
            .map_err(|error| RpcError::invalid_params(format!("invalid job resource: {error}")))?;
        return match host.handle_host_request(HostRequest::GetJob { job_id }) {
            HostResponse::Job(Some(job)) => {
                let text = serde_json::to_string(&job).map_err(|error| RpcError {
                    code: -32603,
                    message: format!("could not serialize job: {error}"),
                })?;
                Ok(json!({
                    "contents": [{
                        "uri": uri,
                        "mimeType": "application/json",
                        "text": text
                    }]
                }))
            }
            HostResponse::Job(None) => Err(RpcError::invalid_params(format!(
                "job resource not found: {uri}"
            ))),
            HostResponse::Error(error) if error.code == ErrorCode::NotFound => Err(
                RpcError::invalid_params(format!("job resource not found: {uri}")),
            ),
            HostResponse::Error(error) => Err(RpcError {
                code: -32603,
                message: error.message,
            }),
            _ => Err(RpcError {
                code: -32603,
                message: "host returned an unexpected response for job resource".to_owned(),
            }),
        };
    }
    if uri != "autov://capability-registry" {
        return Err(RpcError::invalid_params(format!(
            "unknown MCP resource: {uri}"
        )));
    }
    match host.handle_host_request(HostRequest::GetCapabilityRegistry) {
        HostResponse::CapabilityRegistry(snapshot) => {
            let text = serde_json::to_string(&snapshot).map_err(|error| RpcError {
                code: -32603,
                message: format!("could not serialize capability registry: {error}"),
            })?;
            Ok(json!({
                "contents": [{
                    "uri": uri,
                    "mimeType": "application/json",
                    "text": text
                }]
            }))
        }
        HostResponse::Error(error) => Err(RpcError {
            code: -32603,
            message: error.message,
        }),
        _ => Err(RpcError {
            code: -32603,
            message: "host returned an unexpected response for capability registry".to_owned(),
        }),
    }
}

fn call_tool(host: &dyn McpHostHandler, params: Option<&Value>) -> Result<Value, RpcError> {
    let params = params.ok_or_else(|| RpcError::invalid_params("tools/call requires params"))?;
    let call: McpToolCall = serde_json::from_value(params.clone())
        .map_err(|error| RpcError::invalid_params(format!("invalid tools/call params: {error}")))?;
    let request = match autov_contracts::tool_gateway::authorize_mcp_tool_call(&call) {
        Ok(request) => request,
        Err(error) => return Ok(tool_result(McpToolOutcome::Error { error })),
    };
    let response = host.handle_host_request(request);
    let outcome = host_response_outcome(response);
    Ok(tool_result(outcome))
}

fn host_response_outcome(response: HostResponse) -> McpToolOutcome {
    match response {
        HostResponse::Error(error) => McpToolOutcome::Error { error },
        HostResponse::JobStarted(started) => McpToolOutcome::Job {
            handle: McpJobPollingHandle::polling(started.job.job_id),
        },
        other => match serde_json::to_value(other) {
            Ok(data) => McpToolOutcome::Data { data },
            Err(error) => McpToolOutcome::Error {
                error: CoreError::new(
                    ErrorCode::Internal,
                    format!("could not serialize host response: {error}"),
                ),
            },
        },
    }
}

fn tool_result(outcome: McpToolOutcome) -> Value {
    let is_error = matches!(outcome, McpToolOutcome::Error { .. });
    let text = match &outcome {
        McpToolOutcome::Data { data } => data.to_string(),
        McpToolOutcome::Job { handle } => format!("job:{}", handle.job_id),
        McpToolOutcome::Resource { reference } => reference.uri.clone(),
        McpToolOutcome::Error { error } => error.message.clone(),
    };
    json!({
        "content": [{ "type": "text", "text": text }],
        "structuredContent": outcome,
        "isError": is_error
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use autov_contracts::ids::JobId;

    struct DummyHost;

    impl McpHostHandler for DummyHost {
        fn handle_host_request(&self, request: HostRequest) -> HostResponse {
            match request {
                HostRequest::GetJob { job_id } => HostResponse::Error(CoreError::not_found(
                    format!("job {} not found", job_id.as_str()),
                )),
                HostRequest::StartProduction(_) => HostResponse::Error(CoreError::new(
                    ErrorCode::AuthorizationRequired,
                    "non-local or charged plans require an ApprovalGrant",
                )),
                _ => HostResponse::Error(CoreError::new(
                    ErrorCode::UnsupportedOperation,
                    "dummy host",
                )),
            }
        }
    }

    fn response(line: &str) -> Value {
        serde_json::from_str(&handle_mcp_line(&DummyHost, line).expect("response"))
            .expect("response json")
    }

    #[test]
    fn initialize_and_tools_list_are_stable_high_level_responses() {
        let initialized = response(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
        );
        assert_eq!(initialized["result"]["protocolVersion"], "2025-06-18");
        let unsupported = response(
            r#"{"jsonrpc":"2.0","id":7,"method":"initialize","params":{"protocolVersion":"2099-01-01"}}"#,
        );
        assert_eq!(unsupported["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(
            initialized["result"]["capabilities"]["tools"]["listChanged"],
            false
        );
        assert_eq!(
            initialized["result"]["capabilities"]["resources"]["listChanged"],
            false
        );
        assert!(initialized["result"]["capabilities"].get("tasks").is_none());
        let listed = response(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
        let tools = listed["result"]["tools"].as_array().expect("tools array");
        assert_eq!(tools.len(), 49);
        assert!(tools
            .iter()
            .all(|tool| tool["inputSchema"]["type"] == "object"));
        assert!(tools.iter().any(|tool| tool["name"] == "get_job"));
        assert!(!tools.iter().any(|tool| tool["name"] == "execute"));
        let start = tools
            .iter()
            .find(|tool| tool["name"] == "start_production")
            .expect("start_production schema");
        assert!(start["inputSchema"]["required"]
            .as_array()
            .expect("required array")
            .iter()
            .any(|field| field == "plan_id"));
        let get_job = tools
            .iter()
            .find(|tool| tool["name"] == "get_job")
            .expect("get_job schema");
        assert_eq!(get_job["inputSchema"]["required"][0], "job_id");
        let resources = response(r#"{"jsonrpc":"2.0","id":5,"method":"resources/list"}"#);
        assert_eq!(
            resources["result"]["resources"][0]["uri"],
            "autov://capability-registry"
        );
        let unknown = response(
            r#"{"jsonrpc":"2.0","id":6,"method":"resources/read","params":{"uri":"autov://unknown"}}"#,
        );
        assert_eq!(unknown["error"]["code"], -32602);
        let templates = response(r#"{"jsonrpc":"2.0","id":8,"method":"resources/templates/list"}"#);
        assert_eq!(
            templates["result"]["resourceTemplates"][0]["uriTemplate"],
            "autov://jobs/{job_id}"
        );
        let missing_job = response(
            r#"{"jsonrpc":"2.0","id":9,"method":"resources/read","params":{"uri":"autov://jobs/job-missing"}}"#,
        );
        assert_eq!(missing_job["error"]["code"], -32602);
    }

    #[test]
    fn tools_call_maps_job_request_and_preserves_structured_error() {
        let job_id = JobId::new("job-mcp-jsonrpc").expect("job id");
        let line = json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "get_job", "arguments": { "job_id": job_id.as_str() } }
        })
        .to_string();
        let value = response(&line);
        assert_eq!(value["result"]["isError"], true);
        assert_eq!(value["result"]["structuredContent"]["kind"], "error");
        assert_eq!(
            value["result"]["structuredContent"]["error"]["code"],
            "not_found"
        );
    }

    #[test]
    fn tools_call_start_production_preserves_authorization_required_error() {
        let line = json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "tools/call",
            "params": {
                "name": "start_production",
                "arguments": {
                    "plan_id": "plan-needs-approval",
                    "actor": "external-agent",
                    "idempotency_key": "mcp-auth-1",
                    "grant_ids": []
                }
            }
        })
        .to_string();
        let value = response(&line);
        assert_eq!(value["result"]["isError"], true);
        assert_eq!(
            value["result"]["structuredContent"]["error"]["code"],
            "authorization_required"
        );
        assert_eq!(
            value["result"]["structuredContent"]["error"]["retryable"],
            false
        );
    }

    #[test]
    fn job_started_maps_to_default_job_polling_handle() {
        use autov_contracts::api::{HostResponse, JobStarted};
        use autov_contracts::content::ContentHash;
        use autov_contracts::ids::PlanId;
        use autov_contracts::job::{Job, JobKind, JobProgress, JobState};

        let job_id = JobId::new("job-mcp-started").expect("job id");
        let started = HostResponse::JobStarted(JobStarted {
            job: Job {
                job_id: job_id.clone(),
                plan_id: PlanId::new("plan-mcp-started").expect("plan id"),
                plan_hash: ContentHash::from_bytes(b"plan-mcp-started"),
                kind: JobKind::Production,
                state: JobState::Queued,
                progress: JobProgress::default(),
                cancel_requested: false,
                aggregate_version: 1,
                created_at_ms: 1,
                updated_at_ms: 1,
                terminal_reason: None,
            },
            created: true,
        });
        match host_response_outcome(started) {
            McpToolOutcome::Job { handle } => {
                assert_eq!(handle.job_id, job_id);
                assert_eq!(
                    handle.task_mode,
                    autov_contracts::mcp::McpTaskMode::JobIdPolling
                );
                assert_eq!(handle.query_tool, "get_job");
                assert_eq!(handle.result_tool, "get_job_result");
                assert_eq!(handle.poll_after_ms, 1_000);
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
    }

    #[test]
    fn unknown_method_and_notifications_follow_json_rpc() {
        let value = response(r#"{"jsonrpc":"2.0","id":4,"method":"tools/execute"}"#);
        assert_eq!(value["error"]["code"], -32601);
        let notification = handle_mcp_line(
            &DummyHost,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        );
        assert!(notification.is_none());
    }
}

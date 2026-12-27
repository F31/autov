use crate::service::HostService;
use autov_contracts::api::{HostRequest, HostResponse};
use autov_contracts::error::{CoreError, ErrorCode};
use autov_contracts::mcp::{
    mcp_high_level_tool_catalog, McpJobPollingHandle, McpToolCall, McpToolOutcome,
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
        return request.id.map(|id| {
            error_response(Some(id), -32600, "jsonrpc must be \"2.0\"")
        });
    }
    let id = request.id.clone();
    let result = dispatch(host, &request);
    match (id, result) {
        (None, _) => None,
        (Some(id), Ok(result)) => {
            Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string())
        }
        (Some(id), Err(error)) => Some(error_response(
            Some(id),
            error.code,
            &error.message,
        )),
    }
}

fn dispatch(host: &dyn McpHostHandler, request: &JsonRpcRequest) -> Result<Value, RpcError> {
    match request.method.as_str() {
        "initialize" => {
            let protocol_version = request
                .params
                .as_ref()
                .and_then(|params| params.get("protocolVersion"))
                .and_then(Value::as_str)
                .filter(|version| !version.is_empty())
                .unwrap_or("2025-06-18");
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
                        "inputSchema": { "type": "object", "additionalProperties": true }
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
        other => Err(RpcError {
            code: -32601,
            message: format!("method not found: {other}"),
        }),
    }
}

fn read_resource(host: &dyn McpHostHandler, params: Option<&Value>) -> Result<Value, RpcError> {
    let params = params.ok_or_else(|| RpcError::invalid_params("resources/read requires params"))?;
    let uri = params
        .get("uri")
        .and_then(Value::as_str)
        .ok_or_else(|| RpcError::invalid_params("resources/read requires string uri"))?;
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
    let request = match call.to_host_request() {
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
        assert_eq!(initialized["result"]["capabilities"]["tools"]["listChanged"], false);
        assert_eq!(
            initialized["result"]["capabilities"]["resources"]["listChanged"],
            false
        );
        let listed = response(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
        let tools = listed["result"]["tools"].as_array().expect("tools array");
        assert_eq!(tools.len(), 13);
        assert!(tools.iter().all(|tool| tool["inputSchema"]["type"] == "object"));
        assert!(tools.iter().any(|tool| tool["name"] == "get_job"));
        assert!(!tools.iter().any(|tool| tool["name"] == "execute"));
        let resources = response(r#"{"jsonrpc":"2.0","id":5,"method":"resources/list"}"#);
        assert_eq!(
            resources["result"]["resources"][0]["uri"],
            "autov://capability-registry"
        );
        let unknown = response(
            r#"{"jsonrpc":"2.0","id":6,"method":"resources/read","params":{"uri":"autov://unknown"}}"#,
        );
        assert_eq!(unknown["error"]["code"], -32602);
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
        assert_eq!(value["result"]["structuredContent"]["error"]["code"], "not_found");
    }

    #[test]
    fn unknown_method_and_notifications_follow_json_rpc() {
        let value = response(r#"{"jsonrpc":"2.0","id":4,"method":"tools/execute"}"#);
        assert_eq!(value["error"]["code"], -32601);
        let notification =
            handle_mcp_line(&DummyHost, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        assert!(notification.is_none());
    }
}

//! Host↔Worker JSON protocol for M0 node execution. A worker process receives
//! one request on stdin, executes only the requested provider operation, and
//! returns one bounded JSON response on stdout. Workers never open SQLite.

use crate::capability::{
    MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult, RenderSpec,
    RenderedFrames,
};
use crate::error::CoreError;
use serde::{Deserialize, Serialize};

pub const WORKER_PROTOCOL_VERSION: u32 = 1;
pub const MAX_WORKER_REQUEST_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_WORKER_RESPONSE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "task_type", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkerTask {
    Render {
        spec: Box<RenderSpec>,
        output_dir: String,
    },
    Probe {
        request: MediaProbeRequest,
    },
    Compose {
        request: MediaComposeRequest,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerRequest {
    pub protocol_version: u32,
    pub task: WorkerTask,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "result_type", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkerResult {
    Rendered { frames: RenderedFrames },
    Probed { result: MediaProbeResult },
    Composed { result: MediaComposeResult },
    Failed { error: CoreError },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerResponse {
    pub protocol_version: u32,
    pub result: WorkerResult,
}

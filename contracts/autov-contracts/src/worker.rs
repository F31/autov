//! Host↔Worker JSON protocol for M0 node execution. A persistent worker reads
//! newline-delimited requests from stdin until EOF, executes only the requested
//! provider operation for each request, emits periodic heartbeat lines on
//! stdout while it works, and then emits one final bounded response per
//! request. Workers never open SQLite.

use crate::capability::{
    MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult, RenderSpec,
    RenderedFrames,
};
use crate::content::ContentHash;
use crate::error::CoreError;
use crate::media_ops::{MediaOpRequest, MediaOpResult};
use serde::{Deserialize, Serialize};

pub const WORKER_PROTOCOL_VERSION: u32 = 5;
pub const MAX_WORKER_REQUEST_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_WORKER_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
pub const WORKER_HEARTBEAT_INTERVAL_MS: u64 = 1_000;
pub const WORKER_HEARTBEAT_STALE_MS: u64 = 10_000;

/// An explicit input authorization for one worker task. The task carries
/// handle ids; the worker resolves them to canonical paths and verifies file
/// hashes before a provider can read the input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkerInputHandle {
    File {
        handle: String,
        path: String,
        content_hash: ContentHash,
        #[serde(skip_serializing_if = "Option::is_none")]
        byte_len: Option<u64>,
    },
    Directory {
        handle: String,
        path: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "task_type", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkerTask {
    Render {
        spec: Box<RenderSpec>,
        output_dir: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        images: Vec<WorkerRenderImage>,
    },
    Probe {
        request: MediaProbeRequest,
    },
    Compose {
        request: MediaComposeRequest,
    },
    MediaOp {
        request: MediaOpRequest,
    },
}

/// Host-resolved image inputs for one Render task. The Worker verifies each
/// file against its content hash handle and builds a content-addressed image
/// resolver; it never reads a database or arbitrary host path for images.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerRenderImage {
    pub content_hash: ContentHash,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerRequest {
    pub protocol_version: u32,
    pub input_handles: Vec<WorkerInputHandle>,
    pub task: WorkerTask,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "result_type", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkerResult {
    Rendered { frames: RenderedFrames },
    Probed { result: MediaProbeResult },
    Composed { result: MediaComposeResult },
    MediaOp { result: MediaOpResult },
    Failed { error: CoreError },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerResponse {
    pub protocol_version: u32,
    pub result: WorkerResult,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerHeartbeat {
    pub protocol_version: u32,
    pub heartbeat: bool,
}

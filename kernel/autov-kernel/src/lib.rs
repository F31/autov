//! Minimal static kernel primitives. The crate owns the workspace single-writer
//! host lock, the durable host instance epoch and the owner-private local IPC
//! transport; it never contains project, composition, plan, job or renderer
//! business rules.

pub mod host;
#[cfg(windows)]
pub mod ipc;
pub mod process;

pub use process::{process_is_running, wait_for_process_exit, ProcessJob};

pub use host::{
    host_lock_path, HostError, HostSession, HOST_LOCK_FILE_NAME, HOST_STATE_DIR_NAME,
    INSTANCE_EPOCH_FILE_NAME,
};

#[cfg(windows)]
pub use ipc::{
    current_user_sid, workspace_pipe_name, ClientConfig, HostClient, HostServer, RequestContext,
    ServerConfig, ShutdownHandle, TransportError, DEFAULT_MAX_FRAME_BYTES, MAX_FRAME_BYTES_LIMIT,
};

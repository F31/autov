//! Core Host and CLI wiring. Business rules live in `autov-core`.

pub mod agent_runtime;
pub mod clock;
pub mod export;
pub mod files;
pub mod host_connect;
pub mod mcp_server;
pub mod service;
pub mod worker_heartbeat;
pub mod worker_proxy;
pub mod worker_session;

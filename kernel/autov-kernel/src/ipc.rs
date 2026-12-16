//! Owner-private Windows named-pipe transport for the Core Host.
//!
//! The server derives its pipe name from the current user SID and the canonical
//! workspace path, creates a single pipe instance with an owner-only DACL and
//! `PIPE_REJECT_REMOTE_CLIENTS`, validates the handshake from
//! `autov_contracts::api`, and then serves a line-delimited JSON request/response
//! loop. Business handling is supplied by the application as a callback; this
//! module contains no project, plan or job logic and never opens a TCP listener.
//!
//! The active pipe instance uses a protected owner-only DACL
//! (`O:<user-sid>D:P(A;;FA;;;<user-sid>)`) and rejects remote clients. The
//! owner-only descriptor is verified by inspecting the live pipe's SDDL; a live
//! second-user access-denial attempt is not part of the automated suite.

use std::fmt;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use autov_contracts::api::{
    HostHandshakeRequest, HostHandshakeResponse, HostRequest, HostResponse, HOST_PROTOCOL_VERSION,
};
use autov_contracts::error::{CoreError, ErrorCode};
use autov_contracts::ids::WorkspaceId;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::host::HostSession;

use windows_sys::core::PWSTR;
use windows_sys::Win32::Foundation::{
    GetLastError, LocalFree, ERROR_ACCESS_DENIED, ERROR_BROKEN_PIPE, ERROR_IO_PENDING,
    ERROR_NO_DATA, ERROR_PIPE_CONNECTED, ERROR_PIPE_NOT_CONNECTED, GENERIC_READ, GENERIC_WRITE,
    HANDLE, HLOCAL, INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
    SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenUser, ACL, DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED,
    OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, WaitNamedPipeW,
    PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
    ResetEvent, SetEvent, WaitForMultipleObjects, WaitForSingleObject, INFINITE,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

/// Default maximum bytes allowed in one JSON frame (handshake or request/response).
pub const DEFAULT_MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;
/// Hard upper bound accepted by the transport configuration.
pub const MAX_FRAME_BYTES_LIMIT: usize = 64 * 1024 * 1024;

const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const DEFAULT_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const PIPE_BUFFER_BYTES: u32 = 64 * 1024;
const PIPE_DEFAULT_TIMEOUT_MS: u32 = 5_000;
const READ_CHUNK_BYTES: usize = 8 * 1024;
const CONNECT_RETRY_DELAY: Duration = Duration::from_millis(10);

/// Structured failure at the local IPC boundary.
#[derive(Debug)]
pub enum TransportError {
    /// A filesystem operation failed while deriving the pipe identity.
    Io {
        /// Operation that failed.
        operation: &'static str,
        /// Underlying operating system error.
        source: io::Error,
    },
    /// A Win32 call failed.
    Windows {
        /// Win32 operation name.
        operation: &'static str,
        /// Win32 error code returned by `GetLastError`.
        code: u32,
    },
    /// A caller-supplied transport setting is invalid.
    InvalidInput(&'static str),
    /// The client could not connect before its bounded timeout.
    ConnectTimeout {
        /// Pipe name that was attempted.
        pipe_name: String,
        /// Configured connect timeout in milliseconds (saturated).
        timeout_ms: u32,
    },
    /// A bounded read or write deadline expired.
    Timeout {
        /// Operation that timed out.
        operation: &'static str,
    },
    /// The peer closed the pipe while a frame was expected.
    Disconnected {
        /// Operation that observed the disconnect.
        operation: &'static str,
    },
    /// A frame exceeded the configured maximum size.
    FrameTooLarge {
        /// Maximum frame size in bytes.
        limit: usize,
    },
    /// A frame could not be encoded or decoded as the expected contract type.
    InvalidMessage(&'static str),
    /// The server rejected the handshake; the full typed response is preserved.
    HandshakeRejected(Box<HostHandshakeResponse>),
    /// The server is shutting down.
    Shutdown,
}

impl TransportError {
    /// Returns the typed handshake response when the failure was a rejection.
    pub fn handshake_response(&self) -> Option<&HostHandshakeResponse> {
        match self {
            Self::HandshakeRejected(response) => Some(response),
            _ => None,
        }
    }
}

impl fmt::Display for TransportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { operation, source } => write!(formatter, "{operation}: {source}"),
            Self::Windows { operation, code } => {
                write!(formatter, "{operation} failed with Win32 error {code}")
            }
            Self::InvalidInput(field) => write!(formatter, "invalid transport input: {field}"),
            Self::ConnectTimeout {
                pipe_name,
                timeout_ms,
            } => write!(
                formatter,
                "timed out after {timeout_ms} ms connecting to {pipe_name}"
            ),
            Self::Timeout { operation } => write!(formatter, "{operation} timed out"),
            Self::Disconnected { operation } => {
                write!(formatter, "host pipe disconnected during {operation}")
            }
            Self::FrameTooLarge { limit } => {
                write!(formatter, "host frame exceeds the {limit}-byte limit")
            }
            Self::InvalidMessage(reason) => write!(formatter, "invalid host message: {reason}"),
            Self::HandshakeRejected(_) => formatter.write_str("host rejected the handshake"),
            Self::Shutdown => formatter.write_str("host transport is shutting down"),
        }
    }
}

impl std::error::Error for TransportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Timeouts and frame limit used by [`HostClient`].
#[derive(Debug, Clone, Copy)]
pub struct ClientConfig {
    /// Maximum time to wait for the host pipe to become connectable.
    pub connect_timeout: Duration,
    /// Maximum time for the handshake exchange.
    pub handshake_timeout: Duration,
    /// Maximum time for one request/response exchange.
    pub request_timeout: Duration,
    /// Maximum accepted JSON frame size in bytes.
    pub max_frame_bytes: usize,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            handshake_timeout: DEFAULT_HANDSHAKE_TIMEOUT,
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            max_frame_bytes: DEFAULT_MAX_FRAME_BYTES,
        }
    }
}

impl ClientConfig {
    fn validate(&self) -> Result<(), TransportError> {
        validate_timeout(self.connect_timeout)?;
        validate_timeout(self.handshake_timeout)?;
        validate_timeout(self.request_timeout)?;
        validate_frame_limit(self.max_frame_bytes)
    }
}

/// Timeouts and frame limit used by [`HostServer`].
#[derive(Debug, Clone, Copy)]
pub struct ServerConfig {
    /// Maximum time for a client to send its handshake frame.
    pub handshake_timeout: Duration,
    /// Maximum time for one request/response exchange.
    pub request_timeout: Duration,
    /// Maximum accepted JSON frame size in bytes.
    pub max_frame_bytes: usize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            handshake_timeout: DEFAULT_HANDSHAKE_TIMEOUT,
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            max_frame_bytes: DEFAULT_MAX_FRAME_BYTES,
        }
    }
}

impl ServerConfig {
    fn validate(&self) -> Result<(), TransportError> {
        validate_timeout(self.handshake_timeout)?;
        validate_timeout(self.request_timeout)?;
        validate_frame_limit(self.max_frame_bytes)
    }
}

fn validate_timeout(timeout: Duration) -> Result<(), TransportError> {
    if timeout.is_zero() {
        return Err(TransportError::InvalidInput("timeout"));
    }
    Ok(())
}

fn validate_frame_limit(limit: usize) -> Result<(), TransportError> {
    if limit == 0 || limit > MAX_FRAME_BYTES_LIMIT {
        return Err(TransportError::InvalidInput("max_frame_bytes"));
    }
    Ok(())
}

/// Derives the host pipe name from the current user SID and canonical workspace path.
pub fn workspace_pipe_name(workspace_dir: &Path) -> Result<String, TransportError> {
    let canonical = std::fs::canonicalize(workspace_dir).map_err(|source| TransportError::Io {
        operation: "canonicalize workspace directory",
        source,
    })?;
    let user_sid = current_user_sid()?;
    Ok(pipe_name_for_identity(
        &canonical.to_string_lossy(),
        &user_sid,
    ))
}

fn pipe_name_for_identity(canonical_workspace: &str, user_sid: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"autov-host-ipc-v1\0");
    hasher.update(user_sid.as_bytes());
    hasher.update(b"\0");
    hasher.update(canonical_workspace.as_bytes());
    let digest = hasher.finalize();
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut suffix = String::with_capacity(32);
    for byte in &digest[..16] {
        suffix.push(HEX[usize::from(byte >> 4)] as char);
        suffix.push(HEX[usize::from(byte & 0x0f)] as char);
    }
    format!(r"\\.\pipe\autov-host-{suffix}")
}

/// Returns the current process user's SID in string form.
pub fn current_user_sid() -> Result<String, TransportError> {
    let mut raw_token: HANDLE = std::ptr::null_mut();
    // SAFETY: GetCurrentProcess returns a pseudo-handle valid for this process,
    // and the output pointer refers to a live local handle variable.
    let opened = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw_token) };
    if opened == 0 {
        return Err(last_error("OpenProcessToken"));
    }
    // SAFETY: OpenProcessToken returned a valid token handle owned by this
    // process; OwnedHandle closes it on every return path.
    let token = unsafe { OwnedHandle::from_raw_handle(raw_token as RawHandle) };

    let mut needed: u32 = 0;
    // SAFETY: The token handle is live; the null output buffer and zero
    // length request only query the required size into `needed`.
    let first = unsafe {
        GetTokenInformation(
            token.as_raw_handle() as HANDLE,
            TokenUser,
            std::ptr::null_mut(),
            0,
            &mut needed,
        )
    };
    if first != 0 || needed == 0 {
        return Err(last_error("GetTokenInformation"));
    }
    let words = (needed as usize).div_ceil(std::mem::size_of::<usize>());
    let mut buffer = vec![0_usize; words.max(1)];
    // SAFETY: The token handle is live and `buffer` is an aligned allocation
    // of at least `needed` bytes passed with the exact capacity `needed`.
    let filled = unsafe {
        GetTokenInformation(
            token.as_raw_handle() as HANDLE,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    };
    if filled == 0 {
        return Err(last_error("GetTokenInformation"));
    }
    if buffer.len() * std::mem::size_of::<usize>() < std::mem::size_of::<TOKEN_USER>() {
        return Err(TransportError::InvalidMessage("token user buffer"));
    }
    // SAFETY: GetTokenInformation filled the aligned buffer with a TOKEN_USER
    // whose SID pointer refers into the same live buffer.
    let token_user = unsafe { &*(buffer.as_ptr().cast::<TOKEN_USER>()) };
    let mut raw_sid: PWSTR = std::ptr::null_mut();
    // SAFETY: `token_user.User.Sid` points into the live token buffer, and the
    // output pointer refers to a live local string pointer variable.
    let converted = unsafe { ConvertSidToStringSidW(token_user.User.Sid, &mut raw_sid) };
    if converted == 0 {
        return Err(last_error("ConvertSidToStringSidW"));
    }
    // SAFETY: ConvertSidToStringSidW returned a valid null-terminated string.
    let sid = unsafe { pwstr_to_string(raw_sid) };
    // SAFETY: the string was allocated by ConvertSidToStringSidW and is owned
    // by this function until released here.
    unsafe {
        LocalFree(raw_sid as HLOCAL);
    }
    Ok(sid)
}

fn owner_only_sddl(user_sid: &str) -> String {
    format!("O:{user_sid}D:P(A;;FA;;;{user_sid})")
}

struct SecurityDescriptor {
    raw: PSECURITY_DESCRIPTOR,
}

impl Drop for SecurityDescriptor {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            // SAFETY: the descriptor was allocated by Windows' SDDL conversion
            // or GetSecurityInfo and is owned by this guard.
            unsafe {
                LocalFree(self.raw as HLOCAL);
            }
        }
    }
}

fn owner_only_security_descriptor(user_sid: &str) -> Result<SecurityDescriptor, TransportError> {
    if !user_sid.starts_with("S-")
        || !user_sid
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err(TransportError::InvalidInput("user_sid"));
    }
    let wide_sddl = to_wide(&owner_only_sddl(user_sid));
    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: `wide_sddl` is a live null-terminated UTF-16 string and the
    // output descriptor is freed by the returned SecurityDescriptor guard.
    let converted = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            wide_sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            std::ptr::null_mut(),
        )
    };
    if converted == 0 {
        return Err(last_error(
            "ConvertStringSecurityDescriptorToSecurityDescriptorW",
        ));
    }
    Ok(SecurityDescriptor { raw: descriptor })
}

/// A connected or connectable pipe handle with its completion event.
struct PipeConnection {
    handle: OwnedHandle,
    event: OwnedHandle,
}

enum AcceptOutcome {
    Connected,
    Shutdown,
}

impl PipeConnection {
    fn handle(&self) -> HANDLE {
        self.handle.as_raw_handle() as HANDLE
    }

    fn event_handle(&self) -> HANDLE {
        self.event.as_raw_handle() as HANDLE
    }

    fn client_image_path(&self) -> Option<PathBuf> {
        let mut pid = 0_u32;
        // SAFETY: `self.handle()` is a live pipe handle and `pid` points to a
        // writable local value for the duration of the call.
        let ok = unsafe { GetNamedPipeClientProcessId(self.handle(), &mut pid) };
        if ok == 0 || pid == 0 {
            return None;
        }
        // SAFETY: The access mask is query-only and the process id came from
        // the live pipe endpoint; a null result is checked below.
        let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if raw.is_null() {
            return None;
        }
        // SAFETY: `raw` is a non-null process handle just returned by
        // OpenProcess and is not owned elsewhere.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw as RawHandle) };
        let mut buffer = vec![0_u16; 32 * 1024];
        let mut length = u32::try_from(buffer.len()).ok()?;
        // SAFETY: The process handle was opened with query rights, the UTF-16
        // buffer is valid and writable for `length` units, and `length` points
        // to a live size parameter.
        let ok = unsafe {
            QueryFullProcessImageNameW(
                handle.as_raw_handle() as HANDLE,
                0,
                buffer.as_mut_ptr(),
                &mut length,
            )
        };
        if ok == 0 || length == 0 {
            return None;
        }
        let path = String::from_utf16(&buffer[..length as usize]).ok()?;
        Some(PathBuf::from(path))
    }

    fn create_pipe(pipe_name: &str, user_sid: &str) -> Result<Self, TransportError> {
        let descriptor = owner_only_security_descriptor(user_sid)?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: u32::try_from(std::mem::size_of::<SECURITY_ATTRIBUTES>())
                .map_err(|_| TransportError::InvalidInput("SECURITY_ATTRIBUTES"))?,
            lpSecurityDescriptor: descriptor.raw,
            bInheritHandle: 0,
        };
        let wide_name = to_wide(pipe_name);
        // SAFETY: `wide_name` is a live null-terminated UTF-16 pipe name;
        // `attributes` points to a live security descriptor owned by
        // `descriptor` for the duration of this call.
        let raw = unsafe {
            CreateNamedPipeW(
                wide_name.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                PIPE_BUFFER_BYTES,
                PIPE_BUFFER_BYTES,
                PIPE_DEFAULT_TIMEOUT_MS,
                &attributes,
            )
        };
        if raw == INVALID_HANDLE_VALUE {
            return Err(last_error("CreateNamedPipeW"));
        }
        // SAFETY: CreateNamedPipeW returned a valid owned handle.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw as RawHandle) };
        let event = new_event()?;
        Ok(Self { handle, event })
    }

    fn connect(pipe_name: &str, timeout: Duration) -> Result<Self, TransportError> {
        if pipe_name.trim().is_empty() {
            return Err(TransportError::InvalidInput("pipe_name"));
        }
        let wide_name = to_wide(pipe_name);
        let deadline = Instant::now()
            .checked_add(timeout)
            .ok_or(TransportError::InvalidInput("connect_timeout"))?;
        loop {
            if Instant::now() >= deadline {
                return Err(TransportError::ConnectTimeout {
                    pipe_name: pipe_name.to_string(),
                    timeout_ms: duration_to_millis(timeout),
                });
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            let wait_ms = duration_to_millis(remaining.min(Duration::from_millis(100))).max(1);
            // SAFETY: `wide_name` is a live null-terminated UTF-16 pipe name.
            let available = unsafe { WaitNamedPipeW(wide_name.as_ptr(), wait_ms) };
            if available != 0 {
                // SAFETY: `wide_name` is a live null-terminated UTF-16 pipe
                // name and the returned handle is validated below.
                let raw = unsafe {
                    CreateFileW(
                        wide_name.as_ptr(),
                        GENERIC_READ | GENERIC_WRITE,
                        0,
                        std::ptr::null(),
                        OPEN_EXISTING,
                        FILE_FLAG_OVERLAPPED,
                        std::ptr::null_mut(),
                    )
                };
                if raw != INVALID_HANDLE_VALUE {
                    // SAFETY: CreateFileW returned a valid owned pipe handle.
                    let handle = unsafe { OwnedHandle::from_raw_handle(raw as RawHandle) };
                    let event = new_event()?;
                    return Ok(Self { handle, event });
                }
                // SAFETY: Reads the thread-local last-error value immediately
                // after the failed CreateFileW call.
                let code = unsafe { GetLastError() };
                if code == ERROR_ACCESS_DENIED {
                    return Err(TransportError::Windows {
                        operation: "CreateFileW",
                        code,
                    });
                }
            }
            thread::sleep(CONNECT_RETRY_DELAY);
        }
    }

    fn accept(&self, stop: &ShutdownSignal) -> Result<AcceptOutcome, TransportError> {
        reset_event(self.event_handle())?;
        let mut overlapped = OVERLAPPED {
            hEvent: self.event_handle(),
            ..OVERLAPPED::default()
        };
        // SAFETY: the pipe handle is live and the overlapped structure stays
        // alive until the pending operation is completed or cancelled below.
        let started = unsafe { ConnectNamedPipe(self.handle(), &mut overlapped) };
        if started != 0 {
            return Ok(AcceptOutcome::Connected);
        }
        // SAFETY: Reads the thread-local last-error value immediately after the
        // failed ConnectNamedPipe call.
        let code = unsafe { GetLastError() };
        if code == ERROR_PIPE_CONNECTED {
            return Ok(AcceptOutcome::Connected);
        }
        if code != ERROR_IO_PENDING {
            if code == ERROR_NO_DATA {
                // The client connected and disconnected before we waited.
                // Treating it as a connected peer lets the read path observe
                // the disconnect and recycle the pipe instance.
                return Ok(AcceptOutcome::Connected);
            }
            return Err(io_failure("ConnectNamedPipe", code));
        }
        let handles = [self.event_handle(), stop.raw()];
        // SAFETY: both entries are live event handles and the array outlives
        // the call; the connect operation remains pending until signalled.
        let wait = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) };
        if wait == WAIT_OBJECT_0 {
            let mut transferred = 0_u32;
            // SAFETY: the overlapped operation belongs to this live pipe handle.
            let completed =
                unsafe { GetOverlappedResult(self.handle(), &overlapped, &mut transferred, 0) };
            if completed == 0 {
                // SAFETY: Reads the thread-local last-error value immediately
                // after the failed GetOverlappedResult call.
                let code = unsafe { GetLastError() };
                if code == ERROR_PIPE_CONNECTED || code == ERROR_NO_DATA {
                    return Ok(AcceptOutcome::Connected);
                }
                return Err(io_failure("ConnectNamedPipe", code));
            }
            return Ok(AcceptOutcome::Connected);
        }
        if wait == WAIT_OBJECT_0 + 1 {
            cancel_overlapped(self.handle(), &overlapped);
            return Ok(AcceptOutcome::Shutdown);
        }
        Err(last_error("WaitForMultipleObjects"))
    }

    fn read_some(
        &mut self,
        buffer: &mut [u8],
        timeout: Duration,
        stop: Option<&ShutdownSignal>,
    ) -> Result<usize, TransportError> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let length = u32::try_from(buffer.len())
            .map_err(|_| TransportError::InvalidInput("read buffer length"))?;
        let handle = self.handle();
        let event = self.event_handle();
        reset_event(event)?;
        let mut overlapped = OVERLAPPED {
            hEvent: event,
            ..OVERLAPPED::default()
        };
        // SAFETY: the handle is live; `buffer` stays valid for the duration of
        // the overlapped operation; `lpNumberOfBytesRead` must be null for
        // overlapped pipe I/O and the result is retrieved with GetOverlappedResult.
        let started = unsafe {
            ReadFile(
                handle,
                buffer.as_mut_ptr(),
                length,
                std::ptr::null_mut(),
                &mut overlapped,
            )
        };
        let transferred =
            self.complete_io(handle, &overlapped, started, "ReadFile", timeout, stop)?;
        usize::try_from(transferred).map_err(|_| TransportError::InvalidInput("read transfer"))
    }

    fn write_some(
        &mut self,
        buffer: &[u8],
        timeout: Duration,
        stop: Option<&ShutdownSignal>,
    ) -> Result<usize, TransportError> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let length = u32::try_from(buffer.len())
            .map_err(|_| TransportError::InvalidInput("write buffer length"))?;
        let handle = self.handle();
        let event = self.event_handle();
        reset_event(event)?;
        let mut overlapped = OVERLAPPED {
            hEvent: event,
            ..OVERLAPPED::default()
        };
        // SAFETY: the handle is live; `buffer` stays valid for the duration of
        // the overlapped operation; `lpNumberOfBytesWritten` must be null for
        // overlapped pipe I/O and the result is retrieved with GetOverlappedResult.
        let started = unsafe {
            WriteFile(
                handle,
                buffer.as_ptr(),
                length,
                std::ptr::null_mut(),
                &mut overlapped,
            )
        };
        let transferred =
            self.complete_io(handle, &overlapped, started, "WriteFile", timeout, stop)?;
        usize::try_from(transferred).map_err(|_| TransportError::InvalidInput("write transfer"))
    }

    fn complete_io(
        &self,
        handle: HANDLE,
        overlapped: &OVERLAPPED,
        started: i32,
        operation: &'static str,
        timeout: Duration,
        stop: Option<&ShutdownSignal>,
    ) -> Result<u32, TransportError> {
        if started == 0 {
            // SAFETY: Reads the thread-local last-error value immediately after
            // the failed ReadFile/WriteFile call.
            let code = unsafe { GetLastError() };
            if code != ERROR_IO_PENDING {
                return Err(io_failure(operation, code));
            }
            let wait = match stop {
                Some(signal) => {
                    let handles = [self.event_handle(), signal.raw()];
                    // SAFETY: both entries are live event handles and the array
                    // outlives the call.
                    unsafe {
                        WaitForMultipleObjects(2, handles.as_ptr(), 0, duration_to_millis(timeout))
                    }
                }
                None => {
                    // SAFETY: the event handle belongs to this connection and is
                    // signalled when the overlapped operation completes.
                    unsafe { WaitForSingleObject(self.event_handle(), duration_to_millis(timeout)) }
                }
            };
            match wait {
                WAIT_OBJECT_0 => {}
                WAIT_TIMEOUT => {
                    cancel_overlapped(handle, overlapped);
                    return Err(TransportError::Timeout { operation });
                }
                index if stop.is_some() && index == WAIT_OBJECT_0 + 1 => {
                    cancel_overlapped(handle, overlapped);
                    return Err(TransportError::Shutdown);
                }
                _ => return Err(last_error(operation)),
            }
        }
        let mut transferred = 0_u32;
        // SAFETY: `overlapped` is the operation started on this live handle and
        // it has either completed synchronously or signalled its event above.
        let completed = unsafe { GetOverlappedResult(handle, overlapped, &mut transferred, 0) };
        if completed == 0 {
            // SAFETY: Reads the thread-local last-error value immediately after
            // the failed GetOverlappedResult call.
            let code = unsafe { GetLastError() };
            return Err(io_failure(operation, code));
        }
        Ok(transferred)
    }

    fn write_all(
        &mut self,
        mut bytes: &[u8],
        timeout: Duration,
        stop: Option<&ShutdownSignal>,
    ) -> Result<(), TransportError> {
        let deadline = Instant::now()
            .checked_add(timeout)
            .ok_or(TransportError::InvalidInput("timeout"))?;
        while !bytes.is_empty() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(TransportError::Timeout {
                    operation: "write message",
                });
            }
            let written = self.write_some(bytes, remaining, stop)?;
            if written == 0 {
                return Err(TransportError::Disconnected {
                    operation: "write message",
                });
            }
            bytes = &bytes[written..];
        }
        Ok(())
    }

    fn security_sddl(&self) -> Result<String, TransportError> {
        let security_info = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        let mut owner: PSID = std::ptr::null_mut();
        let mut group: PSID = std::ptr::null_mut();
        let mut dacl: *mut ACL = std::ptr::null_mut();
        let mut sacl: *mut ACL = std::ptr::null_mut();
        // SAFETY: the pipe handle is live; all output pointers reference live
        // local variables; the returned descriptor is wrapped for LocalFree.
        let error = unsafe {
            GetSecurityInfo(
                self.handle(),
                SE_KERNEL_OBJECT,
                security_info,
                &mut owner,
                &mut group,
                &mut dacl,
                &mut sacl,
                &mut descriptor,
            )
        };
        if error != 0 {
            return Err(TransportError::Windows {
                operation: "GetSecurityInfo",
                code: error,
            });
        }
        let descriptor = SecurityDescriptor { raw: descriptor };
        let mut string_pointer: PWSTR = std::ptr::null_mut();
        let mut string_length: u32 = 0;
        // SAFETY: `descriptor.raw` is a live security descriptor and the
        // output string pointer is released below with LocalFree.
        let converted = unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                descriptor.raw,
                SDDL_REVISION_1,
                security_info,
                &mut string_pointer,
                &mut string_length,
            )
        };
        if converted == 0 {
            return Err(last_error(
                "ConvertSecurityDescriptorToStringSecurityDescriptorW",
            ));
        }
        // SAFETY: Windows returned a valid null-terminated SDDL string.
        let sddl = unsafe { pwstr_to_string(string_pointer) };
        // SAFETY: the string was allocated by Windows and is released here.
        unsafe {
            LocalFree(string_pointer as HLOCAL);
        }
        Ok(sddl)
    }
}

#[derive(Debug)]
struct ShutdownSignal {
    event: OwnedHandle,
}

impl ShutdownSignal {
    fn new() -> Result<Self, TransportError> {
        Ok(Self {
            event: new_event()?,
        })
    }

    fn raw(&self) -> HANDLE {
        self.event.as_raw_handle() as HANDLE
    }

    fn signal(&self) -> Result<(), TransportError> {
        // SAFETY: the event handle is live and owned by this signal.
        if unsafe { SetEvent(self.raw()) } == 0 {
            return Err(last_error("SetEvent"));
        }
        Ok(())
    }

    fn is_signaled(&self) -> bool {
        // SAFETY: the event handle is live; a zero timeout polls its state.
        unsafe { WaitForSingleObject(self.raw(), 0) == WAIT_OBJECT_0 }
    }
}

/// Cloneable handle that asks a running [`HostServer`] to stop cleanly.
#[derive(Clone, Debug)]
pub struct ShutdownHandle {
    signal: Arc<ShutdownSignal>,
}

impl ShutdownHandle {
    /// Signals the server to stop accepting clients and return from `serve`.
    pub fn shutdown(&self) -> Result<(), TransportError> {
        self.signal.signal()
    }
}

/// Metadata available to the application for the current request connection.
///
/// The transport supplies the client's executable image when Windows exposes
/// it; the application owns any trusted-channel decision based on this value.
#[derive(Debug, Clone, Default)]
pub struct RequestContext {
    pub client_image_path: Option<PathBuf>,
}

/// Running (or ready-to-run) host IPC server that owns its workspace lock.
///
/// The server takes ownership of a [`HostSession`] so the workspace lock is held
/// for the entire lifetime of the accept loop. One pipe instance is active at a
/// time; a malformed, oversized or disconnected client ends only that connection
/// and the accept loop continues.
pub struct HostServer {
    session: HostSession,
    workspace_id: WorkspaceId,
    host_version: String,
    config: ServerConfig,
    pipe_name: String,
    user_sid: String,
    shutdown: Arc<ShutdownSignal>,
    connection: PipeConnection,
}

impl HostServer {
    /// Binds the single owner-private pipe instance for `session`.
    ///
    /// Fails if the pipe name is already bound by another process, if the
    /// owner-only security descriptor cannot be created, or if the workspace
    /// identity cannot be derived.
    pub fn bind(
        session: HostSession,
        workspace_id: WorkspaceId,
        host_version: impl Into<String>,
        config: ServerConfig,
    ) -> Result<Self, TransportError> {
        config.validate()?;
        let host_version = host_version.into();
        if host_version.trim().is_empty() {
            return Err(TransportError::InvalidInput("host_version"));
        }
        let user_sid = current_user_sid()?;
        let pipe_name = workspace_pipe_name(session.workspace_dir())?;
        let connection = PipeConnection::create_pipe(&pipe_name, &user_sid)?;
        let shutdown = Arc::new(ShutdownSignal::new()?);
        Ok(Self {
            session,
            workspace_id,
            host_version,
            config,
            pipe_name,
            user_sid,
            shutdown,
            connection,
        })
    }

    /// The single-writer session whose lock this server keeps alive.
    pub fn session(&self) -> &HostSession {
        &self.session
    }

    /// The durable host instance epoch advertised in the handshake.
    pub fn epoch(&self) -> u64 {
        self.session.epoch()
    }

    /// The workspace identity accepted by the handshake.
    pub fn workspace_id(&self) -> &WorkspaceId {
        &self.workspace_id
    }

    /// The derived pipe name.
    pub fn pipe_name(&self) -> &str {
        &self.pipe_name
    }

    /// The host version advertised in the handshake response.
    pub fn host_version(&self) -> &str {
        &self.host_version
    }

    /// Returns a cloneable handle that can stop the server cleanly.
    pub fn shutdown_handle(&self) -> ShutdownHandle {
        ShutdownHandle {
            signal: Arc::clone(&self.shutdown),
        }
    }

    /// Queries the active pipe instance's actual owner and DACL as SDDL.
    pub fn security_sddl(&self) -> Result<String, TransportError> {
        self.connection.security_sddl()
    }

    /// Runs the accept loop until [`ShutdownHandle::shutdown`] is called.
    ///
    /// The handler is invoked for every valid `HostRequest` after a successful
    /// handshake; malformed or oversized requests receive a structured
    /// `HostResponse::Error` frame. Per-connection I/O failures end only that
    /// connection. A fatal error creating the next pipe instance is returned.
    pub fn serve<H>(self, handler: H) -> Result<(), TransportError>
    where
        H: Fn(HostRequest) -> HostResponse + Send + Sync + 'static,
    {
        self.serve_with_context(move |request, _context| handler(request))
    }

    /// Runs the accept loop and passes per-connection metadata to `handler`.
    ///
    /// The context is advisory transport metadata. The caller must decide
    /// whether a request is authorized for a trusted local channel; the kernel
    /// does not define policy. The image path can be absent if the operating
    /// system cannot identify the client.
    pub fn serve_with_context<H>(self, handler: H) -> Result<(), TransportError>
    where
        H: Fn(HostRequest, RequestContext) -> HostResponse + Send + Sync + 'static,
    {
        let HostServer {
            session,
            workspace_id,
            host_version,
            config,
            pipe_name,
            user_sid,
            shutdown,
            mut connection,
        } = self;
        let epoch = session.epoch();
        let _session_guard = session;
        let context = ConnectionContext {
            workspace_id: &workspace_id,
            epoch,
            host_version: &host_version,
            config,
            stop: shutdown.as_ref(),
        };
        loop {
            if shutdown.is_signaled() {
                return Ok(());
            }
            match connection.accept(shutdown.as_ref())? {
                AcceptOutcome::Shutdown => return Ok(()),
                AcceptOutcome::Connected => {}
            }
            let client_image_path = connection.client_image_path();
            serve_connection(
                &mut connection,
                &context,
                &handler,
                client_image_path.as_deref(),
            );
            drop(connection);
            if shutdown.is_signaled() {
                return Ok(());
            }
            connection = PipeConnection::create_pipe(&pipe_name, &user_sid)?;
        }
    }
}

struct ConnectionContext<'a> {
    workspace_id: &'a WorkspaceId,
    epoch: u64,
    host_version: &'a str,
    config: ServerConfig,
    stop: &'a ShutdownSignal,
}

fn serve_connection<H>(
    connection: &mut PipeConnection,
    context: &ConnectionContext<'_>,
    handler: &H,
    client_image_path: Option<&Path>,
) where
    H: Fn(HostRequest, RequestContext) -> HostResponse,
{
    let mut reader = LineReader::new();
    let handshake_line = match reader.next_line(
        connection,
        context.config.max_frame_bytes,
        context.config.handshake_timeout,
        Some(context.stop),
    ) {
        Ok(Some(line)) => line,
        Ok(None) => return,
        Err(TransportError::FrameTooLarge { .. }) => {
            let response = rejected_handshake(
                context.epoch,
                context.host_version,
                CoreError::invalid_input("handshake frame exceeds the configured limit")
                    .with_stage("host.handshake"),
            );
            let _ = send_handshake(connection, context, &response);
            return;
        }
        Err(_) => return,
    };
    let response = match serde_json::from_slice::<HostHandshakeRequest>(&handshake_line) {
        Ok(request) => evaluate_handshake(
            &request,
            context.workspace_id,
            context.epoch,
            context.host_version,
        ),
        Err(_) => rejected_handshake(
            context.epoch,
            context.host_version,
            CoreError::invalid_input("malformed handshake request").with_stage("host.handshake"),
        ),
    };
    let accepted = response.accepted;
    if send_handshake(connection, context, &response).is_err() {
        return;
    }
    if !accepted {
        return;
    }
    loop {
        let line = match reader.next_line(
            connection,
            context.config.max_frame_bytes,
            context.config.request_timeout,
            Some(context.stop),
        ) {
            Ok(Some(line)) => line,
            Ok(None) => return,
            Err(TransportError::FrameTooLarge { .. }) => {
                let response = HostResponse::Error(
                    CoreError::invalid_input("host request frame exceeds the configured limit")
                        .with_stage("host.request"),
                );
                let _ = send_response(connection, context, &response);
                return;
            }
            Err(_) => return,
        };
        let response = match serde_json::from_slice::<HostRequest>(&line) {
            Ok(request) => handler(
                request,
                RequestContext {
                    client_image_path: client_image_path.map(Path::to_path_buf),
                },
            ),
            Err(_) => HostResponse::Error(
                CoreError::invalid_input("malformed host request").with_stage("host.request"),
            ),
        };
        if send_response(connection, context, &response).is_err() {
            return;
        }
    }
}

fn evaluate_handshake(
    request: &HostHandshakeRequest,
    host_workspace_id: &WorkspaceId,
    host_epoch: u64,
    host_version: &str,
) -> HostHandshakeResponse {
    let rejection = if request.protocol_version != HOST_PROTOCOL_VERSION {
        Some(
            CoreError::new(
                ErrorCode::ProtocolMismatch,
                format!(
                    "unsupported host protocol version {}; host supports {}",
                    request.protocol_version, HOST_PROTOCOL_VERSION
                ),
            )
            .with_stage("host.handshake"),
        )
    } else if &request.workspace_id != host_workspace_id {
        Some(
            CoreError::new(
                ErrorCode::WorkspaceMismatch,
                "handshake workspace id does not match this host",
            )
            .with_stage("host.handshake"),
        )
    } else {
        match request.expected_instance_epoch {
            Some(expected) if expected != host_epoch => Some(
                CoreError::new(
                    ErrorCode::StaleEpoch,
                    format!(
                        "expected host instance epoch {expected}, current epoch is {host_epoch}"
                    ),
                )
                .with_stage("host.handshake"),
            ),
            _ => None,
        }
    };
    match rejection {
        Some(error) => rejected_handshake(host_epoch, host_version, error),
        None => HostHandshakeResponse {
            accepted: true,
            workspace_id: Some(host_workspace_id.clone()),
            protocol_version: HOST_PROTOCOL_VERSION,
            instance_epoch: host_epoch,
            host_version: host_version.to_string(),
            error: None,
        },
    }
}

fn rejected_handshake(
    host_epoch: u64,
    host_version: &str,
    error: CoreError,
) -> HostHandshakeResponse {
    HostHandshakeResponse {
        accepted: false,
        workspace_id: None,
        protocol_version: HOST_PROTOCOL_VERSION,
        instance_epoch: host_epoch,
        host_version: host_version.to_string(),
        error: Some(error),
    }
}

fn send_handshake(
    connection: &mut PipeConnection,
    context: &ConnectionContext<'_>,
    response: &HostHandshakeResponse,
) -> Result<(), TransportError> {
    let frame = encode_json_line(response, context.config.max_frame_bytes)?;
    connection.write_all(&frame, context.config.handshake_timeout, Some(context.stop))
}

fn send_response(
    connection: &mut PipeConnection,
    context: &ConnectionContext<'_>,
    response: &HostResponse,
) -> Result<(), TransportError> {
    let frame = encode_response_frame(response, context.config.max_frame_bytes)?;
    connection.write_all(&frame, context.config.request_timeout, Some(context.stop))
}

fn encode_response_frame(response: &HostResponse, limit: usize) -> Result<Vec<u8>, TransportError> {
    match encode_json_line(response, limit) {
        Ok(frame) => Ok(frame),
        Err(TransportError::FrameTooLarge { .. }) | Err(TransportError::InvalidMessage(_)) => {
            let fallback = HostResponse::Error(
                CoreError::new(
                    ErrorCode::Internal,
                    "host response could not be encoded within the transport contract",
                )
                .with_stage("host.ipc"),
            );
            encode_json_line(&fallback, limit)
        }
        Err(error) => Err(error),
    }
}

fn encode_json_line<T: Serialize>(value: &T, limit: usize) -> Result<Vec<u8>, TransportError> {
    let mut bytes = serde_json::to_vec(value)
        .map_err(|_| TransportError::InvalidMessage("serialize host message"))?;
    if bytes.len() > limit {
        return Err(TransportError::FrameTooLarge { limit });
    }
    bytes.push(b'\n');
    Ok(bytes)
}

struct LineReader {
    buffer: Vec<u8>,
}

impl LineReader {
    fn new() -> Self {
        Self { buffer: Vec::new() }
    }

    fn next_line(
        &mut self,
        connection: &mut PipeConnection,
        max_frame_bytes: usize,
        timeout: Duration,
        stop: Option<&ShutdownSignal>,
    ) -> Result<Option<Vec<u8>>, TransportError> {
        let max_with_newline = max_frame_bytes
            .checked_add(1)
            .ok_or(TransportError::InvalidInput("max_frame_bytes"))?;
        let deadline = Instant::now()
            .checked_add(timeout)
            .ok_or(TransportError::InvalidInput("timeout"))?;
        loop {
            if let Some(position) = self.buffer.iter().position(|byte| *byte == b'\n') {
                if position > max_frame_bytes {
                    return Err(TransportError::FrameTooLarge {
                        limit: max_frame_bytes,
                    });
                }
                let mut line: Vec<u8> = self.buffer.drain(..=position).collect();
                line.pop();
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                return Ok(Some(line));
            }
            if self.buffer.len() > max_frame_bytes {
                return Err(TransportError::FrameTooLarge {
                    limit: max_frame_bytes,
                });
            }
            let remaining_bytes = max_with_newline - self.buffer.len();
            let read_length = remaining_bytes.min(READ_CHUNK_BYTES);
            let remaining_time = deadline.saturating_duration_since(Instant::now());
            if remaining_time.is_zero() {
                return Err(TransportError::Timeout {
                    operation: "read message",
                });
            }
            let mut chunk = [0_u8; READ_CHUNK_BYTES];
            let read = connection.read_some(&mut chunk[..read_length], remaining_time, stop)?;
            if read == 0 {
                self.buffer.clear();
                return Ok(None);
            }
            self.buffer.extend_from_slice(&chunk[..read]);
        }
    }
}

/// Client for one owner-private host pipe connection.
///
/// [`HostClient::connect`] connects with a bounded timeout, performs the
/// contract handshake and rejects any non-accepted or internally inconsistent
/// response. Each [`HostClient::request`] writes exactly one JSON line and reads
/// exactly one response line, both bounded by the configured timeouts.
pub struct HostClient {
    connection: PipeConnection,
    reader: LineReader,
    config: ClientConfig,
    pipe_name: String,
    instance_epoch: u64,
}

impl HostClient {
    /// Connects to the workspace host and completes the handshake.
    ///
    /// The handshake request is supplied by the caller so the caller controls
    /// `workspace_id`, `protocol_version` and `expected_instance_epoch`.
    pub fn connect(
        workspace_dir: &Path,
        handshake: &HostHandshakeRequest,
        config: ClientConfig,
    ) -> Result<Self, TransportError> {
        config.validate()?;
        let pipe_name = workspace_pipe_name(workspace_dir)?;
        let mut connection = PipeConnection::connect(&pipe_name, config.connect_timeout)?;
        let request_frame = encode_json_line(handshake, config.max_frame_bytes)?;
        connection.write_all(&request_frame, config.handshake_timeout, None)?;
        let mut reader = LineReader::new();
        let response_line = match reader.next_line(
            &mut connection,
            config.max_frame_bytes,
            config.handshake_timeout,
            None,
        )? {
            Some(line) => line,
            None => {
                return Err(TransportError::Disconnected {
                    operation: "read handshake response",
                })
            }
        };
        let response: HostHandshakeResponse = serde_json::from_slice(&response_line)
            .map_err(|_| TransportError::InvalidMessage("handshake response"))?;
        if !response.accepted {
            return Err(TransportError::HandshakeRejected(Box::new(response)));
        }
        let accepted_workspace = response.workspace_id.as_ref() == Some(&handshake.workspace_id);
        let accepted_protocol = response.protocol_version == handshake.protocol_version
            && response.protocol_version == HOST_PROTOCOL_VERSION;
        let expected_epoch_matches = handshake
            .expected_instance_epoch
            .is_none_or(|expected| expected == response.instance_epoch);
        if !accepted_workspace
            || !accepted_protocol
            || !expected_epoch_matches
            || response.error.is_some()
        {
            return Err(TransportError::InvalidMessage(
                "inconsistent handshake acceptance",
            ));
        }
        let instance_epoch = response.instance_epoch;
        Ok(Self {
            connection,
            reader,
            config,
            pipe_name,
            instance_epoch,
        })
    }

    /// Sends one request line and reads one response line.
    pub fn request(&mut self, request: &HostRequest) -> Result<HostResponse, TransportError> {
        let mut frame = serde_json::to_vec(request)
            .map_err(|_| TransportError::InvalidMessage("serialize host request"))?;
        if frame.len() > self.config.max_frame_bytes {
            return Err(TransportError::FrameTooLarge {
                limit: self.config.max_frame_bytes,
            });
        }
        frame.push(b'\n');
        self.connection
            .write_all(&frame, self.config.request_timeout, None)?;
        let line = match self.reader.next_line(
            &mut self.connection,
            self.config.max_frame_bytes,
            self.config.request_timeout,
            None,
        )? {
            Some(line) => line,
            None => {
                return Err(TransportError::Disconnected {
                    operation: "read host response",
                })
            }
        };
        serde_json::from_slice::<HostResponse>(&line)
            .map_err(|_| TransportError::InvalidMessage("response"))
    }

    /// The pipe name this client connected to.
    pub fn pipe_name(&self) -> &str {
        &self.pipe_name
    }

    /// The instance epoch accepted by the handshake.
    pub fn instance_epoch(&self) -> u64 {
        self.instance_epoch
    }
}

fn new_event() -> Result<OwnedHandle, TransportError> {
    // SAFETY: the event has no security attributes, is manual-reset (so a
    // signalled completion is not lost) and starts unsignalled; the null name
    // creates an unnamed event. The returned handle is checked before use.
    let raw = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    if raw.is_null() {
        return Err(last_error("CreateEventW"));
    }
    // SAFETY: CreateEventW returned a valid owned handle.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw as RawHandle) })
}

fn reset_event(event: HANDLE) -> Result<(), TransportError> {
    // SAFETY: the caller passes a live manual-reset event handle.
    if unsafe { ResetEvent(event) } == 0 {
        return Err(last_error("ResetEvent"));
    }
    Ok(())
}

fn cancel_overlapped(handle: HANDLE, overlapped: &OVERLAPPED) {
    // SAFETY: `handle` is live and `overlapped` identifies the pending
    // operation started on it. Cancellation may report "not found" if the
    // operation already completed, which the drain below handles.
    unsafe {
        CancelIoEx(handle, overlapped);
    }
    let mut transferred = 0_u32;
    // SAFETY: waiting for completion guarantees the kernel no longer writes to
    // the operation's buffer before `overlapped` goes out of scope.
    unsafe {
        GetOverlappedResult(handle, overlapped, &mut transferred, 1);
    }
}

fn io_failure(operation: &'static str, code: u32) -> TransportError {
    if matches!(
        code,
        ERROR_BROKEN_PIPE | ERROR_NO_DATA | ERROR_PIPE_NOT_CONNECTED
    ) {
        TransportError::Disconnected { operation }
    } else {
        TransportError::Windows { operation, code }
    }
}

fn last_error(operation: &'static str) -> TransportError {
    // SAFETY: GetLastError has no preconditions and only reads thread-local
    // error state; callers invoke it immediately after a failed Win32 call.
    let code = unsafe { GetLastError() };
    TransportError::Windows { operation, code }
}

fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn duration_to_millis(duration: Duration) -> u32 {
    u32::try_from(duration.as_millis()).unwrap_or(u32::MAX)
}

// SAFETY: Callers must pass a valid null-terminated UTF-16 string pointer that
// stays readable for the duration of the call.
unsafe fn pwstr_to_string(pointer: *const u16) -> String {
    // SAFETY: Callers pass a valid null-terminated UTF-16 string returned by a
    // Windows API; the loop stops at the terminator before reading beyond it.
    let mut length = 0_usize;
    while unsafe { *pointer.add(length) } != 0 {
        length += 1;
    }
    // SAFETY: the loop found the terminator within the same allocation.
    let slice = unsafe { std::slice::from_raw_parts(pointer, length) };
    String::from_utf16_lossy(slice)
}

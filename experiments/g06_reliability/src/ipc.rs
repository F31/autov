//! Minimal user-private Windows named-pipe Host IPC handshake slice.
//!
//! The server creates a single named pipe whose DACL grants full access only
//! to the current user's SID and whose mode rejects remote clients. The
//! handshake carries workspace identity, protocol version and the Host
//! instance epoch; mismatches are rejected with typed codes. This is an
//! experiment protocol, not the production SDK or a complete message router.

use sha2::{Digest, Sha256};
use std::fmt;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::core::PWSTR;
use windows_sys::Win32::Foundation::{
    GetLastError, LocalFree, ERROR_ACCESS_DENIED, ERROR_BROKEN_PIPE, ERROR_NO_DATA,
    ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE, HLOCAL, INVALID_HANDLE_VALUE,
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
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, WaitNamedPipeW, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub const HANDSHAKE_PROTOCOL_VERSION: u16 = 1;
pub const MAX_WORKSPACE_ID_BYTES: usize = 256;

const REQUEST_MAGIC: [u8; 4] = *b"G06Q";
const RESPONSE_MAGIC: [u8; 4] = *b"G06S";
const REQUEST_HEADER_LEN: usize = 16;
const RESPONSE_LEN: usize = 17;
const PIPE_BUFFER_BYTES: u32 = 4096;

#[derive(Debug)]
pub enum IpcError {
    Io {
        operation: &'static str,
        source: io::Error,
    },
    Windows {
        operation: &'static str,
        code: u32,
    },
    InvalidInput(&'static str),
    InvalidMessage(&'static str),
    ConnectTimeout {
        pipe_name: String,
        timeout_ms: u32,
    },
}

impl IpcError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Io { .. } => "io",
            Self::Windows { .. } => "windows",
            Self::InvalidInput(_) => "invalid_input",
            Self::InvalidMessage(_) => "invalid_message",
            Self::ConnectTimeout { .. } => "connect_timeout",
        }
    }
}

impl fmt::Display for IpcError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { operation, source } => write!(formatter, "{operation}: {source}"),
            Self::Windows { operation, code } => {
                write!(formatter, "{operation} failed with Win32 error {code}")
            }
            Self::InvalidInput(field) => write!(formatter, "invalid input: {field}"),
            Self::InvalidMessage(field) => write!(formatter, "invalid pipe message: {field}"),
            Self::ConnectTimeout {
                pipe_name,
                timeout_ms,
            } => write!(
                formatter,
                "timed out after {timeout_ms} ms connecting to {pipe_name}"
            ),
        }
    }
}

impl std::error::Error for IpcError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandshakeRequest {
    pub workspace_id: String,
    pub protocol_version: u16,
    pub host_epoch: u64,
}

impl HandshakeRequest {
    pub fn encode(&self) -> Result<Vec<u8>, IpcError> {
        let workspace = self.workspace_id.as_bytes();
        if workspace.is_empty() || workspace.len() > MAX_WORKSPACE_ID_BYTES {
            return Err(IpcError::InvalidInput("workspace_id"));
        }
        let workspace_len =
            u16::try_from(workspace.len()).map_err(|_| IpcError::InvalidInput("workspace_id"))?;
        let mut bytes = Vec::with_capacity(REQUEST_HEADER_LEN + workspace.len());
        bytes.extend_from_slice(&REQUEST_MAGIC);
        bytes.extend_from_slice(&self.protocol_version.to_le_bytes());
        bytes.extend_from_slice(&self.host_epoch.to_le_bytes());
        bytes.extend_from_slice(&workspace_len.to_le_bytes());
        bytes.extend_from_slice(workspace);
        Ok(bytes)
    }

    fn decode_header(header: &[u8; REQUEST_HEADER_LEN]) -> Result<(u16, u64, usize), IpcError> {
        if header[..4] != REQUEST_MAGIC {
            return Err(IpcError::InvalidMessage("request magic"));
        }
        let protocol_version = u16::from_le_bytes([header[4], header[5]]);
        let host_epoch = u64::from_le_bytes(
            header[6..14]
                .try_into()
                .map_err(|_| IpcError::InvalidMessage("request epoch"))?,
        );
        let workspace_len = u16::from_le_bytes([header[14], header[15]]) as usize;
        if workspace_len == 0 || workspace_len > MAX_WORKSPACE_ID_BYTES {
            return Err(IpcError::InvalidMessage("workspace length"));
        }
        Ok((protocol_version, host_epoch, workspace_len))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandshakeRejection {
    WorkspaceMismatch,
    UnsupportedProtocol,
    StaleEpoch,
    InvalidRequest,
}

impl HandshakeRejection {
    pub fn code(self) -> u16 {
        match self {
            Self::WorkspaceMismatch => 1,
            Self::UnsupportedProtocol => 2,
            Self::StaleEpoch => 3,
            Self::InvalidRequest => 4,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::WorkspaceMismatch => "workspace_mismatch",
            Self::UnsupportedProtocol => "unsupported_protocol",
            Self::StaleEpoch => "stale_epoch",
            Self::InvalidRequest => "invalid_request",
        }
    }

    fn from_code(code: u16) -> Result<Self, IpcError> {
        match code {
            1 => Ok(Self::WorkspaceMismatch),
            2 => Ok(Self::UnsupportedProtocol),
            3 => Ok(Self::StaleEpoch),
            4 => Ok(Self::InvalidRequest),
            _ => Err(IpcError::InvalidMessage("response rejection code")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandshakeResponse {
    Accepted {
        protocol_version: u16,
        host_epoch: u64,
    },
    Rejected {
        code: HandshakeRejection,
    },
}

impl HandshakeResponse {
    fn encode(&self) -> [u8; RESPONSE_LEN] {
        let mut bytes = [0_u8; RESPONSE_LEN];
        bytes[..4].copy_from_slice(&RESPONSE_MAGIC);
        match self {
            Self::Accepted {
                protocol_version,
                host_epoch,
            } => {
                bytes[4] = 0;
                bytes[5..7].copy_from_slice(&protocol_version.to_le_bytes());
                bytes[7..15].copy_from_slice(&host_epoch.to_le_bytes());
            }
            Self::Rejected { code } => {
                bytes[4] = 1;
                bytes[15..17].copy_from_slice(&code.code().to_le_bytes());
            }
        }
        bytes
    }

    fn decode(bytes: &[u8]) -> Result<Self, IpcError> {
        if bytes.len() != RESPONSE_LEN {
            return Err(IpcError::InvalidMessage("response length"));
        }
        if bytes[..4] != RESPONSE_MAGIC {
            return Err(IpcError::InvalidMessage("response magic"));
        }
        let kind = bytes[4];
        let protocol_version = u16::from_le_bytes([bytes[5], bytes[6]]);
        let host_epoch = u64::from_le_bytes(
            bytes[7..15]
                .try_into()
                .map_err(|_| IpcError::InvalidMessage("response epoch"))?,
        );
        let rejection_code = u16::from_le_bytes([bytes[15], bytes[16]]);
        match kind {
            0 => {
                if rejection_code != 0 {
                    return Err(IpcError::InvalidMessage("accepted response code"));
                }
                Ok(Self::Accepted {
                    protocol_version,
                    host_epoch,
                })
            }
            1 => Ok(Self::Rejected {
                code: HandshakeRejection::from_code(rejection_code)?,
            }),
            _ => Err(IpcError::InvalidMessage("response kind")),
        }
    }
}

/// Evaluates the request against the host's active identity and epoch.
pub fn evaluate_handshake(
    request: &HandshakeRequest,
    expected_workspace_id: &str,
    current_epoch: u64,
    supported_protocol_version: u16,
) -> HandshakeResponse {
    if request.protocol_version != supported_protocol_version {
        HandshakeResponse::Rejected {
            code: HandshakeRejection::UnsupportedProtocol,
        }
    } else if request.workspace_id != expected_workspace_id {
        HandshakeResponse::Rejected {
            code: HandshakeRejection::WorkspaceMismatch,
        }
    } else if request.host_epoch != current_epoch {
        HandshakeResponse::Rejected {
            code: HandshakeRejection::StaleEpoch,
        }
    } else {
        HandshakeResponse::Accepted {
            protocol_version: supported_protocol_version,
            host_epoch: current_epoch,
        }
    }
}

/// Pipe name derived from current user SID and canonical workspace path.
pub fn workspace_pipe_name(workspace_dir: &Path) -> Result<String, IpcError> {
    let canonical = std::fs::canonicalize(workspace_dir).map_err(|source| IpcError::Io {
        operation: "canonicalize workspace",
        source,
    })?;
    let user_sid = current_user_sid()?;
    let identity = canonical.to_string_lossy();
    let mut hasher = Sha256::new();
    hasher.update(b"autov-g06-ipc-v1\0");
    hasher.update(user_sid.as_bytes());
    hasher.update(b"\0");
    hasher.update(identity.as_bytes());
    let digest = hasher.finalize();
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut suffix = String::with_capacity(32);
    for byte in &digest[..16] {
        suffix.push(HEX[(byte >> 4) as usize] as char);
        suffix.push(HEX[(byte & 0x0f) as usize] as char);
    }
    Ok(format!(r"\\.\pipe\autov-g06-{suffix}"))
}

/// Returns the current process user's SID as a string.
pub fn current_user_sid() -> Result<String, IpcError> {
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
        return Err(IpcError::InvalidMessage("token user buffer"));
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

/// SDDL used for the experimental owner-private pipe DACL.
pub fn owner_only_sddl(user_sid: &str) -> String {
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

fn owner_only_security_descriptor(user_sid: &str) -> Result<SecurityDescriptor, IpcError> {
    if user_sid.trim().is_empty() {
        return Err(IpcError::InvalidInput("user_sid"));
    }
    let sddl = owner_only_sddl(user_sid);
    let wide_sddl = to_wide(&sddl);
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

#[derive(Debug)]
pub struct PipeServer {
    handle: OwnedHandle,
    pipe_name: String,
}

impl PipeServer {
    /// Creates the single server pipe instance with an owner-only DACL.
    pub fn bind(pipe_name: &str, user_sid: &str) -> Result<Self, IpcError> {
        if pipe_name.trim().is_empty() {
            return Err(IpcError::InvalidInput("pipe_name"));
        }
        let descriptor = owner_only_security_descriptor(user_sid)?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: u32::try_from(std::mem::size_of::<SECURITY_ATTRIBUTES>())
                .map_err(|_| IpcError::InvalidInput("SECURITY_ATTRIBUTES"))?,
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
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                PIPE_BUFFER_BYTES,
                PIPE_BUFFER_BYTES,
                5_000,
                &attributes,
            )
        };
        if raw == INVALID_HANDLE_VALUE {
            return Err(last_error("CreateNamedPipeW"));
        }
        // SAFETY: CreateNamedPipeW returned a valid owned handle.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw as RawHandle) };
        Ok(Self {
            handle,
            pipe_name: pipe_name.to_string(),
        })
    }

    pub fn pipe_name(&self) -> &str {
        &self.pipe_name
    }

    /// Queries the actual pipe security descriptor as SDDL.
    pub fn security_sddl(&self) -> Result<String, IpcError> {
        let security_info = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        let mut owner: PSID = std::ptr::null_mut();
        let mut group: PSID = std::ptr::null_mut();
        let mut dacl: *mut ACL = std::ptr::null_mut();
        let mut sacl: *mut ACL = std::ptr::null_mut();
        // SAFETY: `self.handle` is a live pipe handle; all output pointers
        // reference live local variables, and the returned descriptor is
        // wrapped in SecurityDescriptor for LocalFree.
        let error = unsafe {
            GetSecurityInfo(
                self.handle.as_raw_handle() as HANDLE,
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
            return Err(IpcError::Windows {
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

    /// Connects one client, validates one handshake, sends the response and
    /// waits for the client to close its end before releasing the pipe.
    pub fn serve_one(
        self,
        expected_workspace_id: &str,
        supported_protocol_version: u16,
        host_epoch: u64,
    ) -> Result<HandshakeResponse, IpcError> {
        let raw = self.handle.as_raw_handle() as HANDLE;
        // SAFETY: `raw` is a live server pipe handle and a null OVERLAPPED
        // performs a synchronous connect.
        let connected = unsafe { ConnectNamedPipe(raw, std::ptr::null_mut()) };
        if connected == 0 {
            // SAFETY: Reads the thread-local last-error value immediately
            // after the failed ConnectNamedPipe call.
            let code = unsafe { GetLastError() };
            if code != ERROR_PIPE_CONNECTED {
                return Err(IpcError::Windows {
                    operation: "ConnectNamedPipe",
                    code,
                });
            }
        }
        let Self { handle, .. } = self;
        let mut file = File::from(handle);
        let request = match read_request(&mut file) {
            Ok(request) => request,
            Err(IpcError::InvalidMessage(_)) => {
                let response = HandshakeResponse::Rejected {
                    code: HandshakeRejection::InvalidRequest,
                };
                write_response(&mut file, &response)?;
                wait_for_client_close(&mut file)?;
                return Ok(response);
            }
            Err(error) => return Err(error),
        };
        let response = evaluate_handshake(
            &request,
            expected_workspace_id,
            host_epoch,
            supported_protocol_version,
        );
        write_response(&mut file, &response)?;
        wait_for_client_close(&mut file)?;
        Ok(response)
    }
}

#[derive(Debug)]
pub struct PipeClient {
    file: File,
}

impl PipeClient {
    /// Connects to an existing pipe, retrying until `timeout` expires.
    pub fn connect(pipe_name: &str, timeout: Duration) -> Result<Self, IpcError> {
        if pipe_name.trim().is_empty() {
            return Err(IpcError::InvalidInput("pipe_name"));
        }
        let wide_name = to_wide(pipe_name);
        let deadline = Instant::now()
            .checked_add(timeout)
            .ok_or(IpcError::InvalidInput("timeout"))?;
        loop {
            if Instant::now() >= deadline {
                return Err(IpcError::ConnectTimeout {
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
                        0,
                        std::ptr::null_mut(),
                    )
                };
                if raw != INVALID_HANDLE_VALUE {
                    // SAFETY: CreateFileW returned a valid owned pipe handle.
                    let handle = unsafe { OwnedHandle::from_raw_handle(raw as RawHandle) };
                    return Ok(Self {
                        file: File::from(handle),
                    });
                }
                // SAFETY: Reads the thread-local last-error value immediately
                // after the failed CreateFileW call.
                let code = unsafe { GetLastError() };
                if code == ERROR_ACCESS_DENIED {
                    return Err(IpcError::Windows {
                        operation: "CreateFileW",
                        code,
                    });
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn handshake(&mut self, request: &HandshakeRequest) -> Result<HandshakeResponse, IpcError> {
        let encoded = request.encode()?;
        self.file
            .write_all(&encoded)
            .map_err(|source| IpcError::Io {
                operation: "write handshake request",
                source,
            })?;
        self.file.flush().map_err(|source| IpcError::Io {
            operation: "flush handshake request",
            source,
        })?;
        let mut response = [0_u8; RESPONSE_LEN];
        self.file
            .read_exact(&mut response)
            .map_err(|source| IpcError::Io {
                operation: "read handshake response",
                source,
            })?;
        HandshakeResponse::decode(&response)
    }
}

fn read_request(file: &mut File) -> Result<HandshakeRequest, IpcError> {
    let mut header = [0_u8; REQUEST_HEADER_LEN];
    file.read_exact(&mut header)
        .map_err(|source| IpcError::Io {
            operation: "read handshake header",
            source,
        })?;
    let (protocol_version, host_epoch, workspace_len) = HandshakeRequest::decode_header(&header)?;
    let mut workspace = vec![0_u8; workspace_len];
    file.read_exact(&mut workspace)
        .map_err(|source| IpcError::Io {
            operation: "read handshake workspace",
            source,
        })?;
    let workspace_id =
        String::from_utf8(workspace).map_err(|_| IpcError::InvalidMessage("workspace utf8"))?;
    Ok(HandshakeRequest {
        workspace_id,
        protocol_version,
        host_epoch,
    })
}

fn write_response(file: &mut File, response: &HandshakeResponse) -> Result<(), IpcError> {
    let encoded = response.encode();
    file.write_all(&encoded).map_err(|source| IpcError::Io {
        operation: "write handshake response",
        source,
    })?;
    file.flush().map_err(|source| IpcError::Io {
        operation: "flush handshake response",
        source,
    })
}

fn wait_for_client_close(file: &mut File) -> Result<(), IpcError> {
    let mut trailing = [0_u8; 1];
    match file.read(&mut trailing) {
        Ok(0) => Ok(()),
        Ok(_) => Err(IpcError::InvalidMessage("unexpected trailing bytes")),
        Err(error) if is_pipe_closed_error(&error) => Ok(()),
        Err(source) => Err(IpcError::Io {
            operation: "wait for client close",
            source,
        }),
    }
}

fn is_pipe_closed_error(error: &io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(code)
            if code == ERROR_BROKEN_PIPE as i32 || code == ERROR_NO_DATA as i32
    )
}

fn last_error(operation: &'static str) -> IpcError {
    // SAFETY: GetLastError has no preconditions and only reads thread-local
    // error state; callers invoke it immediately after a failed Win32 call.
    let code = unsafe { GetLastError() };
    IpcError::Windows { operation, code }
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
    while *pointer.add(length) != 0 {
        length += 1;
    }
    let slice = std::slice::from_raw_parts(pointer, length);
    String::from_utf16_lossy(slice)
}
